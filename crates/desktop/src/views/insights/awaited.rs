//! "Mais aguardados": the wishes that come out next, the soonest first, each with the days left. They
//! are the wishes as they are, not a list of their own: one leaves when it comes out or is no longer
//! wished for.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};

use crate::{
    format,
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        tiles::Opens,
        up_next::{COVER, GAP, ROW},
        wishlist::{today, upcoming, wishes},
    },
    widgets::{self, frosted, panel, section_title},
};

/// Covers in the row: past these, the dates are far enough to look up in "Lançamentos".
const SHOWN: usize = 12;

pub fn section(cx: &mut App) -> Div {
    let today = today();
    let state = AppState::get(cx);
    let wishes = wishes(&state.library);
    let coming: Vec<_> = (upcoming(wishes.iter(), today).into_iter())
        .filter(|(_, release)| release.date.is_some())
        .take(SHOWN)
        .map(|(wish, release)| {
            let (url, explicit) = wish.cover();
            (
                wish.title().to_owned(),
                url.map(str::to_owned),
                explicit,
                format::until(release, today),
                Opens::wish(wish),
            )
        })
        .collect();
    let body = if coming.is_empty() {
        v_flex()
            .h(ROW)
            .justify_center()
            .items_center()
            .gap_2()
            .child(
                Icon::new(IconName::CalendarClock)
                    .size(px(30.))
                    .text_color(color(theme::ACCENT)),
            )
            .child(widgets::block_title("Nenhum lançamento à vista"))
            .child(
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child("Os desejos com data de lançamento aparecem aqui."),
            )
            .into_any_element()
    } else {
        let covers = coming
            .into_iter()
            .enumerate()
            .map(|(i, (title, url, explicit, until, opens))| {
                awaited(i, &title, url.as_deref(), explicit, until, opens, cx)
            })
            .collect::<Vec<_>>();
        div()
            .id("awaited-row")
            .overflow_x_scroll()
            .child(h_flex().h(ROW).gap(GAP).children(covers))
            .into_any_element()
    };
    panel()
        .flex_none()
        .p_4()
        .gap_3()
        .child(
            h_flex()
                .gap_2()
                .h(theme::CONTROL_HEIGHT)
                .child(
                    Icon::new(IconName::CalendarClock)
                        .size(px(17.))
                        .text_color(color(theme::ACCENT)),
                )
                .child(section_title("Mais aguardados")),
        )
        .child(body)
}

/// One cover, with how long is left over its foot.
fn awaited(
    index: usize,
    title: &str,
    url: Option<&str>,
    explicit: bool,
    until: String,
    opens: Opens,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let badge = frosted(
        h_flex()
            .absolute()
            .bottom_1p5()
            .left_1p5()
            .right_1p5()
            .h(px(22.))
            .px_1p5()
            .justify_center()
            .rounded_full(),
    )
    .text_step(theme::LABEL)
    .font_weight(FontWeight::BOLD)
    .text_color(color(theme::STRONG))
    .child(div().truncate().child(until));
    div()
        .id(("awaited", index))
        .relative()
        .flex_none()
        .w(COVER)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .child(widgets::cover_image(title, url, explicit, COVER, cx))
        .child(badge)
        .on_click(move |_, window, cx| opens.open(window, cx))
}
