pub use crate::ui::vsync::{VsyncDriver, ease_out_flyout as cubic_bezier_ease_out};

pub const WM_FLYOUT_VSYNC: u32 = 0x8000 + 29;
pub const OPEN_DURATION_SECS: f32 = 0.29;
pub const OPEN_FADE_SECS: f32 = 0.11;
pub const CLOSE_DURATION_SECS: f32 = 0.135;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimMode {
    Idle,
    Opening,
    Closing,
}
