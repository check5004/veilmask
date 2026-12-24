#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gpu;
mod hints;
mod history;
mod items;
mod live;
mod settings;
mod tasks;

/// Window / taskbar icon. Built by `assets/tools/build_icons.py`.
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/png/veilmask-256.png");

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([800.0, 500.0])
            .with_drag_and_drop(true)
            .with_title("veilmask")
            // Matches the Linux .desktop file so Wayland/X11 shells pick up the icon.
            .with_app_id("veilmask")
            .with_icon(
                eframe::icon_data::from_png_bytes(ICON_PNG).expect("bundled icon is a valid PNG"),
            ),
        wgpu_options: gpu::options(),
        ..Default::default()
    };
    eframe::run_native(
        "veilmask",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
