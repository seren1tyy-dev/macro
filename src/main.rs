#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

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

    const PINK: egui::Color32 = egui::Color32::from_rgb(255, 20, 147);
    const PALE_PINK: egui::Color32 = egui::Color32::from_rgb(255, 225, 245);
    fn bg() -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(22, 8, 24, 190) }
    fn panel() -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(55, 17, 53, 185) }
    const MUTED: egui::Color32 = egui::Color32::from_rgb(177, 160, 181);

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
            hybrid_wait(Duration::from_secs_f64(1.0 / f64::from(cfg.cps.clamp(1, 300))));
        }
    }

    const KEYS: &[(u32, &str)] = &[
        (VK_A, "A"), (VK_S, "S"), (VK_D, "D"), (VK_W, "W"),
        (VK_E, "E"), (VK_Q, "Q"), (VK_R, "R"), (VK_X, "X"),
        (VK_C, "C"), (VK_SPACE, "Espace"), (VK_ENTER, "Entrée"),
        (VK_SHIFT, "Maj"), (VK_CTRL, "Ctrl"), (VK_ALT, "Alt"),
        (VK_F6, "F6"), (VK_F7, "F7"), (VK_F8, "F8"), (VK_F9, "F9"),
    ];

    fn key_name(vk: u32) -> &'static str {
        KEYS.iter().find(|(code, _)| *code == vk).map(|(_, name)| *name).unwrap_or("Inconnue")
    }

    pub struct MacroApp {
        shared: Shared,
        first_vk: u32,
        second_vk: u32,
        hotkey_vk: u32,
        mode: Mode,
        cps: u16,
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
            Self { shared, first_vk: VK_A, second_vk: VK_S, hotkey_vk: VK_F6, mode: Mode::Toggle, cps: 20 }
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

    impl eframe::App for MacroApp {
        fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            if ctx.input(|i| i.viewport().close_requested()) {
                self.shared.running.store(false, Ordering::Release);
                self.shared.active.store(false, Ordering::Release);
            }
            let visible = self.shared.visible.load(Ordering::Acquire);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(visible));

            let mut style = (*ctx.style()).clone();
            style.visuals.dark_mode = true;
            style.visuals.panel_fill = bg();
            style.visuals.window_fill = bg();
            style.visuals.extreme_bg_color = panel();
            style.visuals.widgets.noninteractive.bg_fill = panel();
            style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgba_unmultiplied(91, 28, 83, 190);
            style.visuals.widgets.inactive.fg_stroke.color = PALE_PINK;
            style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgba_unmultiplied(190, 35, 130, 220);
            style.visuals.widgets.active.bg_fill = PINK;
            style.visuals.selection.bg_fill = PINK;
            style.visuals.selection.stroke.color = egui::Color32::WHITE;
            style.spacing.item_spacing = egui::vec2(10.0, 10.0);
            style.visuals.widgets.noninteractive.bg_stroke.color = egui::Color32::from_rgba_unmultiplied(255, 45, 170, 90);
            style.visuals.window_stroke.color = egui::Color32::from_rgba_unmultiplied(255, 45, 170, 170);
            ctx.set_style(style);

            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("✿").size(27.0).color(PINK).strong());
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("PINK MACRO").size(23.0).color(PALE_PINK).strong());
                        ui.label(egui::RichText::new("KEYBOARD • RAPID TAP").size(10.0).color(MUTED));
                    });
                });
                ui.add_space(8.0);

                let active = self.shared.active.load(Ordering::Acquire);
                egui::Frame::none().fill(panel()).rounding(egui::Rounding::same(12.0)).inner_margin(12.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(if active { "● RUNNING" } else { "● READY" }).color(if active { PINK } else { MUTED }).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{} CPS", self.cps)).size(18.0).color(PALE_PINK).strong());
                        });
                    });
                });

                ui.add_space(10.0);
                ui.label(egui::RichText::new("TOUCHES").color(PINK).strong());
                let mut changed = false;
                egui::Frame::none().fill(panel()).rounding(egui::Rounding::same(12.0)).inner_margin(12.0).show(ui, |ui| {
                    egui::Grid::new("keys").num_columns(2).spacing([12.0, 12.0]).show(ui, |ui| {
                        ui.label("Touche 1");
                        egui::ComboBox::from_id_salt("key1").selected_text(key_name(self.first_vk)).show_ui(ui, |ui| {
                            for &(vk, name) in KEYS { changed |= ui.selectable_value(&mut self.first_vk, vk, name).changed(); }
                        });
                        ui.end_row();
                        ui.label("Touche 2");
                        egui::ComboBox::from_id_salt("key2").selected_text(key_name(self.second_vk)).show_ui(ui, |ui| {
                            for &(vk, name) in KEYS { changed |= ui.selectable_value(&mut self.second_vk, vk, name).changed(); }
                        });
                        ui.end_row();
                        ui.label("Raccourci");
                        egui::ComboBox::from_id_salt("hotkey").selected_text(key_name(self.hotkey_vk)).show_ui(ui, |ui| {
                            for &(vk, name) in KEYS { changed |= ui.selectable_value(&mut self.hotkey_vk, vk, name).changed(); }
                        });
                        ui.end_row();
                        ui.label("Mode");
                        egui::ComboBox::from_id_salt("mode").selected_text(if self.mode == Mode::Hold { "Maintenir" } else { "Basculer" }).show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut self.mode, Mode::Hold, "Maintenir").changed();
                            changed |= ui.selectable_value(&mut self.mode, Mode::Toggle, "Basculer").changed();
                        });
                        ui.end_row();
                    });
                });

                ui.add_space(10.0);
                ui.label(egui::RichText::new("VITESSE").color(PINK).strong());
                egui::Frame::none().fill(panel()).rounding(egui::Rounding::same(12.0)).inner_margin(12.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Pressions par seconde");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{} / 300", self.cps)).color(PALE_PINK).strong());
                        });
                    });
                    changed |= ui.add(egui::Slider::new(&mut self.cps, 1..=300).suffix(" CPS").show_value(false)).changed();
                    ui.horizontal(|ui| {
                        for value in [10, 30, 60, 120, 300] {
                            if ui.small_button(format!("{}", value)).clicked() {
                                self.cps = value;
                                changed = true;
                            }
                        }
                    });
                    ui.label(egui::RichText::new("Jusqu’à 300 pressions/s par touche configurée.").size(10.0).color(MUTED));
                });

                if changed { self.publish(); }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("F6").color(PALE_PINK).strong());
                    ui.label(egui::RichText::new("Activer / désactiver").color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new("INSERT : masquer").size(10.0).color(MUTED));
                    });
                });
            });
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }
}

#[cfg(target_os = "windows")]
fn main() -> eframe::Result<()> {
    use app::MacroApp;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([410.0, 550.0])
            .with_min_inner_size([380.0, 510.0])
            .with_always_on_top()
            .with_transparent(true)
            .with_title("Pink Macro"),
        ..Default::default()
    };
    eframe::run_native("Pink Macro", options, Box::new(|_cc| Ok(Box::new(MacroApp::new()))))
}
