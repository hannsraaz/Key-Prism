use super::*;
use egui::{
    Align2, Color32 as C, FontFamily, FontId, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2,
};
use std::time::Duration;
const INK: C = C::from_rgb(242, 243, 247);
const MUTED: C = C::from_rgb(168, 171, 182);
const BLUE: C = C::from_rgb(43, 132, 246);
const BG: C = C::from_rgb(27, 28, 32);
const ROW: C = C::from_rgb(41, 42, 47);
const EDGE: C = C::from_rgb(60, 61, 67);
const MODES: [(&str, &str, &str); 5] = [
    (
        "Static",
        "Solid color",
        "A single color across the whole keyboard.",
    ),
    (
        "Rainbow",
        "Rainbow",
        "Cycle smoothly through the color spectrum.",
    ),
    ("Breathing", "Breathing", "Fade a single color in and out."),
    (
        "Music",
        "Music sync",
        "Follow the bass, mids and highs of Windows playback.",
    ),
    (
        "Typing",
        "Reactive typing",
        "Flash on key presses, then fade back to the idle color.",
    ),
];

pub fn reduced_motion() -> bool {
    let mut enabled = 1i32;
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x1042,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
    }
    enabled == 0
}
fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), fallback);
    let root =
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    for (file, family) in [
        ("segoeui.ttf", FontFamily::Proportional),
        ("seguisb.ttf", FontFamily::Name("semibold".into())),
    ] {
        if let Ok(bytes) = std::fs::read(root.join(file)) {
            fonts
                .font_data
                .insert(file.into(), egui::FontData::from_owned(bytes).into());
            fonts
                .families
                .get_mut(&family)
                .unwrap()
                .insert(0, file.into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.style_mut(|s| {
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = BLUE;
        s.visuals.slider_trailing_fill = true;
        s.spacing.slider_rail_height = 5.;
        s.spacing.interact_size.y = 23.;
        s.visuals.widgets.inactive.fg_stroke.color = INK;
        s.visuals.widgets.inactive.bg_fill = C::from_gray(245);
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(15.));
    });
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn label(ui: &Ui, x: f32, y: f32, text: &str, font: FontId, c: C) {
    ui.painter()
        .text(pos2(x, y), Align2::LEFT_CENTER, text, font, c);
}
fn action(ui: &mut Ui, r: Rect, text: &str, primary: bool) -> bool {
    let fill = if primary {
        BLUE
    } else {
        C::from_rgb(55, 56, 63)
    };
    let response = ui.put(
        r,
        egui::Button::new(RichText::new(text).font(strong(14.)).color(C::WHITE))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(9.),
    );
    if response.is_pointer_button_down_on() || response.hovered() {
        ui.painter().rect_filled(
            response.rect,
            9.,
            if response.is_pointer_button_down_on() {
                C::from_black_alpha(38)
            } else {
                C::from_white_alpha(15)
            },
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn glyph(ui: &Ui, center: egui::Pos2, index: usize, color: C) {
    let p = ui.painter();
    let line = Stroke::new(1.7_f32, color);
    match index {
        0 => {
            p.circle_stroke(center, 8., line);
            p.circle_filled(center, 4.7, color);
        }
        1 => {
            for i in 0..36 {
                let dir = Vec2::angled(i as f32 * std::f32::consts::TAU / 36.);
                let [r, g, b] =
                    acer_rgb_single_zone::effects::hsv(i as f32 / 36., 0.74, 1.).encode(1., 1.);
                p.line_segment(
                    [center + dir * 4.6, center + dir * 9.],
                    Stroke::new(1.95_f32, C::from_rgb(r, g, b)),
                );
            }
        }
        2 => {
            for r in [3., 6., 9.] {
                p.circle_stroke(center, r, Stroke::new(1.25_f32, color));
            }
        }
        3 => {
            for (i, h) in [3., 6., 9., 4., 7.].iter().enumerate() {
                let x = i as f32 * 4. - 8.;
                p.line_segment(
                    [center + vec2(x, -h), center + vec2(x, *h)],
                    Stroke::new(2.0_f32, color),
                );
            }
        }
        4 => {
            p.rect_stroke(
                Rect::from_center_size(center, vec2(20., 14.)),
                3.,
                line,
                egui::StrokeKind::Inside,
            );
            for x in -2..=2 {
                for y in [-3., 0.] {
                    p.circle_filled(center + vec2(x as f32 * 3., y), 0.9, color);
                }
            }
            p.line_segment([center + vec2(-4., 3.), center + vec2(4., 3.)], line);
        }
        _ => {
            p.circle_stroke(center, 6.7, line);
            p.circle_stroke(center, 2.5, line);
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment(
                    [center + d * 6., center + d * 9.],
                    Stroke::new(2.6_f32, color),
                );
            }
        }
    }
}

fn keyboard(ui: &Ui, r: Rect, rgb: [u8; 3]) {
    let p = ui.painter();
    let [red, green, blue] = rgb.map(|v| ((v as f32 / 255.).sqrt() * 255.) as u8);
    let light = C::from_rgb(red, green, blue);
    let alpha = |a| C::from_rgba_unmultiplied(red, green, blue, a);
    let u = (r.width() / 19.65).min(r.height() / 6.6);
    let board = Rect::from_center_size(r.center(), vec2(u * 19.65, u * 6.6));
    for i in (1..=14).rev() {
        p.rect_filled(
            board.expand(i as f32 * 1.5).translate(vec2(0., 6.)),
            12. + i as f32,
            C::from_black_alpha(4),
        );
        p.rect_filled(
            board.expand(i as f32 * 1.15),
            12. + i as f32,
            C::from_rgba_unmultiplied(red / 3, green / 3, blue / 3, 5),
        );
    }
    p.rect_filled(board.translate(vec2(0., 3.)), 12., C::BLACK);
    p.rect_filled(board, 12., C::from_rgb(47, 48, 54));
    p.rect_stroke(
        board,
        12.,
        Stroke::new(1.0_f32, C::from_gray(94)),
        egui::StrokeKind::Inside,
    );
    let well = board.shrink(u * 0.25);
    p.rect_filled(well, 6., C::from_gray(10));
    p.rect_filled(well, 6., alpha(75));
    let rows = [
        "esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 del ins home end pgup pgdn",
        "` 1 2 3 4 5 6 7 8 9 0 - = back:2 num / * -",
        "tab:1.5 Q W E R T Y U I O P [ ] \\:1.5 7 8 9 +",
        "caps:1.8 A S D F G H J K L ; ' enter:2.2 4 5 6 skip",
        "shift:2.3 Z X C V B N M , . / shift:1.7 ↑ 1 2 3 ent",
        "ctrl:1.3 fn win alt _:5.4 alt ctrl:1.3 ← ↓ → 0:2 . skip",
    ];
    for (j, row) in rows.iter().enumerate() {
        let mut x = well.left() + u * 0.075;
        let y = well.top() + u * (j as f32 + 0.05);
        for key in row.split_whitespace() {
            let (key, width) = key
                .split_once(':')
                .map_or((key, 1.), |(k, w)| (k, w.parse::<f32>().unwrap()));
            if key == "skip" {
                continue;
            }
            let cap = rect(
                x,
                y,
                width * u,
                if (j == 2 && key == "+") || key == "ent" {
                    2. * u
                } else {
                    u
                },
            )
            .shrink(u * 0.072);
            p.rect_filled(cap.expand(1.6), 4., alpha(150));
            p.rect_filled(cap, 3.5, C::from_rgb(13, 14, 18));
            p.rect_filled(
                cap.shrink2(vec2(0.9, 1.4)).translate(vec2(0., -0.5)),
                3.,
                C::from_rgb(33, 34, 40),
            );
            p.rect_stroke(
                cap,
                3.5,
                Stroke::new(0.85_f32, alpha(220)),
                egui::StrokeKind::Inside,
            );
            if key != "_" {
                p.text(
                    cap.center(),
                    Align2::CENTER_CENTER,
                    key,
                    strong(u * if key.len() > 1 { 0.29 } else { 0.37 }),
                    light.lerp_to_gamma(C::WHITE, 0.22),
                );
            }
            x += width * u;
        }
    }
}

struct Rows<'a> {
    ui: &'a mut Ui,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Rows<'_> {
    fn sleep_timer(&mut self, name: &str, seconds: &mut u32) {
        let r = self.row(name);
        let display = |n: u32| match n {
            0 => "Off".to_string(),
            15 | 30 => format!("{n} seconds"),
            60 => "1 minute".to_string(),
            _ => format!("{} minutes", n / 60),
        };
        self.ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect(r.right() - 162., r.center().y - 15., 144., 30.))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().interact_size.y = 28.;
                egui::ComboBox::from_id_salt(name)
                    .width(144.)
                    .height(310.)
                    .selected_text(display(*seconds))
                    .show_ui(ui, |ui| {
                        for t in acer_rgb_single_zone::settings::SleepTimers::OPTIONS {
                            ui.selectable_value(seconds, t, display(t));
                        }
                    });
            },
        );
    }
    fn row(&mut self, name: &str) -> Rect {
        let r = rect(self.x, self.y, self.w, self.h);
        label(
            self.ui,
            self.x + 18.,
            r.center().y,
            name,
            FontId::proportional(15.),
            INK,
        );
        self.y += self.h;
        r
    }
    fn slider(&mut self, name: &str, val: &mut f32, lo: f32, hi: f32, unit: &str) {
        let r = self.row(name);
        let cy = r.center().y;
        let width = self.w - 260.;
        self.ui.spacing_mut().slider_width = width;
        let mut slider = egui::Slider::new(val, lo..=hi)
            .show_value(false)
            .step_by(if hi > 10. { 0.1 } else { 0.01 });
        if hi > 30. {
            slider = slider.logarithmic(true);
        }
        self.ui
            .put(rect(self.x + 170., cy - 12., width, 24.), slider);
        let value = match unit {
            "%" => format!("{:.0}%", *val * 100.),
            "s" => format!("{:.1} s", *val),
            _ => format!("{:.2}{unit}", *val),
        };
        self.ui.painter().text(
            pos2(r.right() - 18., cy),
            Align2::RIGHT_CENTER,
            value,
            strong(14.),
            INK,
        );
    }
    fn color(&mut self, name: &str, hex: &mut String) {
        let r = self.row(name);
        let mut bytes = Color::parse(hex).unwrap_or_default().encode(1., 1.);
        let mut palettes = vec![
            [255, 81, 91],
            [255, 155, 55],
            [255, 214, 64],
            [69, 210, 130],
            [46, 178, 255],
            [114, 105, 255],
            [226, 101, 249],
            [255, 255, 255],
        ];
        if self.w < 510. {
            palettes.remove(2);
        }
        if self.w < 475. {
            palettes.remove(1);
        }
        for (i, c) in palettes.iter().enumerate() {
            let center = pos2(r.left() + 156. + i as f32 * 27., r.center().y);
            let hit = self
                .ui
                .interact(
                    Rect::from_center_size(center, Vec2::splat(26.)),
                    self.ui.id().with((name, i)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.clicked() {
                bytes = *c;
                *hex = format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            }
            if *c == bytes || hit.has_focus() {
                self.ui
                    .painter()
                    .circle_stroke(center, 12., Stroke::new(1.4_f32, INK));
            }
            self.ui.painter().circle_filled(
                center,
                if hit.hovered() { 10. } else { 9. },
                C::from_rgb(c[0], c[1], c[2]),
            );
        }
        let box_rect = rect(r.right() - 122., r.center().y - 13., 112., 28.);
        self.ui
            .scope_builder(egui::UiBuilder::new().max_rect(box_rect), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size = vec2(24., 24.);
                    if ui.color_edit_button_srgb(&mut bytes).changed() {
                        *hex = format!("{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2]);
                    }
                    ui.add(
                        egui::TextEdit::singleline(hex)
                            .desired_width(62.)
                            .font(egui::TextStyle::Monospace)
                            .char_limit(7),
                    );
                });
            });
    }
}

impl App {
    pub(super) fn panel(&mut self, ctx: &egui::Context) {
        let status = self.engine.status();
        if !self.hidden
            && (self.smoke.is_some()
                || self.running
                || (!self.preferences
                    && !self.reduced
                    && matches!(self.settings.effect.as_str(), "Rainbow" | "Breathing")))
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                let w = bounds.width();
                let h = bounds.height();
                let side = (w * 0.235).clamp(190., 235.);
                let x = side + 32.;
                let width = w - x - 32.;
                let foot = h - 76.;
                let paint = ui.painter().clone();
                paint.rect_filled(rect(0., 0., side, h), 0., C::from_rgb(36, 37, 42));
                paint.vline(side, 0.0..=h, Stroke::new(1.0_f32, EDGE));
                let texture = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new("mark")));
                let mark = texture.unwrap_or_else(|| {
                    let tex = ctx.load_texture(
                        "KeyPrism",
                        egui::ColorImage::from_rgba_unmultiplied([64, 64], &mark::pixels(64)),
                        Default::default(),
                    );
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("mark"), tex.clone()));
                    tex
                });
                paint.image(
                    mark.id(),
                    rect(16., 22., 38., 38.),
                    rect(0., 0., 1., 1.),
                    C::WHITE,
                );
                label(ui, 61., 40., "KeyPrism", strong(21.), INK);
                label(ui, 24., 93., "Effects", strong(13.), MUTED);
                for (i, (id, title, _)) in MODES
                    .iter()
                    .chain([("Settings", "Settings", "")].iter())
                    .enumerate()
                {
                    let r = rect(
                        12.,
                        if i == 5 {
                            foot + 17.
                        } else {
                            111. + i as f32 * 46.
                        },
                        side - 24.,
                        40.,
                    );
                    let selected = if i == 5 {
                        self.preferences
                    } else {
                        !self.preferences && self.settings.effect == *id
                    };
                    let response = ui
                        .interact(r, ui.id().with(id), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let shade = if selected {
                        C::from_rgb(51, 77, 114)
                    } else if response.hovered() {
                        ROW
                    } else {
                        C::TRANSPARENT
                    };
                    paint.rect_filled(
                        r,
                        9.,
                        if response.is_pointer_button_down_on() {
                            EDGE
                        } else {
                            shade
                        },
                    );
                    if response.has_focus() {
                        paint.rect_stroke(
                            r,
                            9.,
                            Stroke::new(1.0_f32, BLUE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    glyph(
                        ui,
                        pos2(36., r.center().y),
                        i,
                        if selected {
                            C::from_rgb(126, 199, 255)
                        } else {
                            MUTED
                        },
                    );
                    label(ui, 57., r.center().y, title, strong(15.), INK);
                    if response.clicked() {
                        self.preferences = i == 5;
                        if i != 5 && self.settings.effect != *id {
                            self.settings.effect = id.to_string();
                            self.preview_start = std::time::Instant::now();
                        }
                        self.message.clear();
                    }
                }
                let (_, title, sub) = MODES
                    .iter()
                    .find(|m| m.0 == self.settings.effect)
                    .unwrap_or(&MODES[0]);
                label(
                    ui,
                    x,
                    43.,
                    if self.preferences { "Settings" } else { title },
                    strong(27.),
                    INK,
                );
                let y = if self.preferences {
                    106.
                } else {
                    (foot
                        - if self.settings.effect == "Typing" {
                            258.
                        } else {
                            225.
                        })
                    .clamp(220., 310.)
                };
                let row_h = ((foot - y - 12.) / 5.).clamp(44., 54.);
                if self.preferences {
                    label(
                        ui,
                        x,
                        75.,
                        "Backlight sleep follows keyboard and mouse inactivity.",
                        FontId::proportional(14.),
                        MUTED,
                    );
                    let row_h = ((foot - y - 136.) / 7.).clamp(34., 52.);
                    paint.rect_filled(rect(x, y, width, row_h * 7.), 14., ROW);
                    let mut rows = Rows {
                        ui,
                        x,
                        y,
                        w: width,
                        h: row_h,
                    };
                    let old_timers = self.settings.sleep;
                    rows.sleep_timer("Sleep when plugged in", &mut self.settings.sleep.plugged_in);
                    rows.sleep_timer("Sleep on battery", &mut self.settings.sleep.battery);
                    if self.settings.sleep != old_timers {
                        self.engine.set_sleep_timers(self.settings.sleep);
                        if let Some(s) = self.applied.as_mut() {
                            s.sleep = self.settings.sleep;
                        }
                        self.message = "Save to keep these settings".into();
                    }
                    rows.slider("Output gamma", &mut self.settings.gamma, 1., 3., "");
                    let no_motion = self.reduced;
                    let before = (self.settings.keep_active, self.settings.diagnostics);
                    for (name, flag) in [
                        ("Keep lighting active", &mut self.settings.keep_active),
                        ("Local diagnostic log", &mut self.settings.diagnostics),
                        (
                            "Start saved effect at Windows sign-in",
                            &mut self.settings.startup,
                        ),
                        ("Reduce preview motion", &mut self.reduced),
                    ] {
                        let r = rows.row(name);
                        let toggle = rows
                            .ui
                            .interact(r, rows.ui.id().with(name), egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if toggle.clicked() {
                            *flag = !*flag;
                        }
                        toggle.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Checkbox,
                                true,
                                *flag,
                                name,
                            )
                        });
                        let amount = if no_motion {
                            u8::from(*flag) as f32
                        } else {
                            ctx.animate_bool_with_time(toggle.id, *flag, 0.14)
                        };
                        let track = rect(r.right() - 62., r.center().y - 12., 44., 24.);
                        paint.rect_filled(track, 12., C::from_gray(92).lerp_to_gamma(BLUE, amount));
                        if toggle.has_focus() {
                            paint.rect_stroke(
                                track.expand(2.),
                                14.,
                                Stroke::new(1.0_f32, BLUE),
                                egui::StrokeKind::Outside,
                            );
                        }
                        paint.circle_filled(
                            pos2(track.left() + 12. + 20. * amount, r.center().y),
                            10.,
                            C::WHITE,
                        );
                    }
                    for i in 1..7 {
                        paint.hline(
                            x + 18.0..=x + width - 18.,
                            y + i as f32 * row_h,
                            Stroke::new(1.0_f32, EDGE),
                        );
                    }
                    if before != (self.settings.keep_active, self.settings.diagnostics) {
                        self.engine
                            .configure(self.settings.keep_active, self.settings.diagnostics);
                        if let Some(s) = self.applied.as_mut() {
                            s.keep_active = self.settings.keep_active;
                            s.diagnostics = self.settings.diagnostics;
                        }
                        self.message = "Save to keep these settings".into();
                    }
                    let info = y + row_h * 7. + 22.;
                    label(
                        ui,
                        x,
                        info,
                        if status.log_failed {
                            "Diagnostic log unavailable or incomplete"
                        } else if !self.power_events {
                            "Windows power notifications unavailable"
                        } else {
                            "Acer Aspire 7   ·   A715-79G"
                        },
                        strong(16.),
                        INK,
                    );
                    label(
                        ui,
                        x,
                        info + 24.,
                        &format!(
                            "{} updates   ·   {} refreshes   ·   {:.1} ms last write",
                            status.hardware.writes,
                            status.refreshes,
                            status.hardware.last_latency_ms
                        ),
                        FontId::proportional(14.),
                        MUTED,
                    );
                    label(
                        ui,
                        x,
                        info + 48.,
                        "Keep lighting active refreshes colors until the sleep timer expires.",
                        FontId::proportional(14.),
                        MUTED,
                    );
                    if action(
                        ui,
                        rect(x + 146., info + 68., 154., 34.),
                        "Open log folder",
                        false,
                    ) {
                        let dir = Settings::path().parent().unwrap().to_owned();
                        if std::fs::create_dir_all(&dir)
                            .and_then(|_| {
                                std::process::Command::new("explorer.exe").arg(dir).spawn()
                            })
                            .is_err()
                        {
                            self.message = "Cannot open log folder".into();
                        }
                    }
                    if action(ui, rect(x, info + 68., 132., 34.), "Quit KeyPrism", false) {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                } else {
                    label(ui, x, 77., sub, FontId::proportional(14.), MUTED);
                    let mode = rect(w - 224., 26., 192., 34.);
                    paint.rect_filled(mode, 10., ROW);
                    for (i, name) in ["Preview", "Keyboard"].iter().enumerate() {
                        let r = rect(mode.left() + 3. + i as f32 * 93., mode.top() + 3., 93., 28.);
                        let hit = ui
                            .interact(r, ui.id().with(name), egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if hit.clicked() && self.smoke.is_none() {
                            self.output_live = i == 1;
                            self.message.clear();
                        }
                        let active = self.output_live == (i == 1);
                        if active || hit.hovered() {
                            paint.rect_filled(
                                r,
                                7.,
                                if active {
                                    C::from_rgb(74, 76, 84)
                                } else {
                                    EDGE
                                },
                            );
                        }
                        paint.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            name,
                            strong(13.),
                            if active { INK } else { MUTED },
                        );
                    }
                    let mut rows = Rows {
                        ui,
                        x,
                        y,
                        w: width,
                        h: row_h,
                    };
                    let s = &mut self.settings;
                    let count = match s.effect.as_str() {
                        "Typing" => 5,
                        "Static" | "Music" => 2,
                        "Breathing" => 4,
                        _ => 3,
                    };
                    paint.rect_filled(rect(x, y, width, row_h * count as f32), 14., ROW);
                    for i in 1..count {
                        paint.hline(
                            x + 18.0..=x + width - 18.,
                            y + i as f32 * row_h,
                            Stroke::new(1.0_f32, EDGE),
                        );
                    }
                    rows.slider("Brightness", &mut s.brightness, 0., 1., "%");
                    match s.effect.as_str() {
                        "Typing" => {
                            rows.color("Idle color", &mut s.color);
                            rows.color("Flash color", &mut s.flash_color);
                            rows.slider("Flash intensity", &mut s.intensity, 0., 1., "%");
                            rows.slider("Fade time", &mut s.decay, 0.1, 10., "s");
                        }
                        "Breathing" => {
                            rows.color("Color", &mut s.color);
                            rows.slider("Breath duration", &mut s.duration, 0.2, 120., "s");
                            rows.slider("Minimum light", &mut s.minimum, 0., 1., "%");
                        }
                        "Rainbow" => {
                            rows.slider("Cycle duration", &mut s.duration, 0.2, 120., "s");
                            rows.slider("Saturation", &mut s.saturation, 0., 1., "%");
                        }
                        "Music" => rows.slider("Sensitivity", &mut s.sensitivity, 0.1, 5., "×"),
                        _ => rows.color("Color", &mut s.color),
                    }
                    let t = (if self.reduced {
                        0.
                    } else {
                        self.preview_start.elapsed().as_secs_f64()
                    }) + 0.5 * s.duration as f64;
                    let preview = if self.running && status.asleep {
                        [0; 3]
                    } else if self.running
                        && status.active_effect == s.effect
                        && !self.reduced
                        && self.applied.as_ref() == Some(s)
                    {
                        status.hardware.last_rgb.unwrap_or_default()
                    } else if s.effect == "Music" {
                        Color::parse("579aff")
                            .unwrap()
                            .encode(s.brightness, s.gamma)
                    } else {
                        self.effect()
                            .map(|fx| {
                                acer_rgb_single_zone::effects::EffectState::new(fx, 0.)
                                    .frame(t, 0.1, false, None)
                                    .encode(self.settings.brightness, self.settings.gamma)
                            })
                            .unwrap_or_default()
                    };
                    keyboard(ui, rect(x + 3., 109., width - 6., y - 136.), preview);
                }
                paint.hline(side..=w, foot, Stroke::new(1.0_f32, EDGE));
                let b = foot + 20.;
                let active = if self.live { "Keyboard" } else { "Preview" };
                let state = if self.running && status.asleep {
                    format!("{active}  ·  Backlight asleep")
                } else if self.running {
                    format!("{}  ·  {}", active, status.active_effect)
                } else {
                    "Ready".into()
                };
                let msg = status
                    .error
                    .as_deref()
                    .unwrap_or(if !self.message.is_empty() {
                        &self.message
                    } else if self.running && status.audio_status.contains("unavailable") {
                        &status.audio_status
                    } else {
                        &state
                    });
                let buttons = w - 32. - if self.running { 304. } else { 222. };
                paint.circle_filled(
                    pos2(x + 4., b + 18.),
                    4.,
                    if status.error.is_some() {
                        C::LIGHT_RED
                    } else if self.running {
                        C::from_rgb(54, 209, 121)
                    } else {
                        MUTED
                    },
                );
                let info = rect(x + 16., b - 10., buttons - x - 25., 56.);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(info)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(msg).size(13.).color(MUTED)).truncate(),
                        )
                        .on_hover_text(msg);
                    },
                );
                if self.running && action(ui, rect(buttons, b, 70., 36.), "Stop", false) {
                    self.engine.stop();
                    self.hook = None;
                    self.running = false;
                    self.message = "Stopped".into();
                }
                if action(ui, rect(w - 254., b, 86., 36.), "Save", false) {
                    self.save_settings();
                }
                if action(
                    ui,
                    rect(w - 158., b, 126., 36.),
                    if self.output_live {
                        "Apply to keys"
                    } else {
                        "Run preview"
                    },
                    true,
                ) {
                    self.apply();
                }
            });
    }
}
