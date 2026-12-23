//! Official WinUI 3 `MenuFlyout` geometry sourced verbatim from
//! `microsoft-ui-xaml/controls/dev/CommonStyles/MenuFlyout_themeresources.xaml` and
//! `CascadingMenuHelper.h`, plus row layout, width measurement, and taskbar/cursor/submenu
//! placement (including Right-to-Left mirroring).

use crate::{Density, InternalItem};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_METRICS, IDWriteFactory, IDWriteTextFormat,
};

// Official `MenuFlyout_themeresources.xaml` tokens (DIPs):
// - `MenuFlyoutPresenterBorderThemeThickness`: `1` (line 42, 208)
// - `MenuFlyoutPresenterThemePadding`: `0, 2, 0, 2` (line 255)
// - `MenuFlyoutItemMargin`: `4, 2, 4, 2` (line 259)
// - `MenuFlyoutItemThemePaddingNarrow`: `11, 4, 11, 5` (line 261) + `14px` line height (`19.0`) -> `28.0`
//   (`28.0 + 2*2.0 = 32.0` row pitch matching `MenuFlyoutThemeMinHeight`, line 256)
// - `MenuFlyoutItemThemePadding`: `11, 8, 11, 9` (line 260) + `14px` line height (`19.0`) -> `36.0`
// - `MenuFlyoutItemPlaceholderThemeThickness`: `28, 0, 0, 0` (line 46, 212)
// - `MenuFlyoutItemDoublePlaceholderThemeThickness`: `56, 0, 0, 0` (line 47, 213)
// - `MenuFlyoutItemChevronMargin`: `24, 0, 0, -1` (line 257), chevron & check `FontSize`: `12` (lines 488, 720)
// - `SplitMenuFlyoutItemSeparatorHeight`: `18` (line 262)
// - `SplitMenuFlyoutItemChevronButtonWidth`: `38` (line 263)
// - `MenuFlyoutSeparatorHeight`: `1` + `MenuFlyoutSeparatorThemePadding`: `-4, 1, -4, 1` -> `3.0`
// - `FlyoutThemeMinWidth`: `96`, `OverlayCornerRadius`: `8`, `ControlCornerRadius`: `4`
// - `CascadingMenuHelper::m_subMenuOverlapPixels`: `4` (`CascadingMenuHelper.h:122`)
pub(crate) const PRESENTER_BORDER: f32 = 1.0;
pub(crate) const PRESENTER_PAD_V: f32 = 2.0;
pub(crate) const ITEM_MARGIN_H: f32 = 4.0;
pub(crate) const ITEM_MARGIN_V: f32 = 2.0;
pub(crate) const ITEM_PAD_H: f32 = 11.0;
pub(crate) const PLACEHOLDER_SLOT: f32 = 28.0;
pub(crate) const ICON_GLYPH_SIZE: f32 = 16.0;
pub(crate) const SMALL_GLYPH_SIZE: f32 = 12.0;
pub(crate) const CHEVRON_MARGIN_LEFT: f32 = 24.0;
pub(crate) const SPLIT_SEP_H: f32 = 18.0;
pub(crate) const SPLIT_CHEVRON_W: f32 = 38.0;
pub(crate) const SUBMENU_OVERLAP_DIP: f32 = 4.0;
pub(crate) const ITEM_H_COMPACT: f32 = 28.0;
pub(crate) const ITEM_H_COMFORTABLE: f32 = 36.0;
pub(crate) const SEP_H: f32 = 3.0;
pub(crate) const MIN_W: f32 = 96.0;
pub(crate) const MAX_W: f32 = 360.0;
pub(crate) const CORNER_RADIUS: f32 = 8.0;
pub(crate) const CONTROL_CORNER_RADIUS: f32 = 4.0;

pub(crate) const fn item_height(density: Density) -> f32 {
    match density {
        Density::Compact => ITEM_H_COMPACT,
        Density::Comfortable => ITEM_H_COMFORTABLE,
    }
}

// Official `ThemeShadow::GetInsetsForWindowedPopup(DropShadowDepthClass::Medium)`
// (`microsoft-ui-xaml/dxaml/xcp/components/graphics/ThemeShadow.cpp:204-209`).
pub(crate) const SHADOW_PAD_X_DIP: f32 = 10.0;
pub(crate) const SHADOW_PAD_TOP_DIP: f32 = 2.0;
pub(crate) const SHADOW_PAD_BOTTOM_DIP: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowKind {
    Action,
    Submenu,
    Split,
}

impl RowKind {
    pub(crate) const fn has_submenu(self) -> bool {
        matches!(self, Self::Submenu | Self::Split)
    }

