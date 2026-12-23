#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Starts Vaultiton.

use anyhow::{Context, anyhow};
use eframe::egui;
use std::sync::Arc;
use vault_app::VaultApp;

fn main() {
    if let Err(error) = run() {
        eprintln!("Vaultiton cannot start: {error:#}");
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Vaultiton cannot start")
            .set_description(format!("{error:#}"))
            .show();
    }
}

fn run() -> anyhow::Result<()> {
    let index = directories::ProjectDirs::from("", "", "Vaultiton")
        .context("Your user folder was not found.")?
        .data_dir()
        .join("index.db");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Vaultiton")
            .with_app_id("vaultiton")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))
                    .unwrap_or_default(),
            )
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    let picker = Arc::new(|| {
        rfd::FileDialog::new()
            .set_title("Choose a folder for the archive")
            .pick_folder()
    });
    eframe::run_native(
        "vaultiton",
        options,
        Box::new(move |cc| Ok(Box::new(VaultApp::new(&cc.egui_ctx, index, picker)))),
    )
    .map_err(|error| anyhow!("The window could not be opened: {error}"))
}
