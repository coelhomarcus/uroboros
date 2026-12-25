//! The bar at the left of the settings: their tabs. Every other page has the whole window.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};

use crate::{
    state::{AppState, SettingsTab},
    theme::{self, TypeScale as _, color},
    widgets::{chosen, sheen},
};

const WIDTH: Pixels = px(256.);

pub fn settings(cx: &App) -> Div {
    let state = AppState::get(cx);
    let current = state.settings_tab;
    let hidden = (state.library.platform_games.iter())
        .filter(|game| game.hidden)
        .count();
    // A refused sign-in, or a service that failed the last time it was asked.
    let expired = state.integrations.playstation_expired
        || state.health.iter().any(|health| health.is_failing());
    let tabs = [
        (SettingsTab::Profile, IconName::CircleUser, "Perfil", false),
        (SettingsTab::General, IconName::Settings, "Geral", false),
        (
            SettingsTab::Catalogue,
            IconName::LibraryBig,
            "Catálogo",
            false,
        ),
        (
            SettingsTab::Appearance,
            IconName::Palette,
            "Aparência",
            false,
        ),
        (
            SettingsTab::Integrations,
            IconName::Plug,
            "Integrações",
            expired,
        ),
        (
            SettingsTab::Hidden,
            IconName::EyeOff,
            "Ocultos das contas",
            false,
        ),
        (SettingsTab::Backup, IconName::Archive, "Backup", false),
    ];
    let lines = tabs.map(|(tab, icon, label, needs_attention)| {
        let active = tab == current;
        let tint = if active { theme::ACCENT } else { theme::MUTED };
        row(label, active)
            .child(Icon::new(icon).size_5().text_color(color(tint)))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .on_click(move |_, _, cx| AppState::open_settings(tab, cx))
            .when(needs_attention, |this| this.child(warning()))
            .when(tab == SettingsTab::Hidden, |this| this.child(count(hidden)))
    });
    div()
        .flex_none()
        .w(WIDTH)
        .h_full()
        .border_r_1()
        .border_color(color(theme::BORDER))
        .bg(color(theme::SIDEBAR))
        .child(
            // A small window has no room for everything, so the bar scrolls.
            v_flex()
                .id("settings-sidebar")
                .size_full()
                .min_h_0()
                .overflow_y_scroll()
                .p_3()
                .gap_0p5()
                .children(lines),
        )
}

/// A line that takes a click. Few, and read one by one, so they are larger than those of a list. The
/// one in use is lit whole, with its icon in the colour of the theme.
fn row(id: &'static str, active: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(px(42.))
        .px_3()
        .gap_3()
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .text_step(theme::LEAD)
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(if active { theme::STRONG } else { theme::TEXT }))
        .relative()
        .child(crate::motion::draw(move |w, cx| {
            let t = crate::motion::value(
                "selected",
                u8::from(active) as f32,
                crate::motion::NORMAL,
                w,
                cx,
            );
            div()
                .absolute()
                .inset_0()
                .rounded(theme::RADIUS)
                .bg(chosen())
                .opacity(t)
        }))
        // Set even when it changes nothing, or GPUI misses the pointer leaving the active one.
        .hover(|this| {
            if active {
                return this;
            }
            this.bg(sheen()).text_color(color(theme::STRONG))
        })
}

/// Nothing to count is nothing to say.
fn count(number: usize) -> Div {
    div()
        .flex_none()
        .text_step(theme::LABEL)
        .text_color(color(theme::MUTED))
        .when(number > 0, |this| {
            this.child(crate::motion::counter(number.to_string()))
        })
}

fn warning() -> Icon {
    Icon::new(IconName::TriangleAlert)
        .size_4()
        .flex_none()
        .text_color(color(theme::GOLD))
}
