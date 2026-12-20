//! The gallery: every screenshot the user added, of every game, the latest first and by month, as
//! large as the window lets them be. One opens in the viewer, as large as it goes; a game narrows
//! them down to its own.

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{GalleryImage, Screenshot};

use crate::{
    format,
    hint::Hint as _,
    menu::{Dropdown, Menu, MenuItem},
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        gallery::{self, Source},
        tiles::PAGE_PADDING,
    },
    widgets::{self, Button, Glassy as _, empty_state},
};

/// The narrowest a screenshot is on the wall; more fit as the window grows.
const NARROWEST: Pixels = px(260.);
const GAP: Pixels = px(14.);
/// Under each: the game, and when it came.
const CAPTION: Pixels = px(44.);

pub fn render(w: &mut Window, cx: &mut App) -> AnyElement {
    let filter = w.use_keyed_state("gallery-filter", cx, |_, _| None::<i64>);
    let game = *filter.read(cx);
    // A game whose images are all gone shows everything again.
    let game = game
        .filter(|id| (AppState::get(cx).library.gallery.iter()).any(|image| image.game_id == *id));
    let album = gallery::album(game, cx);
    let source = match game {
        Some(id) => Source::Album(id),
        None => Source::Everything,
    };
    let room = w.viewport_size().width - PAGE_PADDING * 2. - theme::SCROLL_GUTTER;
    let columns = ((room + GAP) / (NARROWEST + GAP)).floor().max(1.) as usize;
    let width = ((room - GAP * (columns as f32 - 1.)) / columns as f32).floor();
    let height = (width * 9. / 16.).floor();

    let head = head(album.len(), game, filter, cx);
    if album.is_empty() {
        return v_flex()
            .size_full()
            .child(div().px(PAGE_PADDING).child(head))
            .child(empty_state(
                IconName::Camera,
                "Nenhuma captura ainda",
                "Elas entram pela engrenagem da página de um jogo, ou arrastando imagens até ela.",
            ))
            .into_any_element();
    }

    // The order is that of the viewer, so that a click opens it at the same image.
    let mut months: Vec<(String, Vec<AnyElement>)> = Vec::new();
    for (index, (image, shot)) in album.iter().enumerate() {
        let month = format::month_and_year(image.added_at.with_timezone(&Local).date_naive());
        let card = card(index, image, shot, &source, width, height, cx).into_any_element();
        match months.last_mut() {
            Some((last, cards)) if *last == month => cards.push(card),
            _ => months.push((month, vec![card])),
        }
    }
    let sections = months.into_iter().map(|(month, cards)| {
        let count = cards.len();
        let mut rows = Vec::new();
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let line: Vec<AnyElement> = cards.by_ref().take(columns).collect();
            rows.push(h_flex().gap(GAP).items_start().children(line));
        }
        v_flex()
            .gap_3()
            .child(widgets::group_heading(None, month, count))
            .child(v_flex().gap(GAP).children(rows))
    });
    let scroll = crate::nav::scroll_of(crate::nav::Route::Gallery, cx);
    div()
        .relative()
        .size_full()
        .child(
            v_flex()
                .id("gallery-page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(
                    v_flex()
                        .px(PAGE_PADDING)
                        .pb_8()
                        .gap_6()
                        .child(head)
                        .children(sections),
                ),
        )
        .vertical_scrollbar(&scroll)
        .into_any_element()
}

