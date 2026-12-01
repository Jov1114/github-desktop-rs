mod config;
mod git;
mod github;
mod icons;
mod menu;
mod theme;
mod ui;
mod watcher;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use egui::{FontData, FontDefinitions, FontFamily};

fn main() -> eframe::Result<()> {
    ensure_gui_path();
    let cli_repo = std::env::args()
        .nth(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from);
    let cfg = config::AppConfig::load();

    // Use native Metal with low-memory hints and 1-frame latency instead of legacy OpenGL-on-Metal.
    let wgpu_options = WgpuConfiguration {
        desired_maximum_frame_latency: Some(1),
        wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew {
            instance_descriptor: wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                ..Default::default()
            },
            power_preference: wgpu::PowerPreference::LowPower,
            device_descriptor: Arc::new(|_adapter| wgpu::DeviceDescriptor {
                label: Some("github-desktop-rs"),
                required_features: wgpu::Features::default(),
                required_limits: wgpu::Limits {
                    max_texture_dimension_2d: 8192,
                    ..wgpu::Limits::downlevel_defaults()
                },
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            }),
            ..Default::default()
        }),
        ..Default::default()
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GitHub Desktop")
            .with_inner_size([cfg.window_width, cfg.window_height])
            .with_min_inner_size([760.0, 480.0]),
        wgpu_options,
        ..Default::default()
    };

    eframe::run_native(
        "GitHub Desktop",
        options,
        Box::new(move |cc| {
            install_system_fonts(&cc.egui_ctx);
            Ok(Box::new(ui::DesktopApp::new(cc, cli_repo)))
        }),
    )
}

// Load compact macOS system fonts (< 1 MB total) instead of bundling multi-MB fallback fonts.
fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();

    let sans_candidates = [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/System/Library/Fonts/SFNS.ttf",
    ];
    for path in sans_candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("system_sans".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push("system_sans".into());
            break;
        }
    }

    let mono_candidates = [
        "/System/Library/Fonts/SFNSMono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("system_mono".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("system_mono".into());
            break;
        }
    }

    if fonts.font_data.contains_key("system_sans") {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("system_sans".into());
    }
    if fonts.font_data.contains_key("system_mono") {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("system_mono".into());
    }

    ctx.set_fonts(fonts);
}

// macOS Dock/Spotlight launches apps with a minimal PATH; add standard CLI dirs before spawning threads.
fn ensure_gui_path() {
    #[cfg(target_os = "macos")]
    {
        let current = std::env::var("PATH").unwrap_or_default();
        let mut dirs_to_add = vec![
            "/opt/homebrew/bin".to_string(),
            "/opt/homebrew/sbin".to_string(),
            "/usr/local/bin".to_string(),
            "/Applications/Visual Studio Code.app/Contents/Resources/app/bin".to_string(),
        ];
        if let Some(home) = dirs::home_dir() {
            dirs_to_add.push(home.join(".local/bin").display().to_string());
            dirs_to_add.push(home.join(".cargo/bin").display().to_string());
        }
        let existing: Vec<&str> = current.split(':').filter(|s| !s.is_empty()).collect();
        let mut parts: Vec<String> = existing.iter().map(|s| (*s).to_string()).collect();
        for dir in dirs_to_add {
            if !existing.contains(&dir.as_str()) && std::path::Path::new(&dir).is_dir() {
                parts.push(dir);
            }
        }
        // SAFETY: Called on the main thread at startup before spawning any worker threads.
        unsafe {
            std::env::set_var("PATH", parts.join(":"));
        }
    }
}
