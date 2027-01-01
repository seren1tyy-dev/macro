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
            atomic::{AtomicBool, AtomicU64, Ordering},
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
        clicks: Arc<AtomicU64>,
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
                        if old { shared.clicks.store(0, Ordering::Release); }
                    }
                    Mode::Hold => shared.active.store(true, Ordering::Release),
                }
            }
            if cfg.mode == Mode::Hold {
                let was_active = shared.active.swap(hotkey, Ordering::AcqRel);
                if was_active && !hotkey { shared.clicks.store(0, Ordering::Release); }
            }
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
            shared.clicks.fetch_add(2, Ordering::Relaxed); // Two configured key taps are emitted per cycle.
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
        counter_enabled: bool,
        snow_enabled: bool,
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
            let clicks = Arc::new(AtomicU64::new(0));
            let shared = Shared { config: config.clone(), active: active.clone(), visible: visible.clone(), running: running.clone(), clicks: clicks.clone() };
            let listener_shared = Shared { config: config.clone(), active: active.clone(), visible: visible.clone(), running: running.clone(), clicks: clicks.clone() };
            let worker_shared = Shared { config, active, visible, running, clicks };
            thread::Builder::new().name("macro-listener".into()).spawn(move || listener(listener_shared)).expect("listener");
            thread::Builder::new().name("macro-worker".into()).spawn(move || worker(worker_shared)).expect("worker");
            Self { shared, counter_enabled: false, snow_enabled: false, first_vk: VK_A, second_vk: VK_S, hotkey_vk: VK_F6, mode: Mode::Toggle, cps: 20, capture: None, previous_keys: [false; 256], tab: 0 }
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

            let mut changed = false;
            if self.capture.is_some() {
                if let Some(vk) = self.poll_new_key() {
                    if vk == 0x1B { self.capture = None; }
                    else {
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
            } else { let _ = self.poll_new_key(); }

            let mut style = (*ctx.style()).clone();
            style.visuals.dark_mode = true;
            style.visuals.panel_fill = egui::Color32::TRANSPARENT;
            style.visuals.window_fill = egui::Color32::TRANSPARENT;
            style.visuals.extreme_bg_color = egui::Color32::from_rgb(17, 15, 22);
            style.visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(28, 25, 34);
            style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(42, 37, 49);
            style.visuals.widgets.inactive.fg_stroke.color = egui::Color32::from_rgb(232, 224, 235);
            style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(65, 48, 65);
            style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(112, 67, 94);
            style.visuals.selection.bg_fill = egui::Color32::from_rgb(191, 105, 151);
            style.visuals.selection.stroke.color = egui::Color32::WHITE;
            style.spacing.item_spacing = egui::vec2(8.0, 7.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);
            style.visuals.window_rounding = egui::Rounding::same(9.0);
            ctx.set_style(style);

            let bg = egui::Color32::from_rgb(17, 15, 22);
            let sidebar = egui::Color32::from_rgb(21, 18, 27);
            let card = egui::Color32::from_rgb(25, 22, 31);
            let card_alt = egui::Color32::from_rgb(30, 26, 36);
            let line = egui::Color32::from_rgb(49, 42, 55);
            let pink = egui::Color32::from_rgb(218, 119, 169);
            let pale = egui::Color32::from_rgb(244, 235, 243);
            let muted = egui::Color32::from_rgb(151, 139, 154);
            let active = self.shared.active.load(Ordering::Acquire);
            let mut toggle_from_ui = false;

            let card_frame = |fill: egui::Color32| egui::Frame::none()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, line))
                .rounding(egui::Rounding::same(7.0))
                .inner_margin(egui::Margin::same(12.0));

            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(bg).stroke(egui::Stroke::new(1.0, line))
                    .rounding(egui::Rounding::same(9.0)).inner_margin(egui::Margin::same(0.0)))
                .show(ctx, |ui| {
                    let full = ui.available_size();
                    let drag_bar = ui.allocate_response(egui::vec2(full.x, 25.0), egui::Sense::click_and_drag());
                    ui.painter().text(drag_bar.rect.left_center() + egui::vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, "NOVA  /  MACRO CONTROL", egui::FontId::proportional(9.0), pale);
                    ui.painter().text(drag_bar.rect.right_center() - egui::vec2(12.0, 0.0), egui::Align2::RIGHT_CENTER, "DRAG TO MOVE   •   INSERT TO HIDE", egui::FontId::proportional(8.0), muted);
                    if drag_bar.dragged() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(168.0, full.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                            egui::Frame::none().fill(sidebar).inner_margin(egui::Margin::same(13.0)).show(ui, |ui| {
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    let r = ui.allocate_space(egui::vec2(27.0, 27.0)).1;
                                    ui.painter().rect_filled(r, 6.0, egui::Color32::from_rgb(75, 43, 66));
                                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "N", egui::FontId::proportional(17.0), pale);
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new("NOVA").size(15.0).strong().color(pale));
                                        ui.label(egui::RichText::new("MACRO  /  02").size(8.0).color(muted));
                                    });
                                });
                                ui.add_space(22.0);
                                ui.label(egui::RichText::new("WORKSPACE").size(8.0).strong().color(muted));
                                ui.add_space(7.0);
                                for (index, label, glyph) in [(0u8, "Overview", "◈"), (1, "Key binds", "⌘"), (2, "Profiles", "▤")] {
                                    let selected = self.tab == index;
                                    let fill = if selected { egui::Color32::from_rgb(53, 37, 51) } else { egui::Color32::TRANSPARENT };
                                    let response = ui.add_sized([140.0, 34.0],
                                        egui::Button::new(egui::RichText::new(format!("{}    {}", glyph, label)).size(10.5)
                                            .strong().color(if selected { pale } else { muted }))
                                            .fill(fill).rounding(egui::Rounding::same(5.0))
                                            .stroke(egui::Stroke::new(1.0, if selected { egui::Color32::from_rgb(91, 58, 80) } else { egui::Color32::TRANSPARENT }))
                                    );
                                    if response.clicked() { self.tab = index; }
                                }
                                ui.add_space(18.0);
                                ui.label(egui::RichText::new("STATUS").size(8.0).strong().color(muted));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.painter().circle_filled(ui.cursor().min + egui::vec2(4.0, 7.0), 3.5, if active { pink } else { egui::Color32::from_rgb(103, 151, 119) });
                                    ui.add_space(10.0);
                                    ui.label(egui::RichText::new(if active { "Running" } else { "Standby" }).size(10.0).color(pale));
                                });
                                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                                    ui.label(egui::RichText::new("INSERT  /  HIDE MENU").size(7.5).color(muted));
                                    ui.label(egui::RichText::new("NOVA  •  WINDOWS").size(8.0).strong().color(pink));
                                });
                            });
                        });

                        ui.allocate_ui_with_layout(egui::vec2((full.x - 168.0).max(100.0), full.y),
                            egui::Layout::top_down(egui::Align::Min), |ui| {
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            ui.add_space(13.0);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(match self.tab { 0 => "Dashboard", 1 => "Key bindings", _ => "Profiles" }).size(17.0).strong().color(pale));
                                    ui.label(egui::RichText::new(match self.tab { 0 => "Manage your input settings", 1 => "Configure your keys and activation", _ => "Choose a saved configuration" }).size(9.0).color(muted));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new("●  LOCAL").size(8.0).strong().color(pink));
                                });
                            });
                            ui.add_space(11.0);
                            ui.painter().line_segment([ui.cursor().left_top(), egui::pos2(ui.max_rect().right()-12.0, ui.cursor().top())], egui::Stroke::new(1.0, line));
                            ui.add_space(12.0);

                            if self.tab == 0 {
                                ui.columns(2, |cols| {
                                    cols[0].vertical(|ui| {
                                        card_frame(card).show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new("●").color(pink));
                                                ui.label(egui::RichText::new("AUTOMATION").size(9.0).strong().color(pale));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(egui::RichText::new(if active { "ON" } else { "OFF" }).size(8.0).strong().color(if active { pink } else { muted }));
                                                });
                                            });
                                            ui.add_space(8.0);
                                            ui.label(egui::RichText::new("Macro engine").size(11.0).strong().color(pale));
                                            ui.label(egui::RichText::new("Run the configured two-key sequence.").size(8.0).color(muted));
                                            ui.add_space(7.0);
                                            if ui.add_sized([ui.available_width(), 31.0], egui::Button::new(if active { "Disable macro" } else { "Enable macro" }).fill(if active { egui::Color32::from_rgb(66, 43, 57) } else { egui::Color32::from_rgb(112, 65, 91) }).rounding(egui::Rounding::same(5.0))).clicked() { toggle_from_ui = true; }
                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new("Speed").size(9.0).color(muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(egui::RichText::new(format!("{} CPS", self.cps)).size(10.0).strong().color(pale)); });
                                            });
                                            changed |= ui.add(egui::Slider::new(&mut self.cps, 1..=300).show_value(false)).changed();
                                            ui.horizontal(|ui| {
                                                for v in [10u16, 20, 40, 60, 120] {
                                                    if ui.add(egui::Button::new(v.to_string()).fill(if self.cps == v { egui::Color32::from_rgb(91, 57, 78) } else { card_alt }).rounding(egui::Rounding::same(4.0))).clicked() { self.cps = v; changed = true; }
                                                }
                                            });
                                        });
                                        ui.add_space(9.0);
                                        card_frame(card).show(ui, |ui| {
                                            ui.label(egui::RichText::new("TRIGGER").size(9.0).strong().color(pink));
                                            ui.add_space(5.0);
                                            ui.label(egui::RichText::new("Activation mode").size(10.0).color(pale));
                                            ui.horizontal(|ui| {
                                                if ui.selectable_label(self.mode == Mode::Toggle, "Toggle").clicked() { self.mode = Mode::Toggle; changed = true; }
                                                if ui.selectable_label(self.mode == Mode::Hold, "Hold").clicked() { self.mode = Mode::Hold; changed = true; }
                                            });
                                            ui.add_space(4.0);
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new("Hotkey").size(9.0).color(muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if ui.button(key_name(self.hotkey_vk)).clicked() { self.capture = Some(CaptureTarget::Hotkey); }
                                                });
                                            });
                                        });
                                    });
                                    cols[1].vertical(|ui| {
                                        card_frame(card).show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new("●").color(pink));
                                                ui.label(egui::RichText::new("INPUT SEQUENCE").size(9.0).strong().color(pale));
                                            });
                                            ui.add_space(9.0);
                                            for (label, vk) in [("First key", self.first_vk), ("Second key", self.second_vk)] {
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new(label).size(9.0).color(muted));
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(egui::RichText::new(key_name(vk)).size(13.0).strong().color(pale));
                                                    });
                                                });
                                                ui.add_space(5.0);
                                            }
                                            ui.label(egui::RichText::new("Change keys in the Key binds section.").size(8.0).color(muted));
                                        });
                                        ui.add_space(9.0);
                                        card_frame(card).show(ui, |ui| {
                                            ui.label(egui::RichText::new("PERFORMANCE").size(9.0).strong().color(pink));
                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.vertical(|ui| {
                                                    ui.label(egui::RichText::new(format!("{}", self.cps)).size(21.0).strong().color(pale));
                                                    ui.label(egui::RichText::new("CPS / KEY").size(8.0).color(muted));
                                                });
                                                ui.add_space(18.0);
                                                ui.vertical(|ui| {
                                                    ui.label(egui::RichText::new("300").size(21.0).strong().color(pale));
                                                    ui.label(egui::RichText::new("MAX LIMIT").size(8.0).color(muted));
                                                });
                                            });
                                            ui.add_space(7.0);
                                            ui.label(egui::RichText::new("Timing is controlled by the Rust worker.").size(8.0).color(muted));
                                            ui.add_space(8.0);
                                            ui.checkbox(&mut self.counter_enabled, "Show click counter");
                                            ui.checkbox(&mut self.snow_enabled, "Snowfall effect");
                                        });
                                    });
                                });
                            } else if self.tab == 1 {
                                ui.columns(2, |cols| {
                                    for (index, ui) in cols.iter_mut().enumerate() {
                                        let target = if index == 0 { CaptureTarget::First } else { CaptureTarget::Second };
                                        let vk = if index == 0 { self.first_vk } else { self.second_vk };
                                        card_frame(card).show(ui, |ui| {
                                            ui.label(egui::RichText::new(if index == 0 { "PRIMARY INPUT" } else { "SECONDARY INPUT" }).size(9.0).strong().color(pink));
                                            ui.add_space(9.0);
                                            ui.label(egui::RichText::new(key_name(vk)).size(24.0).strong().color(pale));
                                            ui.add_space(8.0);
                                            if ui.add_sized([ui.available_width(), 30.0], egui::Button::new(if self.capture == Some(target) { "PRESS A KEY..." } else { "REBIND KEY" }).fill(card_alt)).clicked() { self.capture = Some(target); }
                                        });
                                    }
                                });
                                ui.add_space(9.0);
                                card_frame(card).show(ui, |ui| {
                                    ui.label(egui::RichText::new("ACTIVATION").size(9.0).strong().color(pink));
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Toggle macro hotkey").size(10.0).color(pale));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.button(if self.capture == Some(CaptureTarget::Hotkey) { "LISTENING...".to_owned() } else { key_name(self.hotkey_vk) }).clicked() { self.capture = Some(CaptureTarget::Hotkey); }
                                        });
                                    });
                                    if self.capture.is_some() { ui.label(egui::RichText::new("Press a key to bind • ESC to cancel").size(8.0).color(pink)); }
                                });
                            } else {
                                ui.columns(2, |cols| {
                                    for (name, cps, mode) in [("QUIET",10u16,Mode::Toggle),("BALANCED",20,Mode::Toggle),("QUICK",40,Mode::Hold),("FAST",60,Mode::Hold),("MAXIMUM",120,Mode::Hold)] {
                                        let selected = self.cps == cps && self.mode == mode;
                                        card_frame(if selected { egui::Color32::from_rgb(42, 31, 42) } else { card }).show(&mut cols[if cps == 10 || cps == 40 || cps == 120 { 0 } else { 1 }], |ui| {
                                            ui.label(egui::RichText::new(name).size(10.0).strong().color(pale));
                                            ui.label(egui::RichText::new(format!("{} CPS  •  {}", cps, if mode == Mode::Hold { "HOLD" } else { "TOGGLE" })).size(8.0).color(muted));
                                            ui.add_space(5.0);
                                            if ui.add_sized([ui.available_width(), 27.0], egui::Button::new(if selected { "ACTIVE" } else { "APPLY" }).fill(if selected { egui::Color32::from_rgb(91, 57, 78) } else { card_alt })).clicked() { self.cps = cps; self.mode = mode; changed = true; }
                                        });
                                        cols[if cps == 10 || cps == 40 || cps == 120 { 0 } else { 1 }].add_space(8.0);
                                    }
                                });
                            }
                            if toggle_from_ui {
                                let next = !active;
                                self.shared.active.store(next, Ordering::Release);
                                if !next { self.shared.clicks.store(0, Ordering::Release); }
                            }
                            if changed { self.publish(); }
                            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("NOVA MACRO").size(8.0).strong().color(muted));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new("BUILD  /  WINDOWS X64").size(7.5).color(muted));
                                    });
                                });
                            });
                            });
                        });
                    });
                });
            if self.counter_enabled {
                let count = self.shared.clicks.load(Ordering::Acquire);
                egui::Window::new("NOVA  /  CLICK COUNTER")
                    .id(egui::Id::new("nova_click_counter"))
                    .collapsible(false).resizable(false).default_pos(egui::pos2(24.0, 34.0))
                    .show(ctx, |ui| {
                        ui.label(egui::RichText::new(format!("{}", count)).size(28.0).strong().color(PINK));
                        ui.label(egui::RichText::new("GENERATED KEY TAPS").size(8.0).color(MUTED));
                        if ui.button("STOP  •  RESET TO ZERO").clicked() {
                            self.shared.active.store(false, Ordering::Release);
                            self.shared.clicks.store(0, Ordering::Release);
                        }
                    });
            }
            if self.snow_enabled {
                let time = ctx.input(|i| i.time);
                let rect = ctx.input(|i| i.screen_rect());
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("nova_snow")));
                for i in 0..72 {
                    let seed = i as f64;
                    let speed = 18.0 + (seed * 7.13).sin().abs() * 34.0;
                    let x = rect.left() + (((seed * 41.7).sin() * 0.5 + 0.5) as f32) * rect.width()
                        + ((time * 0.7 + seed).sin() as f32) * 9.0;
                    let y = rect.top() + (((time * speed + seed * 31.0) % (rect.height() as f64 + 20.0)) as f32);
                    let radius = 1.0 + ((seed * 2.3).sin().abs() as f32) * 1.5;
                    painter.circle_filled(egui::pos2(x, y), radius, egui::Color32::from_rgba_unmultiplied(255, 245, 252, 190));
                }
            }
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

}

#[cfg(target_os = "windows")]
fn main() -> eframe::Result<()> {
    use app::MacroApp;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([920.0, 620.0])
            .with_min_inner_size([760.0, 520.0])
            .with_resizable(true)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_title("NOVA Macro"),
        ..Default::default()
    };
    eframe::run_native("NOVA Macro", options, Box::new(|_cc| Ok(Box::new(MacroApp::new()))))
}
