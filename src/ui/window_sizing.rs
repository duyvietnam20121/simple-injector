//! Window size helpers (pure, so they can be unit-tested).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Shrinks a preferred window size so it fits the screen's available area, leaving a margin: at
/// most `fraction` of each dimension. Never enlarges beyond the preferred size. Used for both
/// the initial and the minimum size so the window cannot overflow small or highly scaled screens.
pub fn fit_to_screen(preferred: Size, available: Size, fraction: f32) -> Size {
    Size {
        width: preferred.width.min((available.width * fraction).floor().max(1.0)),
        height: preferred.height.min((available.height * fraction).floor().max(1.0)),
    }
}

/// Top-left corner that centers `size` in the middle of `available`.
pub fn centered_in(size: Size, available: Area) -> (f32, f32) {
    (
        available.x + ((available.width - size.width) / 2.0).floor(),
        available.y + ((available.height - size.height) / 2.0).floor(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFERRED: Size = Size { width: 620.0, height: 720.0 };

    #[test]
    fn keeps_the_preferred_size_on_big_screens() {
        let screen = Size { width: 1920.0, height: 1080.0 };
        assert_eq!(fit_to_screen(PREFERRED, screen, 0.9), PREFERRED);
    }

    #[test]
    fn shrinks_on_small_screens() {
        let screen = Size { width: 800.0, height: 600.0 };
        assert_eq!(fit_to_screen(PREFERRED, screen, 0.9), Size { width: 620.0, height: 540.0 });
        let tiny = Size { width: 400.0, height: 300.0 };
        assert_eq!(fit_to_screen(PREFERRED, tiny, 0.9), Size { width: 360.0, height: 270.0 });
    }

    #[test]
    fn never_collapses_to_zero() {
        let screen = Size { width: 0.0, height: 0.0 };
        assert_eq!(fit_to_screen(PREFERRED, screen, 0.9), Size { width: 1.0, height: 1.0 });
    }

    #[test]
    fn centers_in_the_available_area() {
        let area = Area { x: 100.0, y: 50.0, width: 1000.0, height: 800.0 };
        assert_eq!(centered_in(Size { width: 600.0, height: 400.0 }, area), (300.0, 250.0));
    }
}
