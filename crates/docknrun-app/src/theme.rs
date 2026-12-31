use docknrun_core::models::ThemePreference;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Window, hsla, px};

/// Applies the BDIP-inspired sky/ocean blue accent and crisp modern corner radii
/// on top of GPUI Kit's Light or Dark theme.
pub fn apply_bdip_theme(pref: ThemePreference, window: Option<&mut Window>, cx: &mut App) {
    let mode = match pref {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
    };
    Theme::change(mode, window, cx);

    Theme::update(cx, |theme| {
        theme.radius = px(8.);
        theme.radius_lg = px(12.);

        match pref {
            ThemePreference::Light => {
                // Mirrors BDIP's oklch(0.5 0.134 242.749) ocean-sky primary
                let primary = hsla(201. / 360., 0.88, 0.40, 1.0);
                let primary_hover = hsla(201. / 360., 0.88, 0.34, 1.0);
                let primary_active = hsla(201. / 360., 0.88, 0.29, 1.0);
                let primary_fg = hsla(204. / 360., 0.90, 0.98, 1.0);

                theme.colors.primary = primary;
                theme.colors.primary_hover = primary_hover;
                theme.colors.primary_active = primary_active;
                theme.colors.primary_foreground = primary_fg;
                theme.colors.button_primary = primary;
                theme.colors.button_primary_hover = primary_hover;
                theme.colors.button_primary_active = primary_active;
                theme.colors.button_primary_foreground = primary_fg;
                theme.colors.sidebar_primary = primary;
                theme.colors.sidebar_primary_foreground = primary_fg;
                theme.colors.ring = hsla(201. / 360., 0.80, 0.50, 0.65);
                theme.colors.link = primary;
                theme.colors.link_hover = primary_hover;
            }
            ThemePreference::Dark => {
                // Crisp sky accent that pops cleanly on dark neutral surfaces
                let primary = hsla(199. / 360., 0.82, 0.48, 1.0);
                let primary_hover = hsla(199. / 360., 0.84, 0.54, 1.0);
                let primary_active = hsla(199. / 360., 0.82, 0.42, 1.0);
                let primary_fg = hsla(204. / 360., 0.90, 0.98, 1.0);

                theme.colors.primary = primary;
                theme.colors.primary_hover = primary_hover;
                theme.colors.primary_active = primary_active;
                theme.colors.primary_foreground = primary_fg;
                theme.colors.button_primary = primary;
                theme.colors.button_primary_hover = primary_hover;
                theme.colors.button_primary_active = primary_active;
                theme.colors.button_primary_foreground = primary_fg;
                theme.colors.sidebar_primary = hsla(199. / 360., 0.85, 0.58, 1.0);
                theme.colors.sidebar_primary_foreground = hsla(204. / 360., 0.70, 0.14, 1.0);
                theme.colors.ring = hsla(199. / 360., 0.80, 0.55, 0.65);
                theme.colors.link = hsla(199. / 360., 0.86, 0.64, 1.0);
                theme.colors.link_hover = hsla(199. / 360., 0.90, 0.74, 1.0);
            }
        }
    });
}
