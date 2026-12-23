//! Official Microsoft WinUI 3 Fluent Motion curves, timings, springs, and entrance presets.
//!
//! Reference values from WinUI 3 (`Common_themeresources_any.xaml` & Microsoft Fluent Motion docs):
//! - `ControlFastOutSlowInKeySpline`: cubic-bezier `(0.0, 0.0, 0.0, 1.0)`
//! - `ControlNormalAnimationDuration`: `250ms`, `ControlFastAnimationDuration`: `167ms`,
//!   `ControlFasterAnimationDuration`: `83ms`

use nsh_core::{
    animation::{Easing, KeyframeTiming, MotionChannel, MotionSpec},
    element::Spring,
};

/// `ControlFasterAnimationDuration` (83ms — micro pointer feedback).
pub const DURATION_FASTER_MS: f32 = 83.0;
/// `ControlFastAnimationDuration` (167ms — toggle, button, segmented state changes).
pub const DURATION_FAST_MS: f32 = 167.0;
/// `ControlNormalAnimationDuration` (250ms — page entrance, dialog reveal).
pub const DURATION_NORMAL_MS: f32 = 250.0;

/// Official WinUI 3 `ControlFastOutSlowInKeySpline` `(0.0, 0.0, 0.0, 1.0)`.
pub const FAST_OUT_SLOW_IN: (f32, f32, f32, f32) = (0.0, 0.0, 0.0, 1.0);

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

/// Official WinUI 3 `EntranceNavigationTransitionInfo` (14px upward glide + opacity fade).
pub fn page_entrance() -> MotionSpec {
    MotionSpec::new(
        KeyframeTiming::new(DURATION_NORMAL_MS).easing(Easing::Bezier(0.0, 0.0, 0.0, 1.0)),
    )
    .values(MotionChannel::Opacity, [0.0, 1.0])
    .values(MotionChannel::TranslateY, [14.0, 0.0])
}

/// Official WinUI 3 `SettingsExpander` / `InfoBar` reveal motion (-6px slide down + fade).
pub fn expander_reveal() -> MotionSpec {
    MotionSpec::new(
        KeyframeTiming::new(DURATION_FAST_MS).easing(Easing::Bezier(0.0, 0.0, 0.0, 1.0)),
    )
    .values(MotionChannel::Opacity, [0.0, 1.0])
    .values(MotionChannel::TranslateY, [-6.0, 0.0])
}

/// Official WinUI 3 `ContentDialog` entrance (`ContentDialog_themeresources.xaml`:
/// scale `1.05 → 1.0` over `250ms` `ControlFastOutSlowIn` + opacity `0 → 1`).
pub fn dialog_entrance() -> MotionSpec {
    MotionSpec::new(
        KeyframeTiming::new(DURATION_NORMAL_MS).easing(Easing::Bezier(0.0, 0.0, 0.0, 1.0)),
    )
    .values(MotionChannel::Opacity, [0.0, 1.0])
    .values(MotionChannel::Scale, [1.05, 1.0])
}

/// Official WinUI 3 `ContentDialog` smoke backdrop fade (`ControlFasterAnimationDuration = 83ms`).
pub fn scrim_fade_in() -> MotionSpec {
    MotionSpec::new(
        KeyframeTiming::new(DURATION_FASTER_MS).easing(Easing::Bezier(0.0, 0.0, 0.0, 1.0)),
    )
    .values(MotionChannel::Opacity, [0.0, 1.0])
}
