#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod demo;
mod icon;
mod log;
mod mousemap;
mod picture;
mod raster;
mod soft;
mod store;
mod sys;
mod theme;
mod ui;
mod worker;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    log::line(format!("start t50-control {}", env!("CARGO_PKG_VERSION")));
    // One window at a time: two copies talking to the mouse would interleave commands.
    let demo = args.iter().any(|a| a == "--demo");
    if !demo && !sys::claim_instance("Local\\T50ControlUi") {
        log::line("already running");
        return Ok(());
    }
    const SIZE: [f32; 2] = [1040.0, 720.0];
    const MIN_SIZE: [f32; 2] = [860.0, 560.0];
    let software = if args.iter().any(|a| a == "--gpu") {
        false
    } else {
        args.iter().any(|a| a == "--software") || store::Store::load().renderer == store::Renderer::Software
    };
    if software {
        let opts = soft::Options { title: sys::UI_TITLE, size: SIZE, min_size: MIN_SIZE, icon: icon::rgba(64).map(|rgba| (rgba, 64, 64)) };
        match soft::run(opts) {
            Ok(()) => return Ok(()),
            // winit allows one event loop per process: restart with the GPU renderer.
            Err(e) => {
                log::line(format!("software renderer unavailable ({e}); restarting with GPU renderer"));
                if sys::spawn_self(&["--gpu"]).is_ok() {
                    return Ok(());
                }
            }
        }
    }
    let mut viewport = eframe::egui::ViewportBuilder::default().with_title(sys::UI_TITLE).with_inner_size(SIZE).with_min_inner_size(MIN_SIZE);
    if let Some(rgba) = icon::rgba(64) {
        viewport = viewport.with_icon(std::sync::Arc::new(eframe::egui::IconData { rgba, width: 64, height: 64 }));
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    log::line("renderer: GPU (OpenGL)");
    eframe::run_native(sys::UI_TITLE, options, Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx)))))
}
