use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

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

/// Solves Twinkle Tray's signature easing curve: `cubic-bezier(0.075, 0.82, 0.165, 1.0)`.
pub fn cubic_bezier_ease_out(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    const X1: f32 = 0.075;
    const Y1: f32 = 0.82;
    const X2: f32 = 0.165;
    const Y2: f32 = 1.0;

    let sample_x = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * X1 + 3.0 * inv * u * u * X2 + u * u * u
    };
    let sample_dx = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * X1 + 6.0 * inv * u * (X2 - X1) + 3.0 * u * u * (1.0 - X2)
    };
    let sample_y = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * Y1 + 3.0 * inv * u * u * Y2 + u * u * u
    };

    let mut u = x;
    for _ in 0..6 {
        let err = sample_x(u) - x;
        let dx = sample_dx(u);
        if dx.abs() < 1e-5 {
            break;
        }
        u = (u - err / dx).clamp(0.0, 1.0);
    }
    sample_y(u).clamp(0.0, 1.0)
}

/// Dedicated DWM VSync frame pacer locked 1:1 to the monitor's native refresh rate (e.g. 160 Hz).
/// Parks completely idle on a channel when no animation is active (0.00% idle CPU).
pub struct VsyncDriver {
    active: Arc<AtomicBool>,
    tx: mpsc::Sender<bool>,
}

impl VsyncDriver {
    pub fn spawn(hwnd: HWND) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let active_bg = Arc::clone(&active);
        let (tx, rx) = mpsc::channel::<bool>();
        let hwnd_raw = hwnd.0 as isize;

        let _ = thread::Builder::new()
            .name("luma-flyout-vsync".to_string())
            .spawn(move || {
                while let Ok(run) = rx.recv() {
                    if !run {
                        continue;
                    }
                    while active_bg.load(Ordering::Acquire) {
                        unsafe {
                            if DwmFlush().is_err() {
                                thread::sleep(Duration::from_millis(6));
                            }
                        }
                        if !active_bg.load(Ordering::Acquire) {
                            break;
                        }
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as *mut _)),
                                WM_FLYOUT_VSYNC,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            });

        Self { active, tx }
    }

    pub fn start(&self) {
        if !self.active.swap(true, Ordering::AcqRel) {
            let _ = self.tx.send(true);
        }
    }

    pub fn stop(&self) {
        self.active.store(false, Ordering::Release);
    }
}

impl Drop for VsyncDriver {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}
