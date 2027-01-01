#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod cps;

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("Cette application nécessite Windows.");
}

#[cfg(target_os = "windows")]
mod app {
    use arc_swap::ArcSwap;
    use eframe::egui;
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST},
        UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
            KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
            MAPVK_VK_TO_VSC_EX,
        },
    };

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn timeBeginPeriod(period: u32) -> u32;
    }

    const VK_INSERT: u32 = 0x2D;
    const VK_F6: u32 = 0x75;
    const VK_F7: u32 = 0x76;
    const VK_F8: u32 = 0x77;
    const VK_F9: u32 = 0x78;
    const VK_SPACE: u32 = 0x20;
    const VK_ENTER: u32 = 0x0D;
    const VK_SHIFT: u32 = 0x10;
    const VK_CTRL: u32 = 0x11;
    const VK_ALT: u32 = 0x12;
    const VK_A: u32 = 0x41;
    const VK_S: u32 = 0x53;
    const VK_D: u32 = 0x44;
    const VK_W: u32 = 0x57;
    const VK_E: u32 = 0x45;
    const VK_Q: u32 = 0x51;
    const VK_R: u32 = 0x52;
    const VK_X: u32 = 0x58;
    const VK_C: u32 = 0x43;

    const PINK: egui::Color32 = egui::Color32::from_rgb(255, 117, 190);
    const PALE_PINK: egui::Color32 = egui::Color32::from_rgb(255, 224, 240);
    const BG: egui::Color32 = egui::Color32::from_rgb(20, 13, 27);
    // Semi-transparent surfaces create a subtle frosted-glass effect over the plum background.
    fn panel_color() -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(72, 43, 76, 178) }
    fn border_color() -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(255, 190, 224, 48) }
    const MUTED: egui::Color32 = egui::Color32::from_rgb(194, 169, 194);

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode { Hold, Toggle }

    #[derive(Clone, Copy)]
    struct KeyStroke { down: INPUT, up: INPUT }

    unsafe impl Send for KeyStroke {}
    unsafe impl Sync for KeyStroke {}

    fn make_input(scan: u32, extended: bool, up: bool) -> INPUT {
        let mut flags = KEYEVENTF_SCANCODE;
        if extended { flags |= KEYEVENTF_EXTENDEDKEY; }
        if up { flags |= KEYEVENTF_KEYUP; }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0, wScan: scan as u16, dwFlags: flags, time: 0, dwExtraInfo: 0,
                },
            },
        }
    }

    fn stroke(vk: u32) -> KeyStroke {
        let mapped = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC_EX) };
        let scan = mapped & 0xFF;
        let extended = (mapped & 0xFF00) != 0;
        KeyStroke { down: make_input(scan, extended, false), up: make_input(scan, extended, true) }
    }

    #[derive(Clone)]
    struct Config {
        hotkey_vk: u32,
        mode: Mode,
        cps: u16,
        first: KeyStroke,
        second: KeyStroke,
    }

    impl Config {
        fn new() -> Self {
            Self { hotkey_vk: VK_F6, mode: Mode::Toggle, cps: 20, first: stroke(VK_A), second: stroke(VK_S) }
        }
    }

    struct Shared {
        config: Arc<ArcSwap<Config>>,
        active: Arc<AtomicBool>,
        visible: Arc<AtomicBool>,
        running: Arc<AtomicBool>,
    }

    fn key_down(vk: u32) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn inject(input: &INPUT) {
        unsafe { SendInput(1, input, std::mem::size_of::<INPUT>() as i32); }
    }

    fn hybrid_wait(duration: Duration) {
        if duration.is_zero() { return; }
        let start = Instant::now();
        let spin = Duration::from_micros(250);
        if duration > spin { thread::sleep(duration - spin); }
        while start.elapsed() < duration { std::hint::spin_loop(); }
    }

    fn listener(shared: Shared) {
        unsafe {
            timeBeginPeriod(1);
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
        let mut previous_hotkey = false;
        let mut previous_insert = false;
        while shared.running.load(Ordering::Acquire) {
            let cfg = shared.config.load();
            let hotkey = key_down(cfg.hotkey_vk);
            if hotkey && !previous_hotkey {
                match cfg.mode {
                    Mode::Toggle => {
                        let old = shared.active.load(Ordering::Relaxed);
                        shared.active.store(!old, Ordering::Release);
                    }
                    Mode::Hold => shared.active.store(true, Ordering::Release),
                }
            }
            if cfg.mode == Mode::Hold { shared.active.store(hotkey, Ordering::Release); }
            previous_hotkey = hotkey;
            let insert = key_down(VK_INSERT);
            if insert && !previous_insert {
                let shown = shared.visible.load(Ordering::Relaxed);
                shared.visible.store(!shown, Ordering::Release);
            }
            previous_insert = insert;
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn worker(shared: Shared) {
        unsafe {
            timeBeginPeriod(1);
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
        while shared.running.load(Ordering::Acquire) {
            if !shared.active.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(3));
                continue;
            }
            let cfg = shared.config.load();
            inject(&cfg.first.down);
            inject(&cfg.first.up);
            inject(&cfg.second.down);
            inject(&cfg.second.up);
            // CPS is the number of taps per second for EACH configured key.
            hybrid_wait(crate::cps::interval(cfg.cps));
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum CaptureTarget { First, Second, Hotkey }

    fn key_name(vk: u32) -> String {
        match vk {
            0x08 => "Retour arrière".into(), 0x09 => "Tab".into(),
            0x0D => "Entrée".into(), 0x10 => "Maj".into(),
            0x11 => "Ctrl".into(), 0x12 => "Alt".into(),
            0x1B => "Échap".into(), 0x20 => "Espace".into(),
            0x21 => "Page préc.".into(), 0x22 => "Page suiv.".into(),
            0x23 => "Fin".into(), 0x24 => "Début".into(),
            0x25 => "←".into(), 0x26 => "↑".into(),
            0x27 => "→".into(), 0x28 => "↓".into(),
            0x2D => "Insert".into(), 0x2E => "Suppr".into(),
            0x41..=0x5A => char::from_u32(vk).unwrap().to_string(),
            0x30..=0x39 => char::from_u32(vk).unwrap().to_string(),
            0x60..=0x69 => format!("Pavé {}", vk - 0x60),
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            _ => format!("VK {:02X}", vk),
        }
    }

    fn is_capture_candidate(vk: u32) -> bool {
        !(1..=6).contains(&vk) && vk != 0x07 && vk != 0x0A && vk != 0x0B
            && vk != 0x0C && vk != 0x0E && vk != 0x0F
    }

    pub struct MacroApp {
        shared: Shared,
        first_vk: u32,
        second_vk: u32,
        hotkey_vk: u32,
        mode: Mode,
        cps: u16,
        capture: Option<CaptureTarget>,
        previous_keys: [bool; 256],
        tab: u8,
    }

    impl MacroApp {
        pub fn new() -> Self {
            let config = Arc::new(ArcSwap::from_pointee(Config::new()));
            let active = Arc::new(AtomicBool::new(false));
            let visible = Arc::new(AtomicBool::new(true));
            let running = Arc::new(AtomicBool::new(true));
            let shared = Shared { config: config.clone(), active: active.clone(), visible: visible.clone(), running: running.clone() };
            let listener_shared = Shared { config: config.clone(), active: active.clone(), visible: visible.clone(), running: running.clone() };
            let worker_shared = Shared { config, active, visible, running };
            thread::Builder::new().name("macro-listener".into()).spawn(move || listener(listener_shared)).expect("listener");
            thread::Builder::new().name("macro-worker".into()).spawn(move || worker(worker_shared)).expect("worker");
            Self { shared, first_vk: VK_A, second_vk: VK_S, hotkey_vk: VK_F6, mode: Mode::Toggle, cps: 20, capture: None, previous_keys: [false; 256], tab: 0 }
        }

        fn publish(&self) {
            self.shared.config.store(Arc::new(Config {
                hotkey_vk: self.hotkey_vk,
                mode: self.mode,
                cps: self.cps.clamp(1, 300),
                first: stroke(self.first_vk),
                second: stroke(self.second_vk),
            }));
        }
    }

    impl MacroApp {
        fn poll_new_key(&mut self) -> Option<u32> {
            for vk in 1u32..=255 {
                let down = key_down(vk);
                let was_down = self.previous_keys[vk as usize];
                self.previous_keys[vk as usize] = down;
                if down && !was_down && is_capture_candidate(vk) { return Some(vk); }
            }
            None
        }
    }

    impl eframe::App for MacroApp {
        fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.shared.running.store(false, Ordering::Release);
                self.shared.active.store(false, Ordering::Release);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(
                self.shared.visible.load(Ordering::Acquire)
            ));

            let now = ctx.input(|i| i.time);
            let pulse = ((now * 2.2).sin() * 0.5 + 0.5) as f32;
            let glow_alpha = (38.0 + pulse * 34.0) as u8;
            let active = self.shared.active.load(Ordering::Acquire);
            let mut changed = false;

            if self.capture.is_some() {
                if let Some(vk) = self.poll_new_key() {
                    if vk == 0x1B {
                        self.capture = None;
                    } else {
                        match self.capture {
                            Some(CaptureTarget::First) => self.first_vk = vk,
                            Some(CaptureTarget::Second) => self.second_vk = vk,
                            Some(CaptureTarget::Hotkey) => self.hotkey_vk = vk,
                            None => {}
                        }
                        self.capture = None;
                        changed = true;
                    }
                }
            } else {
                let _ = self.poll_new_key();
            }

            let mut style = (*ctx.style()).clone();
            style.visuals.dark_mode = true;
            style.visuals.panel_fill = egui::Color32::TRANSPARENT;
            style.visuals.window_fill = egui::Color32::TRANSPARENT;
            style.visuals.extreme_bg_color = egui::Color32::from_rgb(28, 8, 28);
            style.visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(43, 13, 43);
            style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(69, 39, 59);
            style.visuals.widgets.inactive.fg_stroke.color = egui::Color32::from_rgb(255, 225, 247);
            style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(91, 48, 72);
            style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(132, 67, 98);
            style.visuals.selection.bg_fill = egui::Color32::from_rgb(255, 20, 147);
            style.visuals.selection.stroke.color = egui::Color32::WHITE;
            style.spacing.item_spacing = egui::vec2(9.0, 9.0);
            style.spacing.button_padding = egui::vec2(12.0, 8.0);
            style.visuals.window_rounding = egui::Rounding::same(20.0);
            ctx.set_style(style);

            let shell = egui::Color32::from_rgba_unmultiplied(25, 7, 27, 232);
            let panel = egui::Color32::from_rgba_unmultiplied(61, 13, 58, 218);
            let panel_soft = egui::Color32::from_rgba_unmultiplied(48, 12, 48, 210);
            let pink = egui::Color32::from_rgb(213, 126, 166);
            let pale = egui::Color32::from_rgb(255, 225, 246);
            let muted = egui::Color32::from_rgb(190, 151, 184);
            let outline = egui::Color32::from_rgba_unmultiplied(220, 145, 177, 75);
            let mut toggle_from_ui = false;

            egui::CentralPanel::default()
                .frame(egui::Frame::none()
                    .fill(shell)
                    .stroke(egui::Stroke::new(1.0, outline))
                    .rounding(egui::Rounding::same(20.0))
                    .inner_margin(egui::Margin::same(16.0)))
                .show(ctx, |ui| {
                    // Frameless overlay: this header is the drag handle, not a title bar.
                    let header_width = ui.available_width();
                    let header = ui.allocate_ui_with_layout(
                        egui::vec2(header_width, 42.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let icon_rect = ui.allocate_space(egui::vec2(38.0, 38.0)).1;
                            ui.painter().rect_filled(icon_rect, 12.0, egui::Color32::from_rgb(91, 48, 70));
                            ui.painter().text(icon_rect.center(), egui::Align2::CENTER_CENTER,
                                "✦", egui::FontId::proportional(23.0), pale);
                            ui.add_space(9.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("NOVA  /  MACRO").size(17.0).strong().color(pale));
                                ui.label(egui::RichText::new("KEYBOARD CONTROL  •  RUST").size(8.5).strong().color(muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(egui::RichText::new("●  ONLINE").size(9.0).strong().color(pink));
                            });
                        }
                    );
                    let drag = ui.interact(header.response.rect, ui.id().with("overlay_drag"), egui::Sense::click_and_drag());
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        for (index, label) in ["CORE", "BINDS", "PROFILES"].iter().enumerate() {
                            let selected = self.tab == index as u8;
                            let button = egui::Button::new(
                                egui::RichText::new(*label).size(11.0).strong()
                                    .color(if selected { pale } else { muted })
                            ).fill(if selected {
                                egui::Color32::from_rgba_unmultiplied(205, 119, 157, 30)
                            } else { egui::Color32::TRANSPARENT })
                            .rounding(egui::Rounding::same(6.0))
                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(220, 170, 195, 32)));
                            if ui.add(button).clicked() { self.tab = index as u8; }
                            if selected {
                                let r = ui.min_rect();
                                ui.painter().line_segment(
                                    [egui::pos2(r.left()+3.0, r.bottom()-1.0), egui::pos2(r.right()-3.0, r.bottom()-1.0)],
                                    egui::Stroke::new(2.5, pink)
                                );
                            }
                        }
                    });
                    ui.add_space(7.0);
                    ui.painter().line_segment(
                        [egui::pos2(ui.min_rect().left() + 1.0, ui.cursor().top()),
                         egui::pos2(ui.min_rect().right() - 1.0, ui.cursor().top())],
                        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(220, 145, 177, 42))
                    );
                    ui.add_space(9.0);

                    if self.tab == 0 {
                    // Main control card.
                    egui::Frame::none()
                        .fill(panel)
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(220, 145, 177, 42)))
                        .rounding(egui::Rounding::same(16.0))
                        .inner_margin(egui::Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("CONTROL MODULE").size(9.0).strong().color(pink));
                                    ui.label(egui::RichText::new(if active { "MACRO ACTIVE" } else { "SYSTEM READY" }).size(20.0).strong().color(pale));
                                    ui.label(egui::RichText::new(if active { "Input sequence is running" } else { "Waiting for your command" }).size(9.0).color(muted));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let dot = if active { pink } else { muted };
                                    ui.painter().circle_filled(ui.cursor().min + egui::vec2(7.0, 12.0), 5.0, dot);
                                    ui.add_space(15.0);
                                    ui.label(egui::RichText::new(if active { "RUNNING" } else { "STANDBY" }).size(9.0).strong().color(dot));
                                });
                            });
                            ui.add_space(12.0);
                            let button_text = if active { "STOP  /  DISABLE" } else { "START  /  ENABLE" };
                            let button_color = if active { egui::Color32::from_rgb(105, 61, 82) } else { egui::Color32::from_rgb(151, 82, 111) };
                            if ui.add_sized([ui.available_width(), 48.0],
                                egui::Button::new(egui::RichText::new(button_text).size(14.0).strong().color(egui::Color32::WHITE))
                                    .fill(button_color)
                                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 220, 240, 38)))
                                    .rounding(egui::Rounding::same(12.0))
                            ).clicked() {
                                toggle_from_ui = true;
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("{} CPS", self.cps)).size(23.0).strong().color(pale));
                                ui.add_space(5.0);
                                ui.label(egui::RichText::new("PER KEY  /  LIMIT 300").size(8.0).strong().color(muted));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new("F6").size(10.0).strong().color(pale));
                                    ui.label(egui::RichText::new("DEFAULT HOTKEY").size(8.0).color(muted));
                                });
                            });
                        });

                    if toggle_from_ui {
                        self.shared.active.store(!active, Ordering::Release);
                    }

                    ui.add_space(13.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("02  /  SPEED CONTROL").size(10.0).strong().color(pink));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{}/300", self.cps)).size(10.0).strong().color(pale));
                        });
                    });
                    ui.add_space(4.0);
                    egui::Frame::none().fill(panel_soft)
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            changed |= ui.add(egui::Slider::new(&mut self.cps, 1..=300).show_value(false)).changed();
                            ui.horizontal(|ui| {
                                for value in [10, 30, 60, 120, 300] {
                                    let selected = self.cps == value;
                                    if ui.add(egui::Button::new(egui::RichText::new(value.to_string()).size(8.0).strong())
                                        .fill(if selected { egui::Color32::from_rgb(119, 72, 92) } else { egui::Color32::from_rgb(76, 43, 61) })
                                    ).clicked() {
                                        self.cps = value;
                                        changed = true;
                                    }
                                }
                            });
                        });

                    ui.add_space(9.0);
                    egui::Frame::none().fill(panel_soft)
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("TRIGGER MODE").size(8.0).strong().color(muted));
                                    ui.label(egui::RichText::new(if self.mode == Mode::Toggle { "Toggle" } else { "Hold" }).size(14.0).strong().color(pale));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.selectable_label(self.mode == Mode::Toggle, "TOGGLE").clicked() {
                                        self.mode = Mode::Toggle;
                                        changed = true;
                                    }
                                    if ui.selectable_label(self.mode == Mode::Hold, "HOLD").clicked() {
                                        self.mode = Mode::Hold;
                                        changed = true;
                                    }
                                });
                            });
                        });

                    }

                    if self.tab == 1 {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("01  /  KEY BINDINGS").size(10.0).strong().color(pink));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("CUSTOM INPUT").size(8.0).strong().color(muted));
                        });
                    });
                    ui.add_space(6.0);

                    ui.columns(2, |cols| {
                        for (index, col) in cols.iter_mut().enumerate() {
                            let target = if index == 0 { CaptureTarget::First } else { CaptureTarget::Second };
                            let vk = if index == 0 { self.first_vk } else { self.second_vk };
                            egui::Frame::none().fill(panel_soft)
                                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 60, 170, 55)))
                                .rounding(egui::Rounding::same(10.0))
                                .inner_margin(egui::Margin::same(11.0))
                                .show(col, |ui| {
                                    ui.label(egui::RichText::new(if index == 0 { "KEY  /  A" } else { "KEY  /  B" }).size(8.0).strong().color(muted));
                                    ui.add_space(3.0);
                                    ui.label(egui::RichText::new(key_name(vk)).size(28.0).strong().color(pale));
                                    ui.add_space(7.0);
                                    let listening = self.capture == Some(target);
                                    let label = if listening { "PRESS A KEY..." } else { "REBIND" };
                                    if ui.add_sized([ui.available_width(), 29.0],
                                        egui::Button::new(egui::RichText::new(label).size(8.0).strong())
                                    ).clicked() {
                                        self.capture = Some(target);
                                    }
                                });
                        }
                    });

                    ui.add_space(9.0);
                    egui::Frame::none().fill(panel_soft)
                        .rounding(egui::Rounding::same(13.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("ACTIVATION HOTKEY").size(8.0).strong().color(muted));
                                    ui.label(egui::RichText::new(key_name(self.hotkey_vk)).size(16.0).strong().color(pale));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button(egui::RichText::new(if self.capture == Some(CaptureTarget::Hotkey) { "LISTENING..." } else { "CHANGE KEY" }).size(8.0).strong()).clicked() {
                                        self.capture = Some(CaptureTarget::Hotkey);
                                    }
                                });
                            });
                            if self.capture.is_some() {
                                ui.label(egui::RichText::new("Press a key • ESC cancels capture").size(8.0).color(pink));
                            }
                        });

                    }

                    if self.tab == 2 {
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new("03  /  PROFILES").size(10.0).strong().color(pink));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("QUICK CONFIGURATIONS").size(9.0).strong().color(muted));
                        for (name, cps, mode) in [("SOFT", 10u16, Mode::Toggle), ("BALANCED", 30u16, Mode::Toggle), ("FAST", 60u16, Mode::Hold), ("MAX", 300u16, Mode::Hold)] {
                            let selected = self.cps == cps && self.mode == mode;
                            egui::Frame::none().fill(panel_soft).rounding(egui::Rounding::same(10.0)).inner_margin(egui::Margin::symmetric(12.0, 9.0)).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(name).size(11.0).strong().color(pale));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::Button::new(if selected { "SELECTED" } else { "APPLY" }).fill(if selected { egui::Color32::from_rgb(119, 72, 92) } else { egui::Color32::from_rgb(76,43,61) })).clicked() {
                                            self.cps = cps; self.mode = mode; changed = true;
                                        }
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        }
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Profiles change speed and trigger mode. Your key binds stay untouched.").size(9.0).color(muted));
                    }

                    if changed {
                        self.publish();
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("INSERT").size(9.0).strong().color(pale));
                        ui.label(egui::RichText::new("HIDE / SHOW OVERLAY").size(8.0).color(muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("NOVA  •  BUILD 02").size(8.0).strong().color(muted));
                        });
                    });
                });

            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

}

#[cfg(target_os = "windows")]
fn main() -> eframe::Result<()> {
    use app::MacroApp;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([460.0, 690.0])
            .with_min_inner_size([460.0, 690.0])
            .with_max_inner_size([460.0, 690.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_title("NOVA Macro"),
        ..Default::default()
    };
    eframe::run_native("NOVA Macro", options, Box::new(|_cc| Ok(Box::new(MacroApp::new()))))
}
