//! Fluent 2 (`DESIGN.md`) spacing ladder (`2px`–`32px`) and semantic control padding tokens.

// ── Spacing Ladder (Fluent 2 `DESIGN.md`: 2px–32px) ──────────────────────────
pub const SPACE_NONE: f32 = 0.0;
pub const SPACE_XXS: f32 = 2.0;
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_S_NUDGE: f32 = 6.0;
pub const SPACE_S: f32 = 8.0;
pub const SPACE_M_NUDGE: f32 = 10.0;
pub const SPACE_M: f32 = 12.0;
pub const SPACE_L: f32 = 16.0;
pub const SPACE_XL: f32 = 20.0;
pub const SPACE_XXL: f32 = 24.0;
pub const SPACE_XXXL: f32 = 32.0;

// ── Semantic Component Padding ───────────────────────────────────────────────
/// Standard horizontal padding inside buttons and text inputs (`12px`, `SPACE_M`).
pub const CONTROL_PAD_X: f32 = SPACE_M;
/// Standard horizontal and vertical padding inside `SettingsCard` (`16px`, `SPACE_L`).
pub const SETTINGS_CARD_PAD_X: f32 = SPACE_L;
/// Standard `ContentDialog` body & footer padding (`24px`, `SPACE_XXL`).
pub const DIALOG_PAD: f32 = SPACE_XXL;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_ladder_is_strictly_monotonic() {
        let spacings = [
            SPACE_NONE,
            SPACE_XXS,
            SPACE_XS,
            SPACE_S_NUDGE,
            SPACE_S,
            SPACE_M_NUDGE,
            SPACE_M,
            SPACE_L,
            SPACE_XL,
            SPACE_XXL,
            SPACE_XXXL,
        ];
        assert!(spacings.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(CONTROL_PAD_X, 12.0);
        assert_eq!(SETTINGS_CARD_PAD_X, 16.0);
    }
}
