use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Solves a standard CSS `cubic-bezier(x1, y1, x2, y2)` curve via Newton-Raphson.
pub fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    let sample_x = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u
    };
    let sample_dx = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    let sample_y = |u: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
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

/// Twinkle Tray / Win11 flyout lift-off curve: `cubic-bezier(0.075, 0.82, 0.165, 1.0)`.
#[inline]
pub fn ease_out_flyout(t: f32) -> f32 {
    cubic_bezier(t, 0.075, 0.82, 0.165, 1.0)
}

/// WinUI 3 Fast-Out-Slow-In control animation curve: `cubic-bezier(0.1, 0.9, 0.2, 1.0)`.
#[inline]
pub fn ease_out_fluent(t: f32) -> f32 {
    cubic_bezier(t, 0.1, 0.9, 0.2, 1.0)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let f = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * f,
        g: a.g + (b.g - a.g) * f,
        b: a.b + (b.b - a.b) * f,
        a: a.a + (b.a - a.a) * f,
    }
}

/// Frame-rate-independent exponential smoothing factor (`1 - e^(-speed * dt)`).
#[inline]
pub fn exp_damp_factor(speed: f32, dt_secs: f32) -> f32 {
    1.0 - (-speed * dt_secs.clamp(0.0, 0.05)).exp()
}

/// Dedicated DWM VSync frame pacer locked 1:1 to the monitor's native refresh rate (e.g. 160 Hz).
/// Parks completely idle on an mpsc channel when inactive (0.00% idle CPU).
pub struct VsyncDriver {
    active: Arc<AtomicBool>,
    tx: mpsc::Sender<bool>,
}

impl VsyncDriver {
    pub fn spawn(hwnd: HWND, vsync_msg: u32, thread_name: &str) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let active_bg = Arc::clone(&active);
        let (tx, rx) = mpsc::channel::<bool>();
        let hwnd_raw = hwnd.0 as isize;

        let _ = thread::Builder::new()
            .name(thread_name.to_string())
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
                                vsync_msg,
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
