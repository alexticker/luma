//! Official Microsoft WinUI 3 & Fluent 2 Motion durations, cubic-bezier curves, springs,
//! and transition presets.
//!
//! Reference values from WinUI 3 (`Common_themeresources_any.xaml`, `Expander.xaml`,
//! `ContentDialog_themeresources.xaml`) & Fluent 2 (`@fluentui/tokens` `durations.ts` + `curves.ts`):
//! - WinUI 3 desktop 60Hz frame-aligned durations (`83ms` / `167ms` / `250ms` / `333ms`) take
//!   precedence for interactive controls; Fluent 2 extended tiers (`50ms`, `300ms`, `400ms`,
//!   `500ms`) complete the ladder.
//! - `ControlFastOutSlowInKeySpline` `(0.0, 0.0, 0.0, 1.0)` matches Fluent 2 `curveDecelerateMid`.
//! - Fluent 2 accelerate, decelerate, easy-ease, and linear curves cover exits and in-place moves.

use nsh_core::{
    animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec},
    element::Spring,
};

// ── Durations (WinUI 3 60Hz core + Fluent 2 extended ladder) ─────────────────
/// Fluent 2 `durationUltraFast` (`50ms` — immediate subtle color/hover feedback).
pub const DURATION_ULTRA_FAST_MS: f32 = 50.0;
/// WinUI 3 `ControlFasterAnimationDuration` (`83ms` — micro pointer feedback, scrim fade).
pub const DURATION_FASTER_MS: f32 = 83.0;
/// WinUI 3 `ControlFastAnimationDuration` (`167ms` — toggle, button, collapse, leading nav edge).
pub const DURATION_FAST_MS: f32 = 167.0;
/// WinUI 3 `ControlNormalAnimationDuration` / Fluent 2 `durationGentle` (`250ms` — page & dialog reveal).
pub const DURATION_NORMAL_MS: f32 = 250.0;
/// Fluent 2 `durationSlow` (`300ms` — larger container expansions).
pub const DURATION_SLOW_MS: f32 = 300.0;
/// WinUI 3 `Expander` `ExpandDown` & `NavigationView` trailing edge duration (`333ms`).
pub const DURATION_EXPAND_MS: f32 = 333.0;
/// Fluent 2 `durationSlower` (`400ms` — deliberate transitions & Windows tooltip hover delay).
pub const DURATION_SLOWER_MS: f32 = 400.0;
/// Fluent 2 `durationUltraSlow` (`500ms` — ambient / illustrative transitions).
pub const DURATION_ULTRA_SLOW_MS: f32 = 500.0;

// ── Cubic-Bezier Curves (WinUI 3 + Fluent 2 `@fluentui/tokens/curves.ts`) ────
/// Official WinUI 3 `ControlFastOutSlowInKeySpline` & Fluent 2 `curveDecelerateMid` `(0, 0, 0, 1)`.
/// Use for UI entering or expanding into view.
pub const FAST_OUT_SLOW_IN: (f32, f32, f32, f32) = (0.0, 0.0, 0.0, 1.0);
/// Alias for [`FAST_OUT_SLOW_IN`] (`curveDecelerateMid`).
pub const CURVE_DECELERATE_MID: (f32, f32, f32, f32) = FAST_OUT_SLOW_IN;
/// Fluent 2 `curveDecelerateMax` `(0.1, 0.9, 0.2, 1.0)` — expressive fast entrance.
pub const CURVE_DECELERATE_MAX: (f32, f32, f32, f32) = (0.1, 0.9, 0.2, 1.0);
/// Fluent 2 `curveDecelerateMin` `(0.33, 0.0, 0.1, 1.0)` — gentle entrance.
pub const CURVE_DECELERATE_MIN: (f32, f32, f32, f32) = (0.33, 0.0, 0.1, 1.0);

