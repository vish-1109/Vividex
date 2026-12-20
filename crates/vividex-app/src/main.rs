mod ui;

use std::path::PathBuf;
use ui::VividexApp;
use vividex_core::cli;
use vividex_core::updater::{self, UpdateCheck, CURRENT_VERSION};
use vividex_core::{ipc, is_network_stream};

fn main() -> eframe::Result<()> {
    // Enable Mesa OpenGL driver multithreading on Linux
    #[cfg(target_os = "linux")]
    std::env::set_var("mesa_glthread", "true");

    let cli_opts = match cli::parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("[Vividex] {}", err);
            std::process::exit(1);
        }
    };

    if cli_opts.help {
        print!("{}", cli::help_text(CURRENT_VERSION));
        return Ok(());
    }
    if cli_opts.version {
        println!("Vividex Media Player v{}", CURRENT_VERSION);
        return Ok(());
    }
    if cli_opts.check_update {
        match updater::check_for_updates() {
            UpdateCheck::UpToDate { current } => {
                println!("Vividex is up to date (v{}).", current);
            }
            UpdateCheck::NoReleases { current } => {
                println!("No releases published yet (current: v{}).", current);
            }
            UpdateCheck::Available(info) => {
                println!("Update available: {} (current: v{})", info.tag, CURRENT_VERSION);
                println!("Release page: {}", info.html_url);
            }
            UpdateCheck::Error(err) => {
                eprintln!("[Vividex] Update check failed: {}", err);
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    let initial_target = cli_opts.target.as_ref().and_then(|arg| {
        if is_network_stream(arg) {
            Some(arg.clone())
        } else {
            let clean_arg = arg.strip_prefix("file://").unwrap_or(arg);
            let p = PathBuf::from(clean_arg);
            if p.exists() {
                let abs_p = std::fs::canonicalize(&p).unwrap_or(p);
                Some(abs_p.to_string_lossy().to_string())
            } else {
                eprintln!("[Vividex] Specified file or URL does not exist: {}", arg);
                None
            }
        }
    });

    // Single-instance check: forward target to existing window when no custom CLI overrides are set
    if !cli_opts.has_playback_overrides()
        && ipc::forward_to_running_instance(initial_target.as_deref())
    {
        return Ok(());
    }

    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Vividex")
        .with_app_id("vividex")
        .with_inner_size([1280.0, 720.0])
        .with_min_inner_size([480.0, 320.0])
        .with_decorations(false)
        .with_resizable(true);

    let native_options = eframe::NativeOptions {
        // Enforce the Glow OpenGL renderer (wgpu is disabled)
        renderer: eframe::Renderer::Glow,
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Vividex",
        native_options,
        Box::new(move |cc| {
            let app = VividexApp::new(initial_target, cli_opts, cc.egui_ctx.clone())?;
            Ok(Box::new(app))
        }),
    )
}
