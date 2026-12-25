//! What is over the covers of a [`tiles::wall`]: its tabs, what the page leads with, and what
//! narrows them down. The same in the diary, the wishes and the anime, so that going from one to
//! another moves nothing.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{prelude::*, *};

use crate::{
    theme::{self, color},
    views::tiles::{self, PAGE_PADDING},
    widgets::{Shape, controls::TAB_INSET, placeholder},
};

// The list of covers has to know these heights before anything is drawn.
/// The band of the tabs: as tall as the title bar, which it goes on from as the second line of the
/// navigation.
const TABS: Pixels = px(40.);
pub const FILTERS_GAP: Pixels = px(20.);
pub const FILTERS: Pixels = px(32.);
/// Between the head and the covers.
pub const END: Pixels = px(20.);

/// With the filters on this many lines.
pub fn height(filter_lines: usize) -> Pixels {
    TABS + (FILTERS_GAP + FILTERS) * filter_lines as f32
}

/// The tabs, with what the page leads with at their right, and what narrows them down under them.
/// Who the page is of and what it adds up to are on the profile, not here.
pub fn layout(tabs: Div, aside: Option<AnyElement>, filters: Div) -> AnyElement {
    v_flex()
        .child(band(tabs, aside).mx(-PAGE_PADDING))
        .child(filters.mt(FILTERS_GAP))
        .into_any_element()
}

/// The band goes from one side of the window to the other, in the colour of the title bar, and the
/// name of the first tab stands over the edge of the first cover.
fn band(tabs: Div, aside: Option<AnyElement>) -> Div {
    h_flex()
        .relative()
        .flex_none()
        .h(TABS)
        .pl(PAGE_PADDING - TAB_INSET)
        .pr(PAGE_PADDING)
        .bg(color(theme::SIDEBAR))
        // Under the tabs, so that the chosen one is underlined over it.
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(theme::HAIRLINE)
                .bg(color(theme::BORDER)),
        )
        .child(
            tabs.flex_1()
                .min_w_0()
                .overflow_hidden()
                .border_color(transparent_black()),
        )
        .children(aside.map(|aside| h_flex().flex_none().h_full().pl_4().child(aside)))
}

/// The filters on the left, and the order and the layout on the right.
pub fn filters(left: Div, right: Div) -> Div {
    h_flex()
        .h(FILTERS)
        .justify_between()
        .child(left)
        .child(right)
}

/// The page while the catalogue loads: blocks at the sizes of what comes.
pub fn skeleton(shape: Shape, window: &Window) -> Div {
    let tabs = (0..3).map(|_| placeholder().w(px(84.)).h(px(16.)));
    let tabs = h_flex().h_full().pl(TAB_INSET).gap_6().children(tabs);
    v_flex()
        .size_full()
        .overflow_hidden()
        .child(band(tabs, None))
        .child(
            v_flex()
                .px(PAGE_PADDING)
                .child(
                    h_flex()
                        .flex_none()
                        .mt(FILTERS_GAP)
                        .mb(END)
                        .h(FILTERS)
                        .child(placeholder().w(px(230.)).h(FILTERS)),
                )
                .child(tiles::waiting_wall(shape, window)),
        )
}
