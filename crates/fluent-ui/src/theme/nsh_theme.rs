//! Minimal NSH base theme override JSON aligned to official WinUI 3 tokens.
//!
//! Controls inside `fluent-ui` style themselves purely through typed [`nsh_core::element::Style`]
//! and [`crate::theme::FluentColors`]; this JSON keeps NSH's host default text/caret/selection
//! colors synchronized with WinUI 3.

pub const FLUENT_THEME_JSON: &str = r##"{
  "cssVars": {
    "theme": {
      "radius": "0.25rem"
    },
    "light": {
      "background": "#f3f3f3",
      "foreground": "#1b1b1b",
      "card": "#fbfbfb",
      "card-foreground": "#1b1b1b",
      "popover": "#f9f9f9",
      "popover-foreground": "#1b1b1b",
      "primary": "#005fb8",
      "primary-foreground": "#ffffff",
      "secondary": "#f6f6f6",
      "secondary-foreground": "#1b1b1b",
      "muted": "#eeeeee",
      "muted-foreground": "#616161",
      "accent": "#eaeaea",
      "accent-foreground": "#1b1b1b",
      "destructive": "#c42b1c",
      "destructive-foreground": "#ffffff",
      "border": "#e5e5e5",
      "input": "#d1d1d1",
      "ring": "#005fb8",
      "sidebar": "#f3f3f3",
      "sidebar-foreground": "#1b1b1b",
      "sidebar-primary": "#005fb8",
      "sidebar-primary-foreground": "#ffffff",
      "sidebar-accent": "#eaeaea",
      "sidebar-accent-foreground": "#1b1b1b",
      "sidebar-border": "#e5e5e5",
      "sidebar-ring": "#005fb8"
    },
    "dark": {
      "background": "#202020",
      "foreground": "#ffffff",
      "card": "#2b2b2b",
      "card-foreground": "#ffffff",
      "popover": "#2c2c2c",
      "popover-foreground": "#ffffff",
      "primary": "#60cdff",
      "primary-foreground": "#000000",
      "secondary": "#2d2d2d",
      "secondary-foreground": "#ffffff",
      "muted": "#292929",
      "muted-foreground": "#c5c5c5",
      "accent": "#323232",
      "accent-foreground": "#ffffff",
      "destructive": "#ff99a4",
      "destructive-foreground": "#000000",
      "border": "#383838",
      "input": "#464646",
      "ring": "#60cdff",
      "sidebar": "#202020",
      "sidebar-foreground": "#ffffff",
      "sidebar-primary": "#60cdff",
      "sidebar-primary-foreground": "#000000",
      "sidebar-accent": "#2d2d2d",
      "sidebar-accent-foreground": "#ffffff",
      "sidebar-border": "#383838",
      "sidebar-ring": "#60cdff"
    }
  }
}"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluent_theme_json_parses_cleanly() {
        let tokens = nsh_base::tokens_of(Some(FLUENT_THEME_JSON))
            .expect("FLUENT_THEME_JSON must parse cleanly");
        assert!(tokens.color("primary").is_some());
        assert!(tokens.color("background").is_some());
        assert!(tokens.color("card").is_some());
        assert!(tokens.color("destructive").is_some());
    }
}
