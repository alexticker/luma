use super::{Action, TITLEBAR_H, Tab};
use crate::ui::vsync::{ease_out_fluent, exp_damp_factor, lerp};
use std::collections::HashMap;
use std::time::Instant;

const PAGE_ENTER_SECS: f32 = 0.25;

#[derive(Debug, Clone, Copy)]
pub struct ToggleAnim {
    /// 0.0 = Off, 1.0 = On
    pub pos: f32,
    pub target_pos: f32,
    /// 0.0 = rest, 1.0 = hovered
    pub hover: f32,
    pub target_hover: f32,
    /// 0.0 = released, 1.0 = pressed (horizontal pill stretch)
    pub press: f32,
    pub target_press: f32,
}

impl ToggleAnim {
    fn new(on: bool) -> Self {
        let p = if on { 1.0 } else { 0.0 };
        Self {
            pos: p,
            target_pos: p,
            hover: 0.0,
            target_hover: 0.0,
            press: 0.0,
            target_press: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SegAnim {
    pos: f32,
    target: f32,
}

/// Complete 160Hz WinUI 3 micro-animation state for the Settings window.
/// Automatically reports `is_animating = false` when all values settle so the VSync thread sleeps at 0% CPU.
pub struct SettingsAnim {
    pub last_tick: Instant,
    // Connected Win11 NavigationView vertical indicator pill (leading edge races ahead, trailing catches up!)
    pub nav_pill_top: f32,
    pub nav_pill_bottom: f32,
    pub nav_target_top: f32,
    pub nav_target_bottom: f32,
    // Page entrance slide-up + fade-in
    pub page_enter_started: Instant,
    pub page_entering: bool,
    // Smooth inertial scrolling
    pub scroll_target: f32,
    // Animated toggles keyed by stable string ID
    toggles: HashMap<String, ToggleAnim>,
    // Animated segmented-control sliding pills keyed by group ID
    segments: HashMap<&'static str, SegAnim>,
    // Smooth hover fade for interactive elements
    hovers: HashMap<String, (f32, f32)>,
}

impl SettingsAnim {
    pub fn new(initial_tab: Tab) -> Self {
        let (top, bot) = tab_pill_bounds(initial_tab);
        Self {
            last_tick: Instant::now(),
            nav_pill_top: top,
            nav_pill_bottom: bot,
            nav_target_top: top,
            nav_target_bottom: bot,
            page_enter_started: Instant::now(),
            page_entering: false,
            scroll_target: 0.0,
            toggles: HashMap::new(),
            segments: HashMap::new(),
            hovers: HashMap::new(),
        }
    }

    pub fn on_tab_changed(&mut self, next: Tab) {
        let (top, bot) = tab_pill_bounds(next);
        self.nav_target_top = top;
        self.nav_target_bottom = bot;
        self.page_enter_started = Instant::now();
        self.page_entering = true;
        self.scroll_target = 0.0;
        self.last_tick = Instant::now();
    }

    /// Returns `(slide_offset_dip, opacity_0_to_1)` for WinUI 3 `EntranceNavigationTransitionInfo`.
    pub fn page_entrance(&self) -> (f32, f32) {
        if !self.page_entering {
            return (0.0, 1.0);
        }
        let t = (self.page_enter_started.elapsed().as_secs_f32() / PAGE_ENTER_SECS).clamp(0.0, 1.0);
        let ease = ease_out_fluent(t);
        let slide = 24.0 * (1.0 - ease);
        let opacity = (t / 0.58).clamp(0.0, 1.0);
        (slide, opacity)
    }

    /// Registers/updates a toggle target and returns its current interpolated animation state.
    pub fn toggle_state(&mut self, id: &str, on: bool, hovered: bool, pressed: bool) -> (ToggleAnim, bool) {
        let entry = self
            .toggles
            .entry(id.to_string())
            .or_insert_with(|| ToggleAnim::new(on));
        let tp = if on { 1.0 } else { 0.0 };
        let th = if hovered { 1.0 } else { 0.0 };
        let tpr = if pressed { 1.0 } else { 0.0 };
        let changed = (entry.target_pos - tp).abs() > 1e-4
            || (entry.target_hover - th).abs() > 1e-4
            || (entry.target_press - tpr).abs() > 1e-4;
        entry.target_pos = tp;
        entry.target_hover = th;
        entry.target_press = tpr;
        let still_moving = (entry.pos - tp).abs() > 0.002
            || (entry.hover - th).abs() > 0.005
            || (entry.press - tpr).abs() > 0.005;
        (*entry, changed || still_moving)
    }

    /// Registers/updates a segmented control target index and returns the current sliding pill index.
    pub fn segment_pos(&mut self, id: &'static str, active_idx: usize) -> (f32, bool) {
        let target = active_idx as f32;
        let entry = self
            .segments
            .entry(id)
            .or_insert(SegAnim { pos: target, target });
        let changed = (entry.target - target).abs() > 1e-4;
        entry.target = target;
        let moving = (entry.pos - target).abs() > 0.002;
        (entry.pos, changed || moving)
    }

    /// Smooth hover fade `0.0..=1.0` for any keyed control.
    pub fn hover_alpha(&mut self, id: &str, hovered: bool) -> (f32, bool) {
        let target = if hovered { 1.0 } else { 0.0 };
        let entry = self.hovers.entry(id.to_string()).or_insert((0.0, target));
        let changed = (entry.1 - target).abs() > 1e-4;
        entry.1 = target;
        let moving = (entry.0 - target).abs() > 0.005;
        (entry.0, changed || moving)
    }

    /// Advances all active animations by one VSync frame. Returns `true` if another frame is needed.
    pub fn tick(&mut self, scroll_y: &mut f32, max_scroll: f32) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.04);
        self.last_tick = now;

        let mut active = false;

        // 1. Connected Win11 NavigationView pill (leading edge sprints, trailing edge stretches behind!)
        let going_down = self.nav_target_top > self.nav_pill_top;
        let k_fast = exp_damp_factor(24.0, dt);
        let k_slow = exp_damp_factor(11.5, dt);
        let (k_top, k_bot) = if going_down {
            (k_slow, k_fast)
        } else {
            (k_fast, k_slow)
        };
        if (self.nav_pill_top - self.nav_target_top).abs() > 0.15 {
            self.nav_pill_top = lerp(self.nav_pill_top, self.nav_target_top, k_top);
            active = true;
        } else {
            self.nav_pill_top = self.nav_target_top;
        }
        if (self.nav_pill_bottom - self.nav_target_bottom).abs() > 0.15 {
            self.nav_pill_bottom = lerp(self.nav_pill_bottom, self.nav_target_bottom, k_bot);
            active = true;
        } else {
            self.nav_pill_bottom = self.nav_target_bottom;
        }

        // 2. Page entrance transition
        if self.page_entering {
            if self.page_enter_started.elapsed().as_secs_f32() >= PAGE_ENTER_SECS {
                self.page_entering = false;
            } else {
                active = true;
            }
        }

        // 3. Inertial smooth scroll
        self.scroll_target = self.scroll_target.clamp(0.0, max_scroll);
        if (*scroll_y - self.scroll_target).abs() > 0.25 {
            *scroll_y = lerp(*scroll_y, self.scroll_target, exp_damp_factor(19.0, dt));
            active = true;
        } else {
            *scroll_y = self.scroll_target;
        }

        // 4. ToggleSwitch springs
        let k_pos = exp_damp_factor(18.0, dt);
        let k_micro = exp_damp_factor(22.0, dt);
        for t in self.toggles.values_mut() {
            if (t.pos - t.target_pos).abs() > 0.002 {
                t.pos = lerp(t.pos, t.target_pos, k_pos);
                active = true;
            } else {
                t.pos = t.target_pos;
            }
            if (t.hover - t.target_hover).abs() > 0.005 {
                t.hover = lerp(t.hover, t.target_hover, k_micro);
                active = true;
            } else {
                t.hover = t.target_hover;
            }
            if (t.press - t.target_press).abs() > 0.005 {
                t.press = lerp(t.press, t.target_press, k_micro);
                active = true;
            } else {
                t.press = t.target_press;
            }
        }

        // 5. Segmented control sliding pills
        let k_seg = exp_damp_factor(18.5, dt);
        for s in self.segments.values_mut() {
            if (s.pos - s.target).abs() > 0.002 {
                s.pos = lerp(s.pos, s.target, k_seg);
                active = true;
            } else {
                s.pos = s.target;
            }
        }

        // 6. Subtle hover alphas
        let k_hov = exp_damp_factor(20.0, dt);
        for (val, target) in self.hovers.values_mut() {
            if (*val - *target).abs() > 0.005 {
                *val = lerp(*val, *target, k_hov);
                active = true;
            } else {
                *val = *target;
            }
        }

        active
    }
}

pub fn tab_pill_bounds(tab: Tab) -> (f32, f32) {
    let idx = match tab {
        Tab::General => 0,
        Tab::Monitors => 1,
        Tab::Schedule => 2,
        Tab::Hotkeys => 3,
    };
    let ny = TITLEBAR_H + 18.0 + idx as f32 * 40.0;
    (ny + 10.0, ny + 26.0)
}

/// Stable string key for an Action so hover/press/toggle animations persist across frames.
pub fn action_key(act: &Action) -> String {
    format!("{act:?}")
}