    pub(crate) const fn is_split(self) -> bool {
        matches!(self, Self::Split)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RowLayout {
    pub(crate) top: f32,
    pub(crate) entry_idx: usize,
    pub(crate) enabled: bool,
    pub(crate) kind: RowKind,
}

#[derive(Clone, Debug)]
pub(crate) struct MenuLayout {
    pub(crate) rows: Vec<RowLayout>,
    pub(crate) item_h: f32,
    pub(crate) dip_h: f32,
    pub(crate) has_checks: bool,
    pub(crate) has_icons: bool,
    pub(crate) has_submenus: bool,
}

impl MenuLayout {
    /// Leading horizontal offset before the label text (0, 28, or 56 DIP per WinUI 3
    /// `CheckPlaceholderStates`).
    pub(crate) const fn text_leading_offset(&self) -> f32 {
        (if self.has_checks {
            PLACEHOLDER_SLOT
        } else {
            0.0
        }) + (if self.has_icons {
            PLACEHOLDER_SLOT
        } else {
            0.0
        })
    }

    /// Leading horizontal offset before an item's icon (0 or 28 DIP when checks are present).
    pub(crate) const fn icon_leading_offset(&self) -> f32 {
        if self.has_checks {
            PLACEHOLDER_SLOT
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ShadowPadding {
    pub(crate) x: i32,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

impl ShadowPadding {
    pub(crate) fn for_scale(scale: f32) -> Self {
        Self {
            x: (SHADOW_PAD_X_DIP * scale).round() as i32,
            top: (SHADOW_PAD_TOP_DIP * scale).round() as i32,
            bottom: (SHADOW_PAD_BOTTOM_DIP * scale).round() as i32,
        }
    }

    pub(crate) fn as_tuple(self) -> (i32, i32, i32, i32) {
        (self.x, self.top, self.x, self.bottom)
    }
}

pub(crate) fn content_top_inset() -> f32 {
    PRESENTER_BORDER + PRESENTER_PAD_V
}

pub(crate) fn item_left_edge() -> f32 {
    PRESENTER_BORDER + ITEM_MARGIN_H
}

pub(crate) fn layout_items(items: &[InternalItem], density: Density) -> MenuLayout {
    let item_h = item_height(density);
    let mut rows = Vec::new();
    let mut y = content_top_inset();
    let mut has_checks = false;
    let mut has_icons = false;
    let mut has_submenus = false;
    for (idx, item) in items.iter().enumerate() {
        match item {
            InternalItem::Separator => y += SEP_H,
            InternalItem::Action {
                icon,
                check,
                enabled,
                ..
            } => {
                has_checks |= check.is_checkable();
                has_icons |= icon.is_some();
                rows.push(RowLayout {
                    top: y + ITEM_MARGIN_V,
                    entry_idx: idx,
                    enabled: *enabled,
                    kind: RowKind::Action,
                });
                y += item_h + ITEM_MARGIN_V * 2.0;
            }
            InternalItem::Submenu { icon, enabled, .. } => {
                has_icons |= icon.is_some();
                has_submenus = true;
                rows.push(RowLayout {
                    top: y + ITEM_MARGIN_V,
                    entry_idx: idx,
                    enabled: *enabled,
                    kind: RowKind::Submenu,
                });
                y += item_h + ITEM_MARGIN_V * 2.0;
            }
            InternalItem::Split { icon, enabled, .. } => {
                has_icons |= icon.is_some();
                has_submenus = true;
                rows.push(RowLayout {
                    top: y + ITEM_MARGIN_V,
                    entry_idx: idx,
                    enabled: *enabled,
                    kind: RowKind::Split,
                });
                y += item_h + ITEM_MARGIN_V * 2.0;
            }
        }
    }
    MenuLayout {
        rows,
        item_h,
        dip_h: y + content_top_inset(),
        has_checks,
        has_icons,
        has_submenus,
    }
}

pub(crate) fn measure_text(dw: &IDWriteFactory, fmt: &IDWriteTextFormat, text: &str) -> f32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let Ok(layout) = (unsafe { dw.CreateTextLayout(&wide, fmt, 1000.0, ITEM_H_COMFORTABLE) })
    else {
        return text.chars().count() as f32 * 8.0;
    };
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
        metrics.widthIncludingTrailingWhitespace
    } else {
        0.0
    }
}

pub(crate) fn measure_menu_width(
    dw: &IDWriteFactory,
    fmt_body: &IDWriteTextFormat,
    fmt_accel: &IDWriteTextFormat,
    items: &[InternalItem],
    layout: &MenuLayout,
    max_w: f32,
) -> f32 {
    let left_pad = item_left_edge() + ITEM_PAD_H + layout.text_leading_offset();
    let right_pad = item_left_edge() + ITEM_PAD_H;
    let chevron_w = if layout.has_submenus {
        CHEVRON_MARGIN_LEFT + SMALL_GLYPH_SIZE
    } else {
        0.0
    };
    let max_row = items
        .iter()
        .filter_map(|item| match item {
            InternalItem::Action {
                label, shortcut, ..
            } => {
                let lw = measure_text(dw, fmt_body, label);
                let sw = shortcut.as_deref().map_or(0.0, |s| {
                    CHEVRON_MARGIN_LEFT + measure_text(dw, fmt_accel, s)
                });
                Some(left_pad + lw + sw.max(chevron_w) + right_pad)
            }
            InternalItem::Submenu { label, .. } => {
                let lw = measure_text(dw, fmt_body, label);
                Some(left_pad + lw + chevron_w + right_pad)
            }
            InternalItem::Split { label, .. } => {
                let lw = measure_text(dw, fmt_body, label);
                Some(left_pad + lw + (SPLIT_CHEVRON_W + 12.0) + item_left_edge())
            }
            InternalItem::Separator => None,
        })
        .fold(MIN_W, f32::max);
    max_row.ceil().clamp(MIN_W, max_w.max(MIN_W))
}

/// Anchors a main-taskbar tray menu with **fixed Y flush against the taskbar edge** (`rcWork`),
/// letting only X follow the cursor — matching Windows 11 native taskbar flyouts.
/// Falls back to [`place_menu_px`] when the taskbar is auto-hidden (`work == mon`).
pub fn place_taskbar_menu_px(
    cursor: (i32, i32),
    size: (i32, i32),
    mon: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
    margin: i32,
) -> (i32, i32, bool) {
    let ((cx, cy), (mw, mh), (ml, mt, mr, mb), (wl, wt, wr, wb)) = (cursor, size, mon, work);
    if wb < mb {
        let (min_x, max_x) = (wl + margin, (wr - mw - margin).max(wl + margin));
        let x = if cx + mw + margin <= wr { cx } else { cx - mw }.clamp(min_x, max_x);
        let y = (wb - mh).max(wt + margin);
        (x, y, true)
    } else if wt > mt {
        let (min_x, max_x) = (wl + margin, (wr - mw - margin).max(wl + margin));
        let x = if cx + mw + margin <= wr { cx } else { cx - mw }.clamp(min_x, max_x);
        let y = wt.min((wb - mh - margin).max(wt));
        (x, y, false)
    } else if wl > ml {
        let (min_y, max_y) = (wt + margin, (wb - mh - margin).max(wt + margin));
        let open_up = cy - mh >= min_y;
        let y = if open_up { cy - mh } else { cy }.clamp(min_y, max_y);
        (wl, y, open_up)
    } else if wr < mr {
        let (min_y, max_y) = (wt + margin, (wb - mh - margin).max(wt + margin));
        let open_up = cy - mh >= min_y;
        let y = if open_up { cy - mh } else { cy }.clamp(min_y, max_y);
        ((wr - mw).max(wl + margin), y, open_up)
    } else {
        place_menu_px(cursor, size, mon, margin)
    }
}

/// Anchors at the upper-right of `cursor`, flipping left or downward only on monitor overflow.
pub fn place_menu_px(
    cursor: (i32, i32),
    size: (i32, i32),
    mon: (i32, i32, i32, i32),
    margin: i32,
) -> (i32, i32, bool) {
    let ((cx, cy), (mw, mh), (ml, mt, mr, mb)) = (cursor, size, mon);
    let (min_x, max_x) = (ml + margin, (mr - mw - margin).max(ml + margin));
    let x = if cx + mw + margin <= mr { cx } else { cx - mw }.clamp(min_x, max_x);
    let (min_y, max_y) = (mt + margin, (mb - mh - margin).max(mt + margin));
    let open_up = cy - mh >= min_y;
    let y = if open_up { cy - mh } else { cy }.clamp(min_y, max_y);
    (x, y, open_up)
}

/// Anchors a cascading submenu card next to its parent row (overlapping by `overlap_px` per
/// WinUI 3 `CascadingMenuHelper::m_subMenuOverlapPixels = 4 DIP`). Prefers opening to the right
/// in LTR (`rtl = false`) or to the left in RTL (`rtl = true`), flipping automatically on monitor
/// edge overflow.
#[allow(clippy::too_many_arguments)]
pub fn place_submenu_px(
    parent_card: (i32, i32, i32, i32),
    row_top_px: i32,
    first_row_top_px: i32,
    child_size: (i32, i32),
    mon: (i32, i32, i32, i32),
    margin: i32,
    overlap_px: i32,
    rtl: bool,
) -> (i32, i32, bool) {
    let ((pl, pt, pr, _pb), (cw, ch), (ml, mt, mr, mb)) = (parent_card, child_size, mon);
    let (min_x, max_x) = (ml + margin, (mr - cw - margin).max(ml + margin));
    let right_x = pr - overlap_px;
    let left_x = pl - cw + overlap_px;
    let x = if rtl {
        if left_x >= min_x {
            left_x
        } else if right_x + cw + margin <= mr {
            right_x
        } else {
            left_x.clamp(min_x, max_x)
        }
    } else if right_x + cw + margin <= mr {
        right_x
    } else if left_x >= min_x {
        left_x
    } else {
        right_x.clamp(min_x, max_x)
    };

    let (min_y, max_y) = (mt + margin, (mb - ch - margin).max(mt + margin));
    let ideal_y = pt + row_top_px - first_row_top_px;
    let open_up = ideal_y > max_y;
    let y = ideal_y.clamp(min_y, max_y);
    (x, y, open_up)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Menu, MenuItem, lower_items};

    #[test]
    fn layout_matches_official_winui3_narrow_and_comfortable_tokens() {
        let two = Menu::<String>::new()
            .with(MenuItem::action("a", "Task Manager").icon('\u{E713}'))
            .with_separator()
            .with(MenuItem::action("b", "Taskbar settings").icon('\u{E713}'));
        let (two_in, _) = lower_items(&two);
        let l2 = layout_items(&two_in, Density::Compact);
        assert!((l2.rows[0].top - 5.0).abs() < 0.01);
        assert!((l2.rows[1].top - 40.0).abs() < 0.01);
        assert!((l2.dip_h - 73.0).abs() < 0.01);
        assert!(!l2.has_checks && l2.has_icons && !l2.has_submenus);
        assert!((l2.text_leading_offset() - 28.0).abs() < 0.01);

        let l2_comf = layout_items(&two_in, Density::Comfortable);
        assert!((l2_comf.item_h - 36.0).abs() < 0.01);
        assert!((l2_comf.dip_h - 89.0).abs() < 0.01);

        let mixed = Menu::<String>::new()
            .with(MenuItem::toggle("t", "Auto-start", true).icon('\u{E713}'))
            .with(MenuItem::radio("r", "System", true))
            .with(MenuItem::submenu(
                "More",
                Menu::new().with(MenuItem::action("x", "Sub")),
            ))
            .with(MenuItem::split(
                "share",
                "Share",
                Menu::new().with(MenuItem::action("copy", "Copy")),
            ));
        let (mixed_in, _) = lower_items(&mixed);
        let lm = layout_items(&mixed_in, Density::Compact);
        assert!(lm.has_checks && lm.has_icons && lm.has_submenus);
        assert!((lm.icon_leading_offset() - 28.0).abs() < 0.01);
        assert!((lm.text_leading_offset() - 56.0).abs() < 0.01);
        assert_eq!(lm.rows[2].kind, RowKind::Submenu);
        assert_eq!(lm.rows[3].kind, RowKind::Split);
    }

    #[test]
    fn taskbar_placement_fixes_y_flush_above_taskbar() {
        let mon = (0, 0, 3840, 2160);
        let work = (0, 0, 3840, 2052);
        let (x1, y1, up1) = place_taskbar_menu_px((3000, 2070), (324, 453), mon, work, 27);
        let (x2, y2, up2) = place_taskbar_menu_px((3040, 2145), (324, 453), mon, work, 27);
        assert!(up1 && up2);
        assert_eq!(y1, 2052 - 453);
        assert_eq!(y2, y1);
        assert_eq!((x1, x2), (3000, 3040));
    }

    #[test]
    fn placement_prefers_upper_right_and_flips_on_edges() {
        let mon = (0, 0, 3840, 2160);
        assert_eq!(
            place_menu_px((3000, 2120), (456, 240), mon, 8),
            (3000, 1880, true)
        );
        assert_eq!(
            place_menu_px((3600, 2120), (456, 240), mon, 8),
            (3144, 1880, true)
        );
        assert_eq!(
            place_menu_px((3000, 40), (456, 240), mon, 8),
            (3000, 40, false)
        );
    }

    #[test]
    fn submenu_placement_supports_ltr_and_rtl_flipping() {
        let mon = (0, 0, 1920, 1080);
        // LTR: prefers right
        assert_eq!(
            place_submenu_px((400, 500, 600, 700), 40, 5, (180, 140), mon, 12, 4, false),
            (596, 535, false)
        );
        // LTR near right edge: flips left
        assert_eq!(
            place_submenu_px((1700, 500, 1900, 700), 40, 5, (180, 140), mon, 12, 4, false),
            (1524, 535, false)
        );
        // RTL: prefers left (`pl(400) - cw(180) + overlap(4) = 224`)
        assert_eq!(
            place_submenu_px((400, 500, 600, 700), 40, 5, (180, 140), mon, 12, 4, true),
            (224, 535, false)
        );
        // RTL near left edge: flips right (`pr(250) - overlap(4) = 246`)
        assert_eq!(
            place_submenu_px((50, 500, 250, 700), 40, 5, (180, 140), mon, 12, 4, true),
            (246, 535, false)
        );
    }
}
