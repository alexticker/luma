//! Official Microsoft WinUI 3 / Fluent Design 2 controls built purely on NSH typed styles,
//! [`crate::tokens`], and [`crate::primitives`].

pub mod button;
pub mod color_picker;
pub mod combo_box;
pub mod dialog;
pub mod info_bar;
pub mod keycap;
pub mod navigation;
pub mod number_box;
pub mod segmented;
pub mod settings;
pub mod slider;
pub mod text_box;
pub mod toggle_switch;

pub use button::{
    ButtonVariant, accent_button, destructive_button, fluent_button, fluent_button_stretch,
    fluent_icon_button, fluent_toggle_button, fluent_tooltip, subtle_button,
};
pub use color_picker::{ColorPickerLabels, color_picker_dialog};
pub use combo_box::{ComboBoxOption, combo_box, combo_box_sized};
pub use dialog::{content_dialog, content_dialog_host};
pub use info_bar::{InfoSeverity, info_bar};
pub use keycap::{keycap, shortcut_keys};
pub use navigation::{
    NavItemSpec, content_surface, navigation_pane, page_container, title_bar, title_bar_with_icon,
};
pub use number_box::fluent_number_box;
pub use segmented::{segmented, segmented_compact, segmented_reactive};
pub use settings::{
    divider, section_header, settings_card, settings_card_standalone, settings_card_with_body,
    settings_expander, settings_expander_row, settings_group, settings_stack, settings_sub_row,
};
pub use slider::fluent_slider;
pub use text_box::{SubmitHandler, fluent_text_box};
pub use toggle_switch::toggle_switch;
