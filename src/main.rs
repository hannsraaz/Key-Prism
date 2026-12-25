#![windows_subsystem = "windows"]
mod instance;
mod mark;
mod panel;
mod power;
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};

fn tray(ctx: &egui::Context, hwnd: isize) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    for (id, label) in [
        ("show", "Open KeyPrism"),
        ("stop", "Stop lighting"),
        ("quit", "Quit"),
    ] {
        menu.append(&MenuItem::with_id(id, label, true, None))?;
    }
    let pixels = mark::pixels(32);
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("KeyPrism")
        .with_icon(Icon::from_rgba(pixels, 32, 32)?)
        .build()?;
    let wake = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if event.id.0 == "show" {
            instance::restore(hwnd);
        }
        if let Ok(mut slot) = MENU.lock() {
            *slot = Some(event.id.0);
        }
        wake.request_repaint();
    })));
    Ok(icon)
}
static MENU: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static REOPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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
    applied: Option<Settings>,
    preferences: bool,
    running: bool,
    power_events: bool,
    output_live: bool,
    preview_start: std::time::Instant,
    reduced: bool,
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
        let settings = Settings::load();
        Ok(Self {
            applied: None,
            preferences: false,
            running: false,
            power_events: false,
            output_live: live,
            preview_start: std::time::Instant::now(),
            reduced: settings.reduce_motion.unwrap_or_else(panel::reduced_motion),
            smoke: None,
            tray: None,
            quitting: false,
            hidden: false,
            live,
            settings,
            engine: Arc::new(Engine::start(hardware)),
            hook: None,
            message: String::new(),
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
        if self.smoke.is_some() {
            self.output_live = false;
        }
        match self.effect() {
            Ok(effect) => {
                if self.live != self.output_live || self.engine.status().error.is_some() {
                    match Hardware::new(self.output_live) {
                        Ok(hw) => {
                            self.engine = Arc::new(Engine::start(hw));
                            power::target(&self.engine);
                            self.live = self.output_live;
                        }
                        Err(err) => {
                            self.message = err.to_string();
                            return;
                        }
                    }
                }
                self.hook = None;
                self.message.clear();
                self.applied = Some(self.settings.clone());
                self.running = true;
                self.engine.set_sleep_timers(self.settings.sleep);
                self.engine
                    .configure(self.settings.keep_active, self.settings.diagnostics);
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
        self.settings.reduce_motion = Some(self.reduced);
        match self
            .settings
            .save()
            .and_then(|_| startup(self.settings.startup, self.output_live))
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
        let action = MENU.lock().unwrap().take();
        match action.as_deref() {
            Some("stop") => {
                self.hook = None;
                self.engine.stop();
                self.running = false;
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
        if !self.quitting
            && (REOPEN.swap(false, std::sync::atomic::Ordering::AcqRel)
                || action.as_deref() == Some("show"))
        {
            self.hidden = false;
            context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            context.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            context.send_viewport_cmd(egui::ViewportCommand::Focus);
            context.request_repaint();
        }
        self.panel(context);
    }
}

fn main() -> eframe::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let live = !smoke && std::env::args().any(|argument| argument == "--live");
    // Claim the GUI before opening the DLL, starting the engine or loading settings.
    let instance = if smoke {
        None
    } else {
        let name = "Local\\KeyPrism.Open\0".encode_utf16().collect::<Vec<_>>();
        match instance::claim(&name) {
            Ok(Some(event)) => Some(event),
            Ok(None) => return Ok(()),
            Err(error) => startup_error(error),
        }
    };
    let app = App::new(live).unwrap_or_else(|error| startup_error(error));
    eframe::run_native(
        "KeyPrism",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([900., 640.])
                .with_min_inner_size([760., 560.])
                .with_icon(egui::IconData {
                    rgba: mark::pixels(64),
                    width: 64,
                    height: 64,
                }),
            ..Default::default()
        },
        Box::new(move |cc| {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let RawWindowHandle::Win32(win) = cc.window_handle()?.as_raw() else {
                return Err("Expected a Windows window handle".into());
            };
            let hwnd = win.hwnd.get();
            if let Some(event) = instance {
                instance::listen(event, cc.egui_ctx.clone(), hwnd)?;
            }
            panel::style(&cc.egui_ctx);
            let mut app = app;
            app.power_events = power::install(hwnd);
            power::target(&app.engine);
            #[cfg(feature = "capture-ui")]
            if let Ok(mode) = std::env::var("KEYPRISM_SCREEN") {
                app.settings = Settings {
                    effect: mode.clone(),
                    ..Default::default()
                };
                app.preferences = mode == "Settings";
                if app.preferences {
                    app.settings.effect = "Rainbow".into();
                }
            }
            app.tray = tray(&cc.egui_ctx, hwnd).ok();
            if smoke {
                assert!(app.power_events, "Power notifications unavailable");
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

fn startup_error(error: impl std::fmt::Display) -> ! {
    let message: Vec<_> = format!("KeyPrism could not start. {error}")
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            windows_sys::w!("KeyPrism"),
            16,
        );
    }
    std::process::exit(1);
}
