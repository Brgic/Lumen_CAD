//! Lumen CAD: Elektroinstallationspläne und Schemas zeichnen.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod canvas;
mod dialogs;
mod icons;
mod paint;
mod panels;
mod theme;

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use std::sync::Arc;

fn main() -> eframe::Result {
    lumen_arch_gpu::font::install();
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lumen CAD")
        .with_app_id("LumenCAD")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1000.0, 640.0])
        .with_drag_and_drop(true);
    if let Some((width, height, rgba)) = app::logo() {
        viewport = viewport.with_icon(egui::IconData { rgba, width, height });
    }
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    // Unter Windows immer DirectX 12: überall vorhanden, notfalls rechnet Windows selbst
    if cfg!(windows) {
        setup.instance_descriptor.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12);
    }
    setup.power_preference = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance);
    setup.device_descriptor = Arc::new(|a: &wgpu::Adapter| wgpu::DeviceDescriptor {
        label: Some("Lumen CAD"),
        required_features: a.features() & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
        required_limits: a.limits(),
        ..Default::default()
    });
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration { wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup), ..Default::default() },
        ..Default::default()
    };
    eframe::run_native("Lumen CAD", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, files)))))
}
