#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod history;
mod items;
mod settings;
mod tasks;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([800.0, 500.0])
            .with_drag_and_drop(true)
            .with_title("veilmask"),
        ..Default::default()
    };
    eframe::run_native(
        "veilmask",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
