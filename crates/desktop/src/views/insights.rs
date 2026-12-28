//! The personal page: who the user is and what they play, watch and read, from the live catalogue.
//!
//! It is laid on three columns at every width the window allows, and each card takes one or two of
//! them, so that cards of a row line up and none stretches across the page alone.
mod awaited;
mod charts;
mod current;
mod friends;
mod genres;
mod screenshots;
mod showcase;
mod stats;
mod year;
use chrono::{Datelike as _, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};

use crate::{
    format, motion,
    nav::Group,
    profile,
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::tiles::PAGE_PADDING,
    widgets::{self, Button, Glassy as _, panel, section_title},
};
use stats::Stats;
use std::rc::Rc;
use uroboros_shared::{Anime, Comic, Film, Manga, MediaKind, Series};

fn detail(s: impl Into<SharedString>) -> Div {
    div()
        .text_step(theme::CAPTION)
        .text_color(color(theme::MUTED))
        .child(s.into())
}

const GUTTER: Pixels = px(16.);
/// Wider than this the columns stop growing and the page is centred: a card of a third of a wide
/// screen would only spread its few lines out.
const MAX_WIDTH: Pixels = px(1600.);
/// Of every card of the year, so that the rows line up whatever each one holds.
const CARD: Pixels = px(204.);
/// Of the tabs that choose whose year is told in detail: one of them and the line under it.
const TABS: Pixels = px(41.);

#[derive(Clone, Copy)]
struct Grid {
    column: Pixels,
}

impl Grid {
    fn new(w: &Window) -> Self {
        let width = (w.viewport_size().width - PAGE_PADDING * 2.).min(MAX_WIDTH);
        Self {
            column: (width - GUTTER * 2.) / 3.,
        }
    }

    /// The width of a card over `n` columns, the gutters between them included.
    fn span(self, n: u8) -> Pixels {
        self.column * f32::from(n) + GUTTER * f32::from(n.saturating_sub(1))
    }

    /// Of two that share the row.
    fn half(self) -> Pixels {
        (self.span(3) - GUTTER) / 2.
    }
}

fn row(cards: impl IntoIterator<Item = impl IntoElement>) -> Div {
    h_flex()
        .flex_none()
        .items_start()
        .gap(GUTTER)
        .children(cards)
}

/// A card of the profile: tighter than a panel elsewhere, since three sit side by side.
fn card(width: Pixels, height: Pixels) -> Div {
    panel().flex_none().w(width).h(height).p_4().gap_3()
}

/// What sets a part of the page apart from the one above it: its title over a rule.
fn divider(title: &'static str) -> Div {
    h_flex()
        .gap_3()
        .mt_3()
        .child(section_title(title))
        .child(div().flex_1().h(theme::HAIRLINE).bg(color(theme::BORDER)))
}

/// The page laid out, centred in the window, around what it holds.
fn page(grid: Grid) -> Div {
    v_flex().w(grid.span(3)).flex_none().py_6().gap(GUTTER)
}

fn centred(page: Div) -> Div {
    v_flex()
        .w_full()
        .items_center()
        .px(PAGE_PADDING)
        .child(page)
}

pub fn loading(w: &mut Window, cx: &mut App) -> Div {
    let me = profile::current(&AppState::get(cx).config);
    let grid = Grid::new(w);
    let block = |width: Pixels, height: Pixels| {
        widgets::placeholder()
            .flex_none()
            .rounded(theme::RADIUS_XL)
            .w(width)
            .h(height)
    };
    let cards = |widths: &[Pixels]| row(widths.iter().map(|&width| block(width, CARD)));
    let half = || block(grid.half(), super::up_next::SECTION_HEIGHT);
    centred(
        page(grid)
            .child(showcase::header(&me, None, cx))
            .when(super::friends::any_account(AppState::get(cx)), |el| {
                el.child(block(grid.span(3), friends::SECTION_HEIGHT))
            })
            .child(block(grid.span(3), super::up_next::SECTION_HEIGHT))
            .child(row([half(), half()]))
            .child(row([half(), half()]))
            .child(block(grid.span(3), super::up_next::SECTION_HEIGHT))
            .child(block(grid.span(3), super::up_next::SECTION_HEIGHT))
            .child(block(grid.span(3), screenshots::SECTION_HEIGHT))
            .child(divider("Meu ano"))
            .child(cards(&[grid.span(3)]))
            .child(block(grid.span(3), TABS))
            .child(cards(&[grid.span(1), grid.span(1), grid.span(1)]))
            .child(cards(&[grid.span(1), grid.span(1), grid.span(1)])),
    )
}

/// The years that have something to show: from the first one anything was finished in to this one,
/// or a later one something was dated in.
fn years(library: &uroboros_shared::Library, today: i32) -> std::ops::RangeInclusive<i32> {
    let played = (library.finished.iter()).filter_map(|entry| entry.data.finished_on);
    let watched = (library.watched.iter()).filter_map(|entry| entry.data.finished_on);
    let read = (library.read.iter()).filter_map(|entry| entry.data.finished_on);
    let comics = (library.comic_reads.iter()).filter_map(|entry| entry.data.finished_on);
    let films = (library.film_watches.iter()).filter_map(|entry| entry.data.finished_on);
    let series = (library.series_watches.iter()).filter_map(|entry| entry.data.finished_on);
    let dated = played
        .chain(watched)
        .chain(read)
        .chain(comics)
        .chain(films)
        .chain(series);
    let (first, last) = dated.fold((today, today), |(first, last), date| {
        (first.min(date.year()), last.max(date.year()))
    });
    first..=last
}