/// Official WinUI 3 `ControlSlowOutFastIn` & Fluent 2 `curveAccelerateMid` `(1, 0, 1, 1)`.
/// Use for UI exiting or collapsing out of view.
pub const SLOW_OUT_FAST_IN: (f32, f32, f32, f32) = (1.0, 0.0, 1.0, 1.0);
/// Alias for [`SLOW_OUT_FAST_IN`] (`curveAccelerateMid`).
pub const CURVE_ACCELERATE_MID: (f32, f32, f32, f32) = SLOW_OUT_FAST_IN;
/// Fluent 2 `curveAccelerateMax` `(0.9, 0.1, 1.0, 0.2)` — rapid exit.
pub const CURVE_ACCELERATE_MAX: (f32, f32, f32, f32) = (0.9, 0.1, 1.0, 0.2);
/// Fluent 2 `curveAccelerateMin` `(0.8, 0.0, 0.78, 1.0)` — gentle exit.
pub const CURVE_ACCELERATE_MIN: (f32, f32, f32, f32) = (0.8, 0.0, 0.78, 1.0);

/// Fluent 2 `curveEasyEase` `(0.33, 0.0, 0.67, 1.0)` — smooth in-place state or position changes.
pub const CURVE_EASY_EASE: (f32, f32, f32, f32) = (0.33, 0.0, 0.67, 1.0);
/// Fluent 2 `curveEasyEaseMax` `(0.8, 0.0, 0.2, 1.0)` — dramatic point-to-point motion.
pub const CURVE_EASY_EASE_MAX: (f32, f32, f32, f32) = (0.8, 0.0, 0.2, 1.0);
/// Fluent 2 `curveLinear` `(0.0, 0.0, 1.0, 1.0)` — opacity fades and continuous progress.
pub const CURVE_LINEAR: (f32, f32, f32, f32) = (0.0, 0.0, 1.0, 1.0);

/// WinUI 3 `Expander.xaml` `CollapseUp` spline `(1.0, 1.0, 0.0, 1.0)`.
pub const CURVE_EXPANDER_COLLAPSE: (f32, f32, f32, f32) = (1.0, 1.0, 0.0, 1.0);
/// WinUI 3 `AnimatedChevronUpDownSmallVisualSource.cpp` `CubicBezierEasingFunction_0`.
pub const CURVE_CHEVRON_FLIP: (f32, f32, f32, f32) = (0.167, 0.167, 0.0, 1.0);

/// Convert a `(x1, y1, x2, y2)` cubic-bezier tuple into [`Easing::Bezier`].
#[inline]
pub const fn bezier_easing(curve: (f32, f32, f32, f32)) -> Easing {
    Easing::Bezier(curve.0, curve.1, curve.2, curve.3)
}

// ── Physical Springs ─────────────────────────────────────────────────────────
/// Snappy, well-damped Fluent spring for `ToggleSwitch` thumb glide & stretch.
#[inline]
pub fn switch_spring() -> Spring {
    Spring::new(190.0).damping_ratio(0.84)
}

/// Crisp WinUI 3 spring for `Slider` inner thumb dot bloom (hover) & press squish.
#[inline]
pub fn slider_thumb_spring() -> Spring {
    Spring::new(160.0).damping_ratio(0.80)
}

/// Smooth point-to-point spring for `NavigationView` 3×16px selection indicator glide.
#[inline]
pub fn nav_indicator_spring() -> Spring {
    Spring::new(230.0).damping_ratio(0.85)
}

/// Crisp, zero-overshoot spring for `Segmented` sliding pill indicator.
#[inline]
pub fn segmented_spring() -> Spring {
    Spring::new(360.0).damping_ratio(0.94)
}

// ── Entrance & Exit Motion Presets ───────────────────────────────────────────
/// Official WinUI 3 `EntranceNavigationTransitionInfo` (14px upward glide + opacity fade).
pub fn page_entrance() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_NORMAL_MS).easing(bezier_easing(FAST_OUT_SLOW_IN)))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::TranslateY, [14.0, 0.0])
}

