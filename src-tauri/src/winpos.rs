use serde::{Deserialize, Serialize};
use tauri::{LogicalSize, PhysicalPosition, Position, Size, Window, WindowEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowLayout {
    pub appearing: AppearingPosition,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearingPosition {
    Left,
    Centered,
    Right,
}

impl Default for AppearingPosition {
    fn default() -> Self {
        Self::Centered
    }
}

impl AppearingPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Centered => "centered",
            Self::Right => "right",
        }
    }
}

pub fn parse_appearing_position(value: &str) -> Option<AppearingPosition> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(AppearingPosition::Left),
        "centered" | "center" => Some(AppearingPosition::Centered),
        "right" => Some(AppearingPosition::Right),
        _ => None,
    }
}

/// Top-left of the window in the same coordinate space as the work area.
pub fn appearing_origin(
    work_x: i32,
    work_y: i32,
    work_w: u32,
    work_h: u32,
    win_w: u32,
    win_h: u32,
    position: AppearingPosition,
) -> (i32, i32) {
    let win_w = win_w.min(work_w);
    let win_h = win_h.min(work_h);
    let y = work_y + ((work_h.saturating_sub(win_h)) / 2) as i32;
    let x = match position {
        AppearingPosition::Left => work_x,
        AppearingPosition::Centered => work_x + ((work_w.saturating_sub(win_w)) / 2) as i32,
        AppearingPosition::Right => work_x + work_w.saturating_sub(win_w) as i32,
    };
    (x, y)
}

pub const MIN_WINDOW_WIDTH: u32 = 400;
pub const MIN_WINDOW_HEIGHT: u32 = 300;

pub fn clamp_saved_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width < MIN_WINDOW_WIDTH || height < MIN_WINDOW_HEIGHT {
        return None;
    }
    Some((width, height))
}

pub fn snapshot_window(window: &Window) -> WindowSnapshot {
    let minimized = window.is_minimized().unwrap_or(false);
    let maximized = window.is_maximized().unwrap_or(false);
    let mut width = None;
    let mut height = None;
    if !minimized && !maximized {
        if let (Ok(inner), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
            let logical = inner.to_logical::<f64>(scale);
            let w = logical.width.round().max(0.0) as u32;
            let h = logical.height.round().max(0.0) as u32;
            if let Some((cw, ch)) = clamp_saved_size(w, h) {
                width = Some(cw);
                height = Some(ch);
            }
        }
    }
    WindowSnapshot {
        width,
        height,
        maximized: maximized && !minimized,
    }
}

pub fn apply_to_window(window: &Window, layout: &WindowLayout) {
    if let (Some(w), Some(h)) = (layout.width, layout.height) {
        let _ = window.set_size(Size::Logical(LogicalSize {
            width: f64::from(w),
            height: f64::from(h),
        }));
    }
    if layout.maximized {
        let _ = window.maximize();
        return;
    }
    let _ = window.unmaximize();
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        let _ = window.center();
        return;
    };
    let work = *monitor.work_area();
    let outer = match window.outer_size() {
        Ok(size) => size,
        Err(_) => return,
    };
    let (x, y) = appearing_origin(
        work.position.x,
        work.position.y,
        work.size.width,
        work.size.height,
        outer.width,
        outer.height,
        layout.appearing,
    );
    let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));
}

pub fn persist_event(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::CloseRequested { .. } | WindowEvent::Resized(_) | WindowEvent::Destroyed
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_left_centered_right() {
        assert_eq!(
            parse_appearing_position("left"),
            Some(AppearingPosition::Left)
        );
        assert_eq!(
            parse_appearing_position("Centered"),
            Some(AppearingPosition::Centered)
        );
        assert_eq!(
            parse_appearing_position("RIGHT"),
            Some(AppearingPosition::Right)
        );
        assert_eq!(parse_appearing_position("nope"), None);
        assert_eq!(
            parse_appearing_position(" center "),
            Some(AppearingPosition::Centered)
        );
    }

    #[test]
    fn left_flush_vertically_centered() {
        assert_eq!(
            appearing_origin(0, 0, 1920, 1080, 800, 600, AppearingPosition::Left),
            (0, 240)
        );
    }

    #[test]
    fn centered_on_work_area() {
        assert_eq!(
            appearing_origin(0, 0, 1920, 1080, 800, 600, AppearingPosition::Centered),
            (560, 240)
        );
    }

    #[test]
    fn right_flush_vertically_centered() {
        assert_eq!(
            appearing_origin(0, 0, 1920, 1080, 800, 600, AppearingPosition::Right),
            (1120, 240)
        );
    }

    #[test]
    fn uses_work_area_offset() {
        assert_eq!(
            appearing_origin(1920, 0, 1920, 1080, 800, 600, AppearingPosition::Left),
            (1920, 240)
        );
        assert_eq!(
            appearing_origin(1920, 0, 1920, 1080, 800, 600, AppearingPosition::Right),
            (3040, 240)
        );
    }

    #[test]
    fn oversized_window_pins_to_work_area_origin() {
        assert_eq!(
            appearing_origin(10, 20, 800, 600, 3000, 2000, AppearingPosition::Left),
            (10, 20)
        );
        assert_eq!(
            appearing_origin(10, 20, 800, 600, 3000, 2000, AppearingPosition::Centered),
            (10, 20)
        );
        assert_eq!(
            appearing_origin(10, 20, 800, 600, 3000, 2000, AppearingPosition::Right),
            (10, 20)
        );
    }

    #[test]
    fn clamp_rejects_tiny_saved_size() {
        assert_eq!(clamp_saved_size(100, 100), None);
        assert_eq!(clamp_saved_size(800, 600), Some((800, 600)));
    }
}
