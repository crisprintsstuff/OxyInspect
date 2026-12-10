//! Native OxyInspect entry point.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if paths.len() == 1 && paths[0].as_os_str() == "--version" {
        println!("OxyInspect {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([780.0, 560.0])
            .with_title("OxyInspect"),
        ..Default::default()
    };
    eframe::run_native(
        "OxyInspect",
        options,
        Box::new(move |cc| Ok(Box::new(desktop::Inspector::new(&cc.egui_ctx, paths)))),
    )
}
