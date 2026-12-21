//! What is over the covers of a [`tiles::wall`]: its tabs, what the page leads with, and what
//! narrows them down. The same in the diary, the wishes and the anime, so that going from one to
//! another moves nothing.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{prelude::*, *};

use crate::{
    theme::{self, color},
    views::tiles::{self, PAGE_PADDING},
    widgets::{Shape, placeholder},
};

// The list of covers has to know these heights before anything is drawn.
/// Over the tabs, which follow the title bar as the second line of its navigation. A tab is taller
/// than its name, so the name stands as far from the bar as the filters stand from the tabs.
const PADDING: Pixels = px(12.);
const TABS: Pixels = px(40.);
pub const FILTERS_GAP: Pixels = px(16.);
pub const FILTERS: Pixels = px(32.);
/// Between the head and the covers.
pub const END: Pixels = px(20.);

/// With the filters on this many lines.
pub fn height(filter_lines: usize) -> Pixels {
    PADDING + TABS + (FILTERS_GAP + FILTERS) * filter_lines as f32
}

/// The tabs, with what the page leads with at their right, and what narrows them down under them.
/// Who the page is of and what it adds up to are on the profile, not here.
pub fn layout(tabs: Div, aside: Option<AnyElement>, filters: Div) -> AnyElement {
    v_flex()
        .pt(PADDING)
        .child(
            h_flex()
                .h(TABS)
                .child(tabs.flex_1().min_w_0().overflow_hidden())
                // On the line of the tabs, which runs under it too.
                .children(aside.map(|aside| {
                    h_flex()
                        .flex_none()
                        .h_full()
                        .pl_4()
                        .border_b_1()
                        .border_color(color(theme::BORDER))
                        .child(aside)
                })),
        )
        .child(filters.mt(FILTERS_GAP))
        .into_any_element()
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
    v_flex()
        .size_full()
        .overflow_hidden()
        .px(PAGE_PADDING)
        .pt(PADDING)
        .child(
            h_flex()
                .flex_none()
                .h(TABS)
                .gap_6()
                .border_b_1()
                .border_color(color(theme::BORDER))
                .children(tabs),
        )
        .child(
            h_flex()
                .flex_none()
                .mt(FILTERS_GAP)
                .mb(END)
                .h(FILTERS)
                .child(placeholder().w(px(230.)).h(FILTERS)),
        )
        .child(tiles::waiting_wall(shape, window))
}
