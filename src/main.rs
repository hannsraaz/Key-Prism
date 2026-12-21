#![windows_subsystem = "windows"]
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};

fn tray(ctx: &egui::Context) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    for (id, label) in [
        ("show", "Open AcerRGB"),
        ("stop", "Stop lighting"),
        ("quit", "Quit"),
    ] {
        menu.append(&MenuItem::with_id(id, label, true, None))?;
    }
    let pixels = (0..256)
        .flat_map(|i| {
            if i % 16 < 2 || i % 16 > 13 || i / 16 < 4 || i / 16 > 11 {
                [0, 0, 0, 0]
            } else if i % 3 == 0 {
                [22, 27, 48, 255]
            } else {
                [80, 190, 255, 255]
            }
        })
        .collect();
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("AcerRGB")
        .with_icon(Icon::from_rgba(pixels, 16, 16)?)
        .build()?;
    let wake = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Ok(mut slot) = MENU.lock() {
            *slot = Some(event.id.0);
        }
        wake.request_repaint();
    })));
    Ok(icon)
}
static MENU: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn startup(enabled: bool, live: bool) -> std::io::Result<()> {
    use winreg::{RegKey, enums::*};
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    let name = "AcerRGB-SingleZone";
    if enabled {
        let command = format!(
            "\"{}\" --autostart{}",
            std::env::current_exe()?.display(),
            if live { " --live" } else { "" }
        );
        key.set_value(name, &command)
    } else {
        match key.delete_value(name) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}
fn picker(ui: &mut egui::Ui, hex: &mut String) {
    ui.horizontal(|ui| {
        let mut bytes = Color::parse(hex).unwrap_or_default().encode(1.0, 1.0);
        if ui.color_edit_button_srgb(&mut bytes).changed() {
            *hex = format!("{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2]);
        }
        ui.add(egui::TextEdit::singleline(hex).desired_width(90.));
    });
}

use acer_rgb_single_zone::{
    color::Color,
    effects::Effect,
    engine::{AnimationSettings, Engine},
    hardware::Hardware,
    input::TypingHook,
    settings::Settings,
};
use eframe::egui;

struct App {
    smoke: Option<(usize, std::time::Instant, u64)>,
    tray: Option<TrayIcon>,
    quitting: bool,
    hidden: bool,
    live: bool,
    settings: Settings,
    engine: Arc<Engine>,
    hook: Option<TypingHook>,
    message: String,
}

impl App {
    fn new(live: bool) -> Result<Self, String> {
        let hardware = Hardware::new(live).map_err(|error| error.to_string())?;
        Ok(Self {
            smoke: None,
            tray: None,
            quitting: false,
            hidden: false,
            live,
            settings: Settings::load(),
            engine: Arc::new(Engine::start(hardware)),
            hook: None,
            message: if live {
                "Ready · verified vendor interface enabled".into()
            } else {
                "Ready · dry run, vendor DLL will not load".into()
            },
        })
    }
    fn effect(&self) -> Result<Effect, String> {
        let color = Color::parse(&self.settings.color)?;
        let flash = Color::parse(&self.settings.flash_color)?;
        match self.settings.effect.as_str() {
            "Static" => Ok(Effect::Static { color }),
            "Rainbow" => Ok(Effect::Rainbow {
                period_secs: self.settings.duration,
                saturation: self.settings.saturation,
            }),
            "Breathing" => Ok(Effect::Breathing {
                color,
                period_secs: self.settings.duration,
                minimum: self.settings.minimum,
            }),
            "Music" => Ok(Effect::Music {
                sensitivity: self.settings.sensitivity,
            }),
            "Typing" => Ok(Effect::Typing {
                idle: color,
                flash,
                intensity: self.settings.intensity,
                decay_secs: self.settings.decay,
            }),
            _ => Err("unknown effect".into()),
        }
    }
    fn apply(&mut self) {
        match self.effect() {
            Ok(effect) => {
                self.hook = None;
                self.message = format!("{} active at 10 FPS", self.settings.effect);
                self.engine.select(
                    effect.clone(),
                    AnimationSettings {
                        brightness: self.settings.brightness,
                        gamma: self.settings.gamma,
                        transition_secs: 0.35,
                    },
                );
                if matches!(effect, Effect::Typing { .. }) {
                    match TypingHook::start(self.engine.typing_signal()) {
                        Ok(hook) => self.hook = Some(hook),
                        Err(error) => self.message = format!("Typing input unavailable: {error}"),
                    }
                }
            }
            Err(error) => self.message = error,
        }
    }
    fn save_settings(&mut self) {
        match self
            .settings
            .save()
            .and_then(|_| startup(self.settings.startup, self.live))
        {
            Ok(()) => self.message = "Settings saved locally".into(),
            Err(error) => self.message = format!("Could not save settings: {error}"),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        if let Some((stage, since, before)) = self.smoke {
            let status = self.engine.status();
            if since.elapsed().as_millis() > 1500 {
                assert!(status.error.is_none(), "{:?}", status.error);
                assert!(status.frames > before);
                assert_eq!(status.hardware.last_packet.unwrap()[3], 240);
                assert!(
                    unsafe {
                        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
                            windows_sys::w!("InsydeDCHU.dll"),
                        )
                    }
                    .is_null()
                );
                if stage == 2 {
                    assert!(
                        status.audio_status.starts_with("Listening"),
                        "{}",
                        status.audio_status
                    );
                }
                if stage == 3 {
                    assert!(self.hook.is_some());
                    assert_eq!(status.hardware.last_rgb, Some([255; 3]));
                }
                if stage == 4 {
                    assert_eq!(status.hardware.last_rgb, Some([0; 3]));
                    self.smoke = None;
                    self.quitting = true;
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.smoke = Some((stage + 1, std::time::Instant::now(), status.frames));
                    if stage == 3 {
                        self.hook = None;
                        self.engine.stop();
                    } else {
                        self.settings.effect = ["Breathing", "Music", "Typing"][stage].into();
                        self.apply();
                    }
                }
            } else if stage == 3 {
                self.engine
                    .typing_signal()
                    .store(true, std::sync::atomic::Ordering::Release);
            }
        }
        match MENU.lock().unwrap().take().as_deref() {
            Some("show") => {
                self.hidden = false;
                context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                context.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some("stop") => {
                self.hook = None;
                self.engine.stop();
                self.message = "Stopped".into();
            }
            Some("quit") => {
                self.quitting = true;
                context.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
        if !self.quitting
            && self.tray.is_some()
            && context.input(|i| i.viewport().close_requested())
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hidden = true;
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if !self.hidden {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
        egui::CentralPanel::default().show(context, |ui| {
            ui.heading("AcerRGB · single-zone lighting");
            ui.label("Acer Aspire 7 A715-79G · full keyboard · fixed safe 10 FPS");
            ui.add_space(8.0);
            egui::Grid::new("controls").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                ui.label("Effect"); egui::ComboBox::from_id_salt("effect").selected_text(&self.settings.effect).show_ui(ui, |ui| { for name in ["Static", "Rainbow", "Breathing", "Music", "Typing"] { ui.selectable_value(&mut self.settings.effect, name.to_owned(), name); } }); ui.end_row();
                ui.label("Base / idle colour"); picker(ui,&mut self.settings.color); ui.end_row();
                ui.label("Typing flash colour"); picker(ui,&mut self.settings.flash_color); ui.end_row();
                ui.label("Brightness"); ui.add(egui::Slider::new(&mut self.settings.brightness, 0.0..=1.0)); ui.end_row();
                ui.label("Output gamma"); ui.add(egui::Slider::new(&mut self.settings.gamma, 1.0..=3.0)); ui.end_row();
                ui.label("Cycle / breath duration"); ui.add(egui::Slider::new(&mut self.settings.duration, 0.2..=30.0).suffix(" s")); ui.end_row();
                ui.label("Rainbow saturation"); ui.add(egui::Slider::new(&mut self.settings.saturation, 0.0..=1.0)); ui.end_row();
                ui.label("Breathing minimum"); ui.add(egui::Slider::new(&mut self.settings.minimum, 0.0..=1.0)); ui.end_row();
                ui.label("Music sensitivity"); ui.add(egui::Slider::new(&mut self.settings.sensitivity, 0.1..=5.0)); ui.end_row();
                ui.label("Typing intensity"); ui.add(egui::Slider::new(&mut self.settings.intensity, 0.0..=1.0)); ui.end_row();
                ui.label("Typing fade duration"); ui.add(egui::Slider::new(&mut self.settings.decay, 0.1..=10.0).suffix(" s")); ui.end_row();
            });
            ui.add_space(8.0);
            ui.checkbox(&mut self.settings.startup,"Start saved effect at sign-in (use Save settings)");
            ui.horizontal(|ui| { if ui.button("Start / Apply").clicked() { self.apply(); } if ui.button("Stop").clicked() { self.hook = None; self.engine.stop(); self.message = "Fading to black".into(); } if ui.button("Save settings").clicked() { self.save_settings(); } if ui.button("Quit").clicked(){self.quitting=true;context.send_viewport_cmd(egui::ViewportCommand::Close);} });
            ui.separator();
            let status = self.engine.status();
            let [r,g,b]=status.hardware.last_rgb.unwrap_or_default();
            let (rect,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),24.),egui::Sense::hover());
            ui.painter().rect_filled(rect,5.,egui::Color32::from_rgb(r,g,b));
            ui.label(&self.message);
            ui.label(format!("{} · {} rendered frames · {} hardware writes · {} duplicates skipped · {:.2} ms last write", status.active_effect, status.frames, status.hardware.writes, status.hardware.duplicate_writes_skipped, status.hardware.last_latency_ms));
            if !status.audio_status.is_empty() { ui.label(status.audio_status); }
            if let Some(error) = status.error { ui.colored_label(egui::Color32::RED, error); }
            ui.separator();
            ui.small(if self.live { "Live mode uses only the verified full-keyboard vendor transaction. It never accesses raw EC registers or firmware." } else { "Dry run performs no DLL load or physical lighting writes." });
            ui.small("Typing receives a notification only: no key payload is read, retained, logged or transmitted. Music captures only Windows playback loopback; it never opens a microphone.");
            ui.small("External pre-launch lighting cannot be safely restored because the verified interface has no complete RGB readback. Stop fades to black.");
        });
    }
}

fn main() -> eframe::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let live = !smoke && std::env::args().any(|argument| argument == "--live");
    let app = App::new(live).unwrap_or_else(|error| {
        let message: Vec<_> = format!("AcerRGB could not start. {error}")
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                windows_sys::w!("AcerRGB"),
                16,
            );
        }
        std::process::exit(1);
    });
    eframe::run_native(
        if live {
            "AcerRGB · LIVE"
        } else {
            "AcerRGB · Dry Run"
        },
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([560.0, 660.0]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = app;
            app.tray = tray(&cc.egui_ctx).ok();
            if smoke {
                assert!(app.tray.is_some(), "Tray setup failed");
                app.settings = Settings {
                    brightness: 1.0,
                    ..Default::default()
                };
                app.apply();
                app.smoke = Some((0, std::time::Instant::now(), 0));
            } else if std::env::args().any(|arg| arg == "--autostart") {
                app.apply();
            }
            Ok(Box::new(app))
        }),
    )
}
