//! The appearance tab: the theme and what the title bar shows.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, switch::Switch, v_flex};
use gpui_kit::{prelude::*, *};

use super::{Section, configure, section, setting_row};
use crate::{
    config::Scheme,
    format, motion,
    state::AppState,
    theme::{self, TypeScale as _, color},
};

/// Of the picture of a theme, and the narrowest one gets in its row.
const PICTURE: Pixels = px(74.);
const CARD: Pixels = px(116.);

/// Every theme as a small picture of the app in it: colours are chosen by eye, not by name.
fn themes(cx: &App) -> Div {
    let current = AppState::get(cx).config.theme;
    // The empty ones keep those of the last row as wide as the others.
    let rest = (0..6).map(|_| div().flex_1().min_w(CARD).h_0().into_any_element());
    let cards =
        (Scheme::ALL.into_iter()).map(|scheme| card(scheme, scheme == current).into_any_element());
    h_flex()
        .flex_wrap()
        .items_start()
        .gap_x_3()
        .gap_y_3()
        .p_4()
        .children(cards.chain(rest))
}

fn card(scheme: Scheme, is_current: bool) -> impl IntoElement {
    motion::draw(move |w, cx| {
        w.with_id(format::scheme(scheme), |w| {
            let (pointer, hover, press) = motion::pointer(w, cx);
            let on = motion::value("on", u8::from(is_current) as f32, motion::MEDIUM, w, cx);
            let accent = theme::swatch(scheme).accent;
            let lit = on.max(hover * 0.55);
            motion::track(v_flex().id(format::scheme(scheme)), pointer)
                .flex_1()
                .min_w(CARD)
                .gap_2()
                .cursor_pointer()
                .child(
                    div()
                        // The picture rises, not what the pointer is over, which would leave it.
                        .relative()
                        .top(motion::distance(cx, press * 2. - hover * 2.))
                        .rounded(theme::RADIUS)
                        .border_2()
                        .border_color(accent.opacity(0.12 + 0.75 * lit))
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(0.), accent.opacity(0.28 * lit))
                                .blur_radius(px(16.)),
                        ])
                        .child(picture(scheme)),
                )
                .child(
                    h_flex()
                        .gap_1p5()
                        .px_0p5()
                        .text_step(theme::CAPTION)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(if is_current {
                            theme::STRONG
                        } else {
                            theme::MUTED
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(format::scheme(scheme)),
                        )
                        .when(is_current, |el| {
                            el.child(
                                Icon::new(IconName::CircleCheck)
                                    .size(px(14.))
                                    .text_color(color(theme::ACCENT)),
                            )
                        }),
                )
                .on_click(move |event, window, cx| {
                    if AppState::get(cx).config.theme == scheme {
                        return;
                    }
                    configure(window, cx, |config| config.theme = scheme);
                    theme::transition(scheme, event.position(), window, cx);
                })
        })
    })
}

/// The app in a theme: its bar, a tab in use, covers and the button a page leads with.
fn picture(scheme: Scheme) -> Div {
    let look = theme::swatch(scheme);
    let line = |width: f32, tint: Hsla| div().w(px(width)).h(px(3.)).rounded_full().bg(tint);
    let cover = |tint: Hsla| div().flex_1().h_full().rounded(px(3.)).bg(tint);
    v_flex()
        .h(PICTURE)
        .overflow_hidden()
        .rounded(px(6.))
        .bg(look.page)
        .child(
            h_flex()
                .flex_none()
                .h(px(13.))
                .px_2()
                .gap_1p5()
                .bg(look.sidebar)
                .border_b_1()
                .border_color(look.line)
                .child(line(12., look.accent))
                .child(line(9., look.muted.opacity(0.7)))
                .child(line(9., look.muted.opacity(0.7))),
        )
        .child(
            h_flex()
                .flex_none()
                .px_2()
                .pt_2()
                .justify_between()
                .child(line(34., look.text))
                .child(
                    div()
                        .w(px(22.))
                        .h(px(8.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(look.accent.opacity(0.7))
                        .bg(look.primary.opacity(0.75)),
                ),
        )
        .child(
            h_flex()
                .flex_1()
                .min_h_0()
                .px_2()
                .pt_2()
                .pb_2()
                .gap_1p5()
                .child(cover(look.art))
                .child(cover(look.panel))
                .child(cover(look.art))
                .child(cover(look.panel)),
        )
}

pub(super) fn appearance(cx: &App) -> [Section; 2] {
    let hide_app_name = AppState::get(cx).config.hide_app_name;
    let plain_game_pages = AppState::get(cx).config.plain_game_pages;
    let mode = AppState::get(cx).config.motion;
    let colours = section("Cores")
        .about("O tema muda o aplicativo inteiro.")
        .child(themes(cx))
        .child(setting_row(
            "Cores dinâmicas",
            "A página de um jogo pega um pouco das cores da capa.",
            Switch::new("art-tint")
                .checked(!plain_game_pages)
                .on_click(|checked, window, cx| {
                    let plain = !*checked;
                    configure(window, cx, |config| config.plain_game_pages = plain);
                }),
        ));
    let interface = section("Interface")
        .child(setting_row(
            "Animações",
            "Automático segue o sistema. Reduzido usa transições curtas, sem deslocamento.",
            crate::menu::Dropdown::new(
                "motion-mode",
                move |open| {
                    use crate::widgets::Glassy as _;
                    crate::widgets::Button::new("motion-choice")
                        .glassy_open(open)
                        .label(mode.label())
                        .dropdown_caret(true)
                },
                move |_, _| {
                    use crate::menu::{Menu, MenuItem};
                    use crate::motion::Mode;
                    Mode::ALL.into_iter().fold(Menu::new(), |menu, option| {
                        let icon = match option {
                            Mode::Auto => IconName::Settings,
                            Mode::Full => IconName::Play,
                            Mode::Reduced => IconName::Pause,
                            Mode::Off => IconName::X,
                        };
                        menu.item(
                            MenuItem::new(option.label(), icon)
                                .checked(mode == option)
                                .on_click(move |window, cx| {
                                    configure(window, cx, |config| config.motion = option);
                                    option.apply(cx);
                                }),
                        )
                    })
                },
            )
            .anchor(Anchor::TopRight),
        ))
        .child(setting_row(
            "Nome na barra do topo",
            "Desligado, fica só o logo.",
            Switch::new("app-name")
                .checked(!hide_app_name)
                .on_click(|checked, window, cx| {
                    let hide = !*checked;
                    configure(window, cx, |config| config.hide_app_name = hide);
                }),
        ));
    [colours, interface]
}