/// The name of the page, how many images there are and of how many games, and the game to narrow
/// them down to.
fn head(count: usize, game: Option<i64>, filter: Entity<Option<i64>>, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let mut games: Vec<i64> = state
        .library
        .gallery
        .iter()
        .map(|image| image.game_id)
        .collect();
    games.sort_unstable();
    games.dedup();
    let mut named: Vec<(i64, String)> = (games.iter())
        .filter_map(|id| Some((*id, state.game(*id)?.data.title.clone())))
        .collect();
    named.sort_by_key(|(_, title)| format::fold(title));
    let label = game
        .and_then(|id| state.game(id))
        .map_or_else(|| "Todos os jogos".to_owned(), |g| g.data.title.clone());
    let details = match game {
        Some(_) => format::count(count, "captura", "capturas"),
        None => format!(
            "{} de {}",
            format::count(count, "captura", "capturas"),
            format::count(named.len(), "jogo", "jogos")
        ),
    };
    let has_games = !named.is_empty();
    let picker = Dropdown::new(
        "gallery-game",
        move |is_open| {
            Button::new("gallery-game-button")
                .icon(IconName::Gamepad2)
                .label(label.clone())
                .dropdown_caret(true)
                .glassy_open(is_open)
        },
        move |_, _| {
            let pick = |id: Option<i64>| {
                let filter = filter.clone();
                move |_: &mut Window, cx: &mut App| {
                    filter.update(cx, |shown, cx| {
                        *shown = id;
                        cx.notify();
                    })
                }
            };
            let every = MenuItem::new("Todos os jogos", IconName::LayoutGrid)
                .checked(game.is_none())
                .on_click(pick(None));
            let menu = Menu::new().min_w(px(240.)).item(every).separator();
            named.iter().fold(menu, |menu, (id, title)| {
                let game_id = *id;
                menu.item(
                    MenuItem::new(title.clone(), IconName::Gamepad2)
                        .picture(move |cx| widgets::game_icon(game_id, px(16.), cx))
                        .checked(game == Some(game_id))
                        .on_click(pick(Some(game_id))),
                )
            })
        },
    );
    h_flex()
        .pt_6()
        .justify_between()
        .gap_4()
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_step(theme::HEADING)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .child("Galeria"),
                )
                .child(div().text_color(color(theme::MUTED)).child(details)),
        )
        .when(has_games, |el| el.child(picker))
}

/// A screenshot of the wall, over the game it is of and when it came. A click opens the viewer at it.
fn card(
    index: usize,
    image: &GalleryImage,
    shot: &Screenshot,
    source: &Source,
    width: Pixels,
    height: Pixels,
    cx: &mut App,
) -> Div {
    let state = AppState::get(cx);
    let game = image.game_id;
    let title = (state.game(game))
        .map(|game| game.data.title.clone())
        .unwrap_or_default();
    let added = image.added_at.with_timezone(&Local);
    let note = image.note.clone();
    let id = image.id as u64;
    let source = source.clone();
    let icon = widgets::game_icon(game, px(16.), cx);
    v_flex()
        .flex_none()
        .w(width)
        .gap(px(6.))
        .child(
            gallery::thumb(("gallery-shot", id), shot, width, height, cx)
                .rounded(theme::RADIUS)
                .hover(|this| this.opacity(0.9))
                .on_click(move |_, window, cx| {
                    gallery::open_viewer(source.clone(), index, window, cx);
                })
                .when(!note.is_empty(), |this| {
                    this.child(
                        h_flex()
                            .id(("gallery-note", id))
                            .absolute()
                            .left_2()
                            .bottom_2()
                            .size_6()
                            .justify_center()
                            .rounded_full()
                            .bg(color(theme::BACKGROUND).opacity(0.7))
                            .text_color(color(theme::STRONG))
                            .hint(note)
                            .child(Icon::new(IconName::StickyNote).size_3p5()),
                    )
                }),
        )
        .child(
            v_flex()
                .h(CAPTION)
                .min_w_0()
                .child(
                    h_flex()
                        .id(("gallery-game-of", id))
                        .h(px(22.))
                        .gap_1p5()
                        .min_w_0()
                        .text_step(theme::BODY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::TEXT))
                        .cursor_pointer()
                        .hover(|this| this.text_color(color(theme::STRONG)))
                        .on_click(move |_, _, cx| AppState::open_game(game, cx))
                        .child(icon)
                        .child(div().min_w_0().truncate().child(title)),
                )
                .child(
                    div()
                        .h(px(20.))
                        .truncate()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(format!(
                            "{} às {}",
                            added.format("%d/%m/%Y"),
                            added.format("%H:%M")
                        )),
                ),
        )
}
