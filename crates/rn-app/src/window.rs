//! Choosing a start-up window that fits the screen.

use egui::{Pos2, Vec2, vec2};

/// Client size used when the screen is large enough.
pub const PREFERRED: Vec2 = vec2(1280.0, 760.0);
/// Smallest client size the layout is designed for.
pub const MINIMUM: Vec2 = vec2(960.0, 560.0);
/// What Windows adds around the client area: borders and the title bar.
const FRAME: Vec2 = vec2(16.0, 40.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub size: Vec2,
    pub min_size: Vec2,
    /// Top left corner of the window, frame included.
    pub position: Pos2,
}

/// Centres the window in the work area, shrinking it if it would not fit.
/// All values are logical pixels.
pub fn place(work_origin: Pos2, work_size: Vec2) -> Placement {
    let room = (work_size - FRAME).max(Vec2::ZERO);
    let size = PREFERRED.min(room);
    Placement {
        size,
        min_size: MINIMUM.min(room),
        position: work_origin + (room - size) * 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn fits(width: f32, height: f32, scale: f32) -> Placement {
        // A 48 pixel taskbar at the bottom.
        let work = vec2(width / scale, height / scale - 48.0);
        let placement = place(Pos2::ZERO, work);
        let outer = placement.position + placement.size + FRAME;
        assert!(
            outer.x <= work.x + 0.5 && outer.y <= work.y + 0.5,
            "{placement:?}"
        );
        assert!(placement.position.x >= 0.0 && placement.position.y >= 0.0);
        assert!(placement.min_size.x <= placement.size.x);
        assert!(placement.min_size.y <= placement.size.y);
        placement
    }

    #[test]
    fn fits_common_scaled_screens() {
        // The case found on real hardware: 2560x1600 at 175 %.
        assert_eq!(fits(2560.0, 1600.0, 1.75).size, PREFERRED);
        assert_eq!(fits(1920.0, 1080.0, 1.0).size, PREFERRED);
        fits(1920.0, 1080.0, 1.5);
        fits(1920.0, 1080.0, 1.75);
        fits(1366.0, 768.0, 1.0);
        fits(1280.0, 720.0, 1.0);
    }

    #[test]
    fn follows_a_work_area_that_does_not_start_at_zero() {
        // Taskbar on the left.
        let placement = place(pos2(48.0, 0.0), vec2(1400.0, 900.0));
        assert!(placement.position.x >= 48.0);
    }
}