fn year_selector(selected: Entity<i32>, year: i32, years: std::ops::RangeInclusive<i32>) -> Div {
    let arrow = |step: i32, icon, label: &'static str| {
        let selected = selected.clone();
        widgets::icon_only(Button::new(label).glassy(), icon, 28.)
            .tooltip(label)
            .disabled(!years.contains(&(year + step)))
            .on_click(move |_, _, cx| {
                selected.update(cx, |y, cx| {
                    *y = year + step;
                    cx.notify()
                })
            })
    };
    h_flex()
        .gap_2()
        .child(arrow(-1, IconName::ChevronLeft, "Ano anterior"))
        .child(
            div()
                .id("year-value")
                .w(px(52.))
                .text_center()
                .text_step(theme::LEAD)
                .font_weight(FontWeight::SEMIBOLD)
                .child(motion::counter(year.to_string())),
        )
        .child(arrow(1, IconName::ChevronRight, "Próximo ano"))
}

/// Whose year the cards under it tell, with how many were finished in it.
fn year_tabs(shown: Entity<Group>, current: Group, stats: &Stats) -> Div {
    let tabs = Group::ALL.map(|group| {
        let shown = shown.clone();
        widgets::tab(
            ("stats-of", group as usize),
            Some(Icon::new(group.icon())),
            group.label(),
            Some(stats.year(group).total().to_string()),
            group == current,
        )
        .on_click(move |_, _, cx| {
            shown.update(cx, |shown, cx| {
                *shown = group;
                cx.notify();
            })
        })
    });
    let active = Group::ALL.iter().position(|group| *group == current);
    widgets::tab_bar(active, tabs).h(TABS)
}

/// The two rows that tell the year of one kind.
fn year_cards(group: Group, s: &Stats, grid: Grid, cx: &App) -> [Div; 2] {
    let one = grid.span(1);
    let told = s.year(group);
    let kind = match group {
        Group::Games => {
            return [
                row([
                    charts::ratings(told, one),
                    genres::genres(group, told, one),
                    charts::backlog(s, one),
                ]),
                row([
                    charts::kinds(group, told, one),
                    charts::makers(group, told, one),
                    charts::completion(s, one),
                ]),
            ];
        }
        Group::Comics => {
            // Comic Vine tells no genres: how much was read takes the room of them.
            return [
                row([
                    charts::ratings(told, one),
                    charts::kinds(group, told, one),
                    charts::wanted(group, &s.issues, one),
                ]),
                row([
                    charts::makers(group, told, one),
                    charts::amount(group, &s.issues, told, grid.span(2), cx),
                ]),
            ];
        }
        Group::Anime => MediaKind::Anime,
        Group::Manga => MediaKind::Manga,
        Group::Films => MediaKind::Film,
        Group::Series => MediaKind::Series,
    };
    let counted = s.counted(kind);
    [
        row([
            charts::ratings(told, one),
            genres::genres(group, told, one),
            charts::wanted(group, counted, one),
        ]),
        row([
            charts::kinds(group, told, one),
            charts::makers(group, told, one),
            charts::amount(group, counted, told, one, cx),
        ]),
    ]
}

pub fn render(w: &mut Window, cx: &mut App) -> AnyElement {
    let today = Local::now().year();
    let selected = w.use_keyed_state("stats-year", cx, |_, _| today);
    let state = AppState::get(cx);
    let years = years(&state.library, today);
    // A year whose playthroughs were all taken away is out of reach: the nearest one is shown.
    let year = (*selected.read(cx)).clamp(*years.start(), *years.end());
    let me = profile::current(&state.config);
    // Do not rescan the library on every frame of an animation.
    let revision = state.revision;
    let key = SharedString::from(format!("annual-{revision}-{year}"));
    let stats = w.use_keyed_state(key, cx, |_, cx| {
        Rc::new(Stats::new(&AppState::get(cx).library, year))
    });
    let s = stats.read(cx).clone();
    let grid = Grid::new(w);
    let (half, third) = (grid.half(), grid.span(1));
    let shown = w.use_keyed_state("stats-of", cx, |_, _| Group::Games);
    let group = *shown.read(cx);
    let told = s.year(group);
    let body = page(grid)
        .child(showcase::header(&me, Some(&s), cx))
        .children(friends::section(cx).map(|section| section.w(grid.span(3))))
        .child(showcase::now_playing(&s, cx).w(grid.span(3)))
        .child(row([
            current::going_on::<Anime>(&s, cx).w(third),
            current::going_on::<Film>(&s, cx).w(third),
            current::going_on::<Series>(&s, cx).w(third),
        ]))
        .child(row([
            current::going_on::<Manga>(&s, cx).w(half),
            current::going_on::<Comic>(&s, cx).w(half),
        ]))
        .child(super::up_next::section(cx).w(grid.span(3)))
        .child(awaited::section(cx).w(grid.span(3)))
        .child(screenshots::section(cx))
        .child(divider("Meu ano").child(year_selector(selected, year, years)))
        .child(row([charts::monthly(&s, grid.span(3))]))
        .child(year_tabs(shown, group, &s))
        .children(year_cards(group, &s, grid, cx))
        .when(told.undated > 0, |el| {
            el.child(detail(format!(
                "Fora das estatísticas anuais · {} sem data de conclusão",
                format::count(told.undated, "registro", "registros")
            )))
        });
    let scroll = crate::nav::scroll_of(crate::nav::Route::Profile, cx);
    div()
        .relative()
        .size_full()
        .child(
            v_flex()
                .id("profile-page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(centred(body)),
        )
        .vertical_scrollbar(&scroll)
        .into_any_element()
}
