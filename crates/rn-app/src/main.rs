// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// A plain generated icon: an arrow on a blue square.
fn icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let shaft = (14..=38).contains(&x) && (28..=36).contains(&y);
            let head = (36..=52).contains(&x) && (y - 32).abs() <= 52 - x;
            let pixel: [u8; 4] = if shaft || head {
                [255, 255, 255, 255]
            } else {
                [37, 99, 190, 255]
            };
            rgba.extend(pixel);
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn main() -> eframe::Result {
    // Without this the window can open partly off screen on a scaled display,
    // hiding the status bar and its Rename button.
    let placement = rn_fs::primary_work_area().map(|area| {
        rn_app::window::place(
            egui::pos2(area.x, area.y),
            egui::vec2(area.width, area.height),
        )
    });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(concat!("Renamer Next ", env!("CARGO_PKG_VERSION")))
        .with_inner_size(rn_app::window::PREFERRED)
        .with_min_inner_size(rn_app::window::MINIMUM)
        .with_icon(std::sync::Arc::new(icon()))
        .with_drag_and_drop(true);
    if let Some(placement) = placement {
        viewport = viewport
            .with_inner_size(placement.size)
            .with_min_inner_size(placement.min_size)
            .with_position(placement.position);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Renamer Next",
        options,
        Box::new(|cc| Ok(Box::new(rn_app::App::new(cc, rn_config::data_dir())))),
    )
}
