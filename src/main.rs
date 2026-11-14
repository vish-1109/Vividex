mod config;
mod mpv;
mod ui;

use std::path::PathBuf;
use ui::VividexApp;

fn main() -> eframe::Result<()> {
    // Enable Mesa OpenGL driver multithreading for maximum throughput
    std::env::set_var("mesa_glthread", "true");

    // Collect command line arguments (e.g. `vividex path/to/movie.mkv` or `vividex https://...`)
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && (args[1] == "-h" || args[1] == "--help") {
        println!("Vividex Media Player v0.1.0");
        println!("Usage: vividex [VIDEO_FILE_OR_URL]");
        return Ok(());
    }

    let initial_target = if args.len() > 1 {
        let arg = &args[1];
        if arg.starts_with("http://")
            || arg.starts_with("https://")
            || arg.starts_with("ytdl://")
            || arg.starts_with("rtmp://")
            || arg.starts_with("rtsp://")
        {
            Some(arg.clone())
        } else {
            let p = PathBuf::from(arg);
            if p.exists() {
                Some(p.to_string_lossy().to_string())
            } else {
                eprintln!("[Vividex] Specified file or URL does not exist: {}", arg);
                None
            }
        }
    } else {
        None
    };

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
        Box::new(move |_cc| {
            let app = match VividexApp::new(initial_target) {
                Ok(app) => app,
                Err(err) => {
                    eprintln!("[Vividex] Failed to initialize playback engine: {}", err);
                    panic!("Initialization error: {}", err);
                }
            };
            Ok(Box::new(app))
        }),
    )
}