/// Official WinUI 3 `SettingsExpander` / `InfoBar` reveal motion (-6px slide down + fade).
pub fn expander_reveal() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_FAST_MS).easing(bezier_easing(FAST_OUT_SLOW_IN)))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::TranslateY, [-6.0, 0.0])
}

/// Official WinUI 3 `ContentDialog` entrance (`ContentDialog_themeresources.xaml`:
/// scale `1.05 → 1.0` over `250ms` `ControlFastOutSlowIn` + opacity `0 → 1`).
pub fn dialog_enter() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_NORMAL_MS).easing(bezier_easing(FAST_OUT_SLOW_IN)))
        .values(MotionChannel::Opacity, [0.0, 1.0])
        .values(MotionChannel::Scale, [1.05, 1.0])
}

/// Alias for [`dialog_enter`] preserving legacy naming.
#[inline]
pub fn dialog_entrance() -> MotionSpec {
    dialog_enter()
}

/// Official WinUI 3 `ContentDialog` exit (`scale 1.0 → 1.05` + opacity `1 → 0` over `167ms`
/// `SlowOutFastIn` / Fluent 2 `curveAccelerateMid`).
pub fn dialog_exit() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_FAST_MS).easing(bezier_easing(SLOW_OUT_FAST_IN)))
        .values(MotionChannel::Opacity, [1.0, 0.0])
        .values(MotionChannel::Scale, [1.0, 1.05])
}

/// Official WinUI 3 `ContentDialog` smoke backdrop fade-in (`ControlFasterAnimationDuration = 83ms`).
pub fn scrim_fade() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_FASTER_MS).easing(bezier_easing(FAST_OUT_SLOW_IN)))
        .values(MotionChannel::Opacity, [0.0, 1.0])
}

/// Alias for [`scrim_fade`] preserving legacy naming.
#[inline]
pub fn scrim_fade_in() -> MotionSpec {
    scrim_fade()
}

/// Smoke backdrop fade-out (`83ms`, Fluent 2 linear opacity fade).
pub fn scrim_fade_out() -> MotionSpec {
    MotionSpec::new(KeyframeTiming::new(DURATION_FASTER_MS).easing(bezier_easing(CURVE_LINEAR)))
        .values(MotionChannel::Opacity, [1.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_ladder_is_strictly_monotonic() {
        let durations = [
            DURATION_ULTRA_FAST_MS,
            DURATION_FASTER_MS,
            DURATION_FAST_MS,
            DURATION_NORMAL_MS,
            DURATION_SLOW_MS,
            DURATION_EXPAND_MS,
            DURATION_SLOWER_MS,
            DURATION_ULTRA_SLOW_MS,
        ];
        assert!(durations.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn fluent2_and_winui3_curves_match_spec() {
        assert_eq!(FAST_OUT_SLOW_IN, (0.0, 0.0, 0.0, 1.0));
        assert_eq!(CURVE_DECELERATE_MID, FAST_OUT_SLOW_IN);
        assert_eq!(SLOW_OUT_FAST_IN, (1.0, 0.0, 1.0, 1.0));
        assert_eq!(CURVE_ACCELERATE_MID, SLOW_OUT_FAST_IN);
        assert_eq!(CURVE_EASY_EASE, (0.33, 0.0, 0.67, 1.0));
        assert_eq!(CURVE_DECELERATE_MAX, (0.1, 0.9, 0.2, 1.0));
        let _ = (
            switch_spring(),
            slider_thumb_spring(),
            nav_indicator_spring(),
            segmented_spring(),
            page_entrance(),
            expander_reveal(),
            dialog_enter(),
            dialog_entrance(),
            dialog_exit(),
            scrim_fade(),
            scrim_fade_in(),
            scrim_fade_out(),
        );
    }
}
