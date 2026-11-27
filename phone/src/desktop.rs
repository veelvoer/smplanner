//! The same app in a desktop window, for development and screenshots.
use eframe::egui;

struct Root(smplanner_phone::app::App);

impl eframe::App for Root {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.frame(ui);
    }
}

fn main() -> eframe::Result {
    let dir = std::env::var_os("SMPLANNER_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share/smplanner-desktop")
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([412.0, 900.0]).with_app_id("smplanner"),
        ..Default::default()
    };
    eframe::run_native("Smart Planner", options, Box::new(move |cc| Ok(Box::new(Root(smplanner_phone::app::App::new(&cc.egui_ctx, dir))))))
}
