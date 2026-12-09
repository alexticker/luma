use crate::config::{AppConfig, ScheduleRule};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Default)]
pub struct BrightnessScheduler {
    last_applied_key: Option<(u16, u16, u16, u32)>, // (year, month, day, rule_id)
    transition: Option<ActiveTransition>,
}

#[derive(Debug, Clone)]
struct ActiveTransition {
    start_brightness: f32,
    target_brightness: f32,
    step: u32,
    total_steps: u32,
}

impl BrightnessScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_local_hm() -> (u16, u16, u16, u8, u8) {
        let st = unsafe { GetLocalTime() };
        (st.wYear, st.wMonth, st.wDay, st.wHour as u8, st.wMinute as u8)
    }

    /// Evaluates active schedule rules. Returns `Some(target_brightness)` if a rule should fire now.
    /// If `is_startup` is true, finds the latest enabled rule whose time <= now.
    pub fn check_schedule(
        &mut self,
        cfg: &AppConfig,
        current_brightness: u32,
        is_startup: bool,
    ) -> Option<u32> {
        let enabled: Vec<&ScheduleRule> = cfg.schedules.iter().filter(|r| r.enabled).collect();
        if enabled.is_empty() {
            return None;
        }

        let (y, m, d, hh, mm) = Self::current_local_hm();
        let now_mins = (hh as u32) * 60 + (mm as u32);

        let matched = if is_startup {
            // Find the most recent scheduled rule earlier than or equal to now (or latest yesterday)
            let mut sorted = enabled.clone();
            sorted.sort_by_key(|r| (r.hour as u32) * 60 + (r.minute as u32));
            sorted
                .iter()
                .rev()
                .find(|r| (r.hour as u32) * 60 + (r.minute as u32) <= now_mins)
                .or_else(|| sorted.last())
                .copied()
        } else {
            enabled
                .into_iter()
                .find(|r| r.hour == hh && r.minute == mm)
        };

        let rule = matched?;
        let key = (y, m, d, rule.id);
        if self.last_applied_key == Some(key) {
            return None;
        }
        self.last_applied_key = Some(key);

        let target = rule.brightness.min(100);
        if rule.smooth_transition && !is_startup && target != current_brightness {
            self.transition = Some(ActiveTransition {
                start_brightness: current_brightness as f32,
                target_brightness: target as f32,
                step: 0,
                total_steps: 24, // ~24 ticks @ 150ms = ~3.6s gentle fade
            });
            self.tick_transition()
        } else {
            self.transition = None;
            Some(target)
        }
    }

    pub fn has_active_transition(&self) -> bool {
        self.transition.is_some()
    }

    /// Advances an ongoing smooth brightness fade by one step.
    pub fn tick_transition(&mut self) -> Option<u32> {
        let tr = self.transition.as_mut()?;
        tr.step += 1;
        let t = (tr.step as f32 / tr.total_steps as f32).clamp(0.0, 1.0);
        // Smooth ease-in-out cubic curve
        let eased = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        };
        let val = (tr.start_brightness + (tr.target_brightness - tr.start_brightness) * eased)
            .round() as u32;
        if tr.step >= tr.total_steps {
            let final_v = tr.target_brightness.round() as u32;
            self.transition = None;
            return Some(final_v.min(100));
        }
        Some(val.min(100))
    }

    pub fn cancel_transition(&mut self) {
        self.transition = None;
    }
}
