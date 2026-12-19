//! Point d'entrée du prototype Z-G OS UI.

use eframe::{egui, HardwareAcceleration, NativeOptions, Renderer};

fn main() -> eframe::Result<()> {
    if let Err(error) = zos_ui::ensure_wayland() {
        eprintln!("Z-G OS UI : {error}");
        std::process::exit(2);
    }

    let input_rx = zos_ui::spawn_gamepad();

    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Z-G OS")
            .with_inner_size(egui::vec2(1280.0, 720.0))
            .with_fullscreen(true)
            .with_decorations(false)
            .with_resizable(false),
        renderer: Renderer::Glow,
        vsync: true,
        hardware_acceleration: HardwareAcceleration::Required,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        run_and_return: false,
        ..Default::default()
    };

    eframe::run_native(
        "Z-G OS",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            zos_ui::fonts::install(&cc.egui_ctx);
            Ok(Box::new(zos_ui::ZosApp::new(input_rx)) as Box<dyn eframe::App>)
        }),
    )
}
