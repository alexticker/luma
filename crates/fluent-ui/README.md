# `fluent-ui`

Native **Windows 11 Fluent Design 2 / WinUI 3** component library for Rust on [NSH](https://github.com/nicer-sh/nsh), shared identically across **Luma** and **CenterDot**.

`fluent-ui` renders pure typed-Rust WinUI 3 controls with Direct2D vector chrome, live Windows system accent color integration, exact `SegoeIcons.ttf` TrueType glyph outlines, and hardware-accelerated motion — with zero webview overhead and zero unused bloat.

---

## Crate Architecture

```text
crates/fluent-ui/
├── Cargo.toml
├── DESIGN.md                     # Official Fluent UI 2 / Fluent UI React v9 design specification
├── README.md                     # Crate guide, token system, component catalog, and examples
└── src/
    ├── lib.rs                    # Top-level modules & ergonomic re-exports
    ├── tokens/                   # Fluent 2 & WinUI 3 Design Token Layer
    │   ├── mod.rs                # Unified re-exports + FLUENT_THEME_JSON
    │   ├── accent.rs             # Single Win32 AccentPalette registry reader (7 slots) & reactive signal
    │   ├── color.rs              # WinUI 3 Light/Dark FluentColors & pixel-buffer FluentPalette
    │   ├── typography.rs         # Segoe UI Variable type ramp (sizes, line heights, font stacks)
    │   ├── shape.rs              # Corner radius scale, stroke scale & WinUI 3 control geometry
    │   ├── spacing.rs            # Fluent 2 2px–32px spacing ladder & component padding tokens
    │   ├── elevation.rs          # Fluent 2 shadow2–shadow64 overlay elevation ladder
    │   └── motion.rs             # WinUI 3 + Fluent 2 durations, curves, springs & presets
    ├── primitives/               # Shared Direct2D Chrome & Glyph Primitives
    │   ├── mod.rs
    │   ├── surface.rs            # Elevation border brushes, Inner/OuterBorderEdge & focus_ring
    │   └── segoe_glyphs.rs       # Cached SegoeIcons.ttf paths & 0°↔180° rotating chevron
    ├── icons/                    # Decoupled Standalone `.svg` & Path Icon System
    │   └── mod.rs                # WinUI 3 IconSource, zero-dep cached SVG parser, paint_icon, icon/icon_colored/icon_sized
    └── components/               # Production WinUI 3 Components (13 component families)
        ├── mod.rs
        ├── button.rs             # Button, ToggleButton, IconButton, ToolTip
        ├── toggle_switch.rs      # ToggleSwitch
        ├── slider.rs             # Slider
        ├── number_box.rs         # NumberBox (Compact SpinButton + UpDownPopup)
        ├── text_box.rs           # TextBox (InnerBorderEdge + curved focus bevel)
        ├── combo_box.rs          # ComboBox (Acrylic flyout + animated selection pill)
        ├── segmented.rs          # Segmented (GPU spring sliding-pill control)
        ├── info_bar.rs           # InfoBar (Informational, Success, Warning, Error)
        ├── settings.rs           # SettingsCard, SettingsExpander, SettingsGroup, SectionHeader, Divider
        ├── navigation.rs         # TitleBar, NavigationView pane, ContentSurface, PageContainer
        ├── dialog.rs             # ContentDialog & animated ContentDialogHost
        ├── color_picker.rs       # ColorPicker inside ContentDialog (HSV spectrum + Value slider)
        └── keycap.rs             # Keyboard shortcut keycap pills & chord rows
```

---

## Fluent 2 Design Token System

All visual constants live in `fluent_ui::tokens` (also re-exported flat at `fluent_ui::tokens::*`), organized along the official Fluent 2 taxonomy:

| Module | Purpose | Highlights |
| --- | --- | --- |
| `tokens::accent` | Live Windows 11 system accent | Single `#[cfg(windows)]` `advapi32::RegGetValueW` reader for `HKCU\...\Explorer\Accent\AccentPalette` (`AccentSlot::Light3`..`Dark3`) + reactive `reactive_accent_color()` subscription |
| `tokens::color` | Semantic Light/Dark palette | `FluentColors` (`text_*`, `layer_*`, `surface_*`, `card_*`, `control_*`, `subtle_*`, `accent_*`, `elevation_border_*`, `focus_stroke_*`, `success`/`caution`/`critical`/`info_bg`, `shadow_*`) + `FluentPalette` |
| `tokens::typography` | Segoe UI Variable type ramp | `TYPE_CAPTION_2` (`10px`) through `TYPE_DISPLAY` (`68px`), paired `LINE_HEIGHT_*`, `FONT_UI` (`Segoe UI Variable`), `FONT_MONO` (`Cascadia Code`), `FONT_ICONS` (`Segoe Fluent Icons`) |
| `tokens::shape` | Radii, strokes & control geometry | `RADIUS_NONE`..`RADIUS_CIRCULAR`, `CONTROL_CORNER_RADIUS` (`4px`), `OVERLAY_CORNER_RADIUS` (`8px`), `STROKE_THIN`..`STROKE_THICKEST` (`1–4px`), `CONTROL_HEIGHT` (`32px`), `SWITCH_*`, `SLIDER_*`, `SETTINGS_*`, `NAV_*` |
| `tokens::spacing` | Fluent 2 spacing ladder | `SPACE_XXS` (`2px`) through `SPACE_XXXL` (`32px`), `CONTROL_PAD_X` (`12px`), `SETTINGS_CARD_PAD_X` (`16px`), `DIALOG_PAD` (`24px`) |
| `tokens::elevation` | Overlay shadow ladder | `FluentElevation` (`ELEVATION_2`..`ELEVATION_64`) for tooltips, flyouts, popovers, and modal dialogs (flat controls carry no drop shadow) |
| `tokens::motion` | Durations, curves & springs | `50ms`–`500ms` ladder (WinUI 3 60Hz core `83`/`167`/`250`/`333ms`), `FAST_OUT_SLOW_IN`, `SLOW_OUT_FAST_IN`, `CURVE_*`, `bezier_easing()`, `switch_spring()`, `slider_thumb_spring()`, `nav_indicator_spring()`, `segmented_spring()`, `page_entrance()`, `expander_reveal()`, `dialog_enter()`, `dialog_exit()`, `scrim_fade()`, `scrim_fade_out()` |

### Native WinUI 3 Desktop vs. Web Fluent 2 (`DESIGN.md`)

`DESIGN.md` documents Microsoft's Fluent 2 / Fluent UI React v9 web specification (`#242424` opaque ink, `#D1D1D1` strokes, `#0F6CBD` static brand blue, `30px` web inputs). Where native **Windows 11 WinUI 3 XAML** (`Common_themeresources_any.xaml`) diverges from web Fluent 2, `fluent-ui` adopts the **Fluent 2 token taxonomy** while prioritizing **pixel-verified Windows 11 desktop parity**:

- **Surfaces & Ink**: Mica-aware translucent desktop brushes (`#000000E4` Light / `#FFFFFFFF` Dark ink, `#FFFFFFB3` / `#FFFFFF0F` control fills, `BackgroundSizing="InnerBorderEdge"` compositing).
- **Accent**: Live Windows `AccentPalette` (`Dark1` Slot 4 in Light, `Light2` Slot 1 in Dark; `Base` Slot 3 for `InfoBar` attention), falling back to Win11 `#005FB8` / `#60CDFF`.
- **Elevation Borders**: Directional `ControlElevationBorderBrush` (bottom bevel in Light, top specular highlight in Dark) and `AccentControlElevationBorderBrush` rendered via Direct2D `EvenOdd` linear gradients in `primitives::surface`.
- **Dimensions & Motion**: `32px` desktop buttons and text inputs, `22px` shadowless Slider thumbs, `68px` `SettingsCard` / `52px` `SettingsExpander` sub-rows, and 60Hz frame-aligned `83`/`167`/`250`/`333ms` timings.

---

## Component Catalog

`fluent-ui` follows an **actively-used-first** scope: every control below is production-tested across **Luma** and **CenterDot** and visually audited against native WinUI 3 Gallery. Additional WinUI 3 controls can be added cleanly onto `tokens/` and `primitives/` as needed.

| # | Component Family | Module | Key Exports | WinUI 3 Highlights |
| --- | --- | --- | --- | --- |
| 1 | **Button, ToggleButton, IconButton & ToolTip** | `components::button` | `ButtonVariant`, `fluent_button`, `fluent_button_stretch`, `accent_button`, `subtle_button`, `destructive_button`, `fluent_icon_button`, `fluent_toggle_button`, `fluent_tooltip` | `InnerBorderEdge` / `OuterBorderEdge`, `ControlElevationBorderBrush`, `ButtonPadding=11,5,11,6`, official disabled fills, `16dp` `ToolTip` |
| 2 | **ToggleSwitch** | `components::toggle_switch` | `toggle_switch` | `40×20` track, `12px` thumb (`14px` hover, `17×14` pressed stretch), drag physics, hit slop, `ControlFastOutSlowIn` cubic-bezier timing |
| 3 | **Slider** | `components::slider` | `fluent_slider` | `4px` rail, `22×22` shadowless outer thumb + `12px` inner dot bloom/squish, zero-layout GPU `AnimatedValue` continuous drag physics (`bind_translate_x` + `ScaleX`), reactive accent |
| 4 | **NumberBox** | `components::number_box` | `fluent_number_box` | `Compact` mode, `SegoeIcons.ttf` `U+EC8F`/`U+E894`/`U+E70E`/`U+E70D` glyphs, `DeleteButton`, non-focus-stealing `UpDownPopup`, wheel & keyboard stepping |
| 5 | **TextBox** | `components::text_box` | `fluent_text_box`, `SubmitHandler` | `32px` `InnerBorderEdge` shell, resting `2px` bottom gradient, focused `2px` curved accent bevel with zero vertical jump |
| 6 | **ComboBox** | `components::combo_box` | `ComboBoxOption`, `combo_box`, `combo_box_sized` | `InnerBorderEdge` trigger, `U+E70D` chevron, `SurfaceStrokeColorFlyoutBrush` popup, animated `3×16` selection pill |
| 7 | **Segmented** | `components::segmented` | `segmented`, `segmented_reactive`, `segmented_compact` | Custom Fluent-styled GPU sliding-pill segmented control driven by `segmented_spring()` |
| 8 | **InfoBar** | `components::info_bar` | `InfoSeverity`, `info_bar` | `Informational`/`Success`/`Warning`/`Error`, `SegoeIcons.ttf` `U+F136` + `U+F13C`–`F13F` badges, live attention accent, `InnerBorderEdge` flush outline |
| 9 | **SettingsCard & SettingsExpander** | `components::settings` | `section_header`, `divider`, `settings_group`, `settings_stack`, `settings_card_standalone`, `settings_card`, `settings_sub_row`, `settings_card_with_body`, `settings_expander`, `settings_expander_row` | `68px` cards, `52px` sub-rows (`58px` indent), full-header toggle, zero chevron hover box, smooth `0°↔180°` rotating chevron, lockstep `333ms`/`167ms` height+clip expand/collapse |
| 10 | **NavigationView & TitleBar** | `components::navigation` | `NavItemSpec`, `title_bar`, `title_bar_with_icon`, `navigation_pane`, `content_surface`, `page_container` | `32px` title bar, `188px` left pane, `36px`/`40px` stride, `3×16` `ControlFastOutSlowIn` cubic-bezier indicator pill, `4×4` `InfoBadge`, `8px` top-left `InnerBorderEdge` content surface |
| 11 | **ContentDialog** | `components::dialog` | `content_dialog`, `content_dialog_host` | `OverlayCornerRadius=8`, `MinWidth=320`, `MaxWidth=548`, `24px` padding, `1px` `SurfaceStrokeColorDefault` flush outline, `50/50` footer, open/close scale+scrim animations |
| 12 | **ColorPickerDialog** | `components::color_picker` | `ColorPickerLabels`, `color_picker_dialog` | `240×240` Hue×Saturation bitmap + GPU brightness overlay, `44×240` preview bar, `22px` Value slider, `RGB`/`HSV` mode & `#RRGGBB` hex inputs, animated `More` channels |
| 13 | **Keycap** | `components::keycap` | `keycap`, `shortcut_keys` | `22px` shortcut keycap pills with `InnerBorderEdge` + `ControlElevationBorderBrush` bevel & `+`-separated chord layout |

---

## Usage Examples

### 1. Theme Initialization & Semantic Colors

```rust
use fluent_ui::{FLUENT_THEME_JSON, FluentColors};
use nsh_core::{geometry::px, prelude::*};

// Validate or load the NSH base token JSON aligned with WinUI 3 desktop defaults.
let _base_tokens = nsh_base::tokens_of(Some(FLUENT_THEME_JSON)).expect("valid fluent theme JSON");

// Consume Light/Dark AdaptiveColor tokens directly in typed NSH views.
let surface = view()
    .bg(FluentColors::layer_default())
    .border(px(1.0))
    .border_color(FluentColors::card_stroke())
    .child(text("Hello, Fluent 2").text_color(FluentColors::text_primary()));
```

### 2. Decoupled `.svg` Icons (`IconSource`)

`fluent-ui` does **not** bundle app-specific icons (only internal WinUI 3 control chrome glyphs live in `primitives::segoe_glyphs`). Applications embed their own standalone `.svg` files with `include_str!` (or supply raw SVG path `d` strings) via [`IconSource`]:

- **Supported SVG elements**: `<path>` (`fill`, `fill-rule="evenodd"|"nonzero"`, `stroke`, `stroke-width`, `stroke-linecap`), `<circle>` (fill and/or stroke), `<line>` (stroke, `stroke-width`, `stroke-linecap`), `<rect>` (`rx`/`ry`, fill and/or stroke), plus `<g>` presentation inheritance.
- **`viewBox` aspect scaling**: `viewBox="minX minY w h"` (or fallback `width`/`height`, default `20×20`) translates by `(-minX, -minY)` and scales height to `size` while computing proportional width `size * (w / h)` (e.g. a `30×20` wide icon at `18px` renders at `27×18`).
- **Zero-dependency static cache**: each `&'static str` SVG or path string is parsed and compiled to Direct2D `Path`s **once** per process lifetime (keyed by `(ptr, len)`).

```rust
use fluent_ui::{IconSource, icon, icon_sized, FluentColors};

const SETTINGS_SVG: &str = include_str!("../assets/icons/settings.svg");

// `&'static str` converts directly into `IconSource::Svg`
let nav_icon = icon(SETTINGS_SVG);
let custom_path = icon_sized(
    IconSource::path_with_viewbox("M1 4H5V16H1Z", 30.0, 20.0),
    18.0,
    FluentColors::text_primary(),
);
```

### 3. SettingsExpander with NumberBox & Action Button

```rust
use fluent_ui::{
    ButtonVariant, FluentColors, IconSource, fluent_button, fluent_number_box,
    settings_expander, settings_expander_row,
};
use nsh_core::{geometry::px, prelude::*};

const MONITOR_SVG: IconSource = IconSource::svg(include_str!("../assets/icons/monitor.svg"));

let brightness = signal(75.0_f64);

let card = settings_expander(
    MONITOR_SVG,
    view()
        .flex_col()
        .child(text("Primary Display").text_color(FluentColors::text_primary()))
        .child(text("Adjust hardware luminance").text_color(FluentColors::text_secondary())),
    fluent_number_box(
        112.0,
        0.0,
        100.0,
        5.0,
        || SharedString::from("Brightness percentage"),
        move || brightness.get(),
        move |v| brightness.set(v.clamp(0.0, 100.0)),
        move || brightness.update(|v| *v = (*v - 5.0).clamp(0.0, 100.0)),
        move || brightness.update(|v| *v = (*v + 5.0).clamp(0.0, 100.0)),
    ),
    false,
    move || {
        settings_expander_row(
            "Reset to default (75%)",
            fluent_button(ButtonVariant::Standard, "Reset", false, move || {
                brightness.set(75.0);
            }),
        )
        .into_element()
    },
);
```

---

## Accessibility & Motion

- **ARIA Roles & States**: Interactive controls expose semantic NSH accessibility roles (`AccessibilityRole::Switch`, `AccessibilityRole::Spinbutton`, `AccessibilityRole::Button`), checked/disabled states, value announcements, and localized accessibility labels.
- **Keyboard Focus Visuals**: Controls share `fluent_ui::primitives::surface::focus_ring`, rendering WinUI 3's two-tone focus indicator (`2px` `FocusStrokeColorOuter` + `1px` `FocusStrokeColorInner` offset) exclusively on `:focus-visible`.
- **Windows Reduce Motion**: Animated components (`ContentDialogHost`, `SettingsExpander`, `ColorPickerDialog`, `PageContainer`, `NavigationView`) observe NSH's `reduce_motion()` signal and snap instantaneously to target states when Windows visual animations are disabled.

---

## Testing & Verification

Run the crate's unit tests (token monotonicity, Windows `AccentPalette` decoding, Direct2D chrome gradients, `SegoeIcons.ttf` & `IconSource` SVG parsing/caching, and component math):

```powershell
cargo test -p fluent-ui --locked
```

Run full workspace linting and tests with warnings denied:

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
```
