//! The page of an anime, laid out as that of a game: the banner with its name over it, where it stands
//! and how far the user is beside it, and two columns under them, what is read on the left and what
//! it is on the right.

use std::sync::Arc;

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Selectable as _, h_flex, scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, AnimeStatus, WatchEntry};

use crate::{
    format,
    images::{Cache, ImageSize, Picture},
    menu::{Dropdown, Menu, MenuItem},
    shell::game_page_width,
    state::{AppState, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        anime::{self, status_icon, status_menu},
        game_page::banner,
        mal, manage,
        tiles::PAGE_PADDING,
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, action_button, aspect_ratio, block_title, empty_state, fact_card,
        icon_only, no_art, panel, placeholder, section_title, stars, tag,
    },
};

/// From this width of the page on, what the anime is gets a column of its own.
const WIDE_PAGE: Pixels = px(860.);
/// Past this the lines of text are too long to follow. Only the banner goes on to the edges.
const MAX_PAGE: Pixels = px(1560.);
const COLUMN_GAP: Pixels = px(32.);
const SECTION_GAP: Pixels = px(32.);
/// Of the line with the action of the page, under the banner.
const BAR: Pixels = px(84.);
/// Of the side of the buttons that count episodes.
const STEP_BUTTON: f32 = 28.;

/// The widths of the page, worked out from that of the window.
#[derive(Clone, Copy)]
struct Room {
    page: Pixels,
    text: Pixels,
    side: Pixels,
    is_wide: bool,
}

impl Room {
    fn of(window: &Window, cx: &App) -> Self {
        let page = game_page_width(window, cx).min(MAX_PAGE);
        let inner = page - PAGE_PADDING * 2.;
        let is_wide = page >= WIDE_PAGE;
        let side = match is_wide {
            true => (inner * 0.3).clamp(px(280.), px(400.)).round(),
            false => inner,
        };
        let text = match is_wide {
            true => inner - side - COLUMN_GAP,
            false => inner,
        };
        Self {
            page,
            text,
            side,
            is_wide,
        }
    }

    fn centered(self) -> Div {
        div()
            .relative()
            .flex_none()
            .w(self.page)
            .mx_auto()
            .px(PAGE_PADDING)
    }
}

pub fn render(id: i64, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(anime) = AppState::get(cx).anime(id).cloned() else {
        return empty_state(
            IconName::Tv,
            "Anime não encontrado",
            "Ele pode ter saído do catálogo.",
        )
        .into_any_element();
    };
    let watches: Vec<WatchEntry> = AppState::get(cx).watches_of(id).cloned().collect();
    let room = Room::of(window, cx);
    let scroll = window.use_keyed_state(
        SharedString::from(format!("anime-scroll-{id}")),
        cx,
        |_, _| ScrollHandle::default(),
    );
    let scroll = scroll.read(cx).clone();

    let bar = h_flex()
        .size_full()
        .gap_6()
        .child(action(&anime, &watches))
        .child(progress(&anime))
        .child(div().flex_1())
        .child(gear(&anime));
    let about = v_flex()
        .w(room.text)
        .child(synopsis(&anime))
        .child(history(&anime, &watches))
        .children((!anime.data.notes.trim().is_empty()).then(|| notes(&anime)));
    let side = v_flex()
        .flex_none()
        .w(room.side)
        .gap_4()
        .child(facts(&anime))
        .children(mal::card(false, anime.data.mal_id, cx));
    let columns = if room.is_wide {
        h_flex()
            .items_start()
            .gap(COLUMN_GAP)
            .child(about)
            .child(side)
    } else {
        v_flex().child(about).child(side)
    };
    div()
        .relative()
        .size_full()
        .child(
            div()
                .id(SharedString::from(format!("anime-page-{id}")))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(
                    v_flex()
                        .child(hero(&anime, room, window, cx))
                        .child(room.centered().h(BAR).child(bar))
                        .child(room.centered().py_4().pb_16().child(columns)),
                ),
        )
        .vertical_scrollbar(&scroll)
        .into_any_element()
}

enum Backdrop {
    Loading,
    Image(Arc<RenderImage>),
    None,
}

/// The banner of AniList, else the cover blurred into colour: even an explicit cover the user keeps
/// hidden is only colour then.
fn backdrop(anime: &Anime, cx: &mut App) -> Backdrop {
    let data = &anime.data;
    if let Some(url) = data.banner_url.as_deref() {
        match Cache::Banners.picture(url, ImageSize::Hero, cx) {
            Picture::Ready(image) => return Backdrop::Image(image),
            Picture::Loading => return Backdrop::Loading,
            Picture::Missing => {}
        }
    }
    match (data.cover_url.as_deref()).map(|url| Cache::Covers.picture(url, ImageSize::Blur, cx)) {
        Some(Picture::Ready(image)) => Backdrop::Image(image),
        Some(Picture::Loading) => Backdrop::Loading,
        Some(Picture::Missing) | None => Backdrop::None,
    }
}

/// The backdrop with the name of the anime over it.
fn hero(anime: &Anime, room: Room, window: &Window, cx: &mut App) -> Div {
    let width = game_page_width(window, cx);
    let height = banner::height(window, cx);
    let image = match backdrop(anime, cx) {
        Backdrop::Image(image) => image,
        Backdrop::Loading => {
            return frame(height)
                .child(
                    placeholder()
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded_none(),
                )
                .child(name(anime, room, height));
        }
        Backdrop::None => return frame(height).bg(no_art()).child(name(anime, room, height)),
    };
    // As wide as the page, cut at the top and bottom: faces are mostly in the upper part.
    let drawn = (width / aspect_ratio(&image)).max(height);
    let top = ((height - drawn) * 0.35).min(px(0.));
    let shade = color(theme::BACKGROUND);
    frame(height)
        .bg(no_art())
        .child(
            img(image)
                .absolute()
                .left_0()
                .top(top)
                .w(width)
                .h(drawn)
                .object_fit(ObjectFit::Cover),
        )
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(shade.opacity(0.), 0.35),
            linear_color_stop(shade.opacity(0.92), 1.),
        )))
        .child(name(anime, room, height))
}

fn frame(height: Pixels) -> Div {
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(height)
        .overflow_hidden()
}

/// The name of the anime at the bottom of the banner, with the one it has in Japanese under it.
fn name(anime: &Anime, room: Room, height: Pixels) -> Div {
    let other = (anime.data.title_romaji.clone()).or(anime.data.title_native.clone());
    div().absolute().left_0().right_0().top_0().h(height).child(
        room.centered().h_full().child(
            v_flex()
                .size_full()
                .justify_end()
                .pb_6()
                .gap_1()
                .child(
                    div()
                        .text_step(theme::DISPLAY)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(anime.data.title.clone()),
                )
                .children(other.map(|other| {
                    div()
                        .text_step(theme::SECTION)
                        .text_color(color(theme::TEXT))
                        .truncate()
                        .child(other)
                })),
        ),
    )
}

/// The shelf of the anime, which changes it, and the button that records it watched.
fn action(anime: &Anime, watches: &[WatchEntry]) -> Div {
    let current = anime.data.status;
    let menu_of = anime.clone();
    let shelf = Dropdown::new(
        "anime-shelf",
        move |is_open| {
            let tint = current.map_or(color(theme::MUTED), theme::anime_status_color);
            let label = current.map_or("Sem situação", format::anime_status);
            let icon = current.map_or(IconName::CircleDashed, status_icon);
            action_button(Button::new("anime-shelf").tinted_glass(tint))
                .icon(icon)
                .label(label)
                .dropdown_caret(true)
                .selected(is_open)
        },
        move |_, _| status_menu(&menu_of),
    );
    let recorded = anime.clone();
    let record = action_button(Button::new("record-watch").glassy())
        .icon(IconName::CircleCheck)
        .label(match watches.len() {
            0 => "Registrar assistido",
            _ => "Assistiu de novo",
        })
        .on_click(move |_, window, cx| WatchForm::open_new(&recorded, window, cx));
    h_flex().flex_none().gap_2().child(shelf).child(record)
}

/// How many episodes the user watched this time, and the buttons that count them.
fn progress(anime: &Anime) -> Div {
    let data = &anime.data;
    let total = data.episodes;
    let is_film = total == Some(1);
    let label = match total {
        Some(total) => format!("{} / {total}", data.progress),
        None => data.progress.to_string(),
    };
    let (less, more) = (anime.clone(), anime.clone());
    h_flex().flex_none().gap_3().when(!is_film, |this| {
        this.child(
            v_flex()
                .child(
                    div()
                        .text_step(theme::LABEL)
                        .text_color(color(theme::MUTED))
                        .child("Episódios"),
                )
                .child(
                    div()
                        .text_step(theme::SECTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(label),
                ),
        )
        .child(
            h_flex()
                .gap_1()
                .child(
                    icon_only(
                        Button::new("episode-less").glassy(),
                        IconName::Minus,
                        STEP_BUTTON,
                    )
                    .tooltip("Um episódio a menos")
                    .disabled(data.progress == 0)
                    .on_click(move |_, window, cx| count(&less, -1, window, cx)),
                )
                .child(
                    icon_only(
                        Button::new("episode-more").glassy(),
                        IconName::Plus,
                        STEP_BUTTON,
                    )
                    .tooltip("Assisti mais um")
                    .disabled(total.is_some_and(|total| data.progress >= total))
                    .on_click(move |_, window, cx| count(&more, 1, window, cx)),
                ),
        )
    })
}

/// Counts an episode more or less. The first one puts the anime among those being watched, and the
/// last one asks whether it was watched to its end: only the user records that.
fn count(anime: &Anime, by: i32, window: &mut Window, cx: &mut App) {
    let mut input = anime.data.clone();
    let counted = input.progress.saturating_add_signed(by);
    input.progress = match input.episodes {
        Some(total) => counted.min(total),
        None => counted,
    };
    if input.progress == anime.data.progress {
        return;
    }
    if by > 0 && input.status != Some(AnimeStatus::Watching) {
        input.status = Some(AnimeStatus::Watching);
        input.started_on = input.started_on.or(Some(Local::now().date_naive()));
    }
    let is_last = by > 0 && input.episodes == Some(input.progress);
    let id = anime.id;
    submit(
        window,
        cx,
        move |api| async move { api.update_anime(id, input).await },
        move |result, window, cx| {
            let Ok(updated) = result else {
                return;
            };
            let edit = crate::edit::Edit::from(updated.clone());
            AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            if is_last {
                WatchForm::open_new(&updated, window, cx);
            }
        },
    );
}

/// What is done now and then: bringing it up to date, opening it on AniList, taking it out.
fn gear(anime: &Anime) -> impl IntoElement + use<> {
    let anime = anime.clone();
    manage::gear(move |menu, _| {
        let (refreshed, removed) = (anime.clone(), anime.clone());
        let data = &anime.data;
        let source = match (data.anilist_id, data.mal_id) {
            (Some(_), _) => Some("Atualizar pelo AniList"),
            (None, Some(_)) => Some("Atualizar pelo MyAnimeList"),
            (None, None) => None,
        };
        let menu = match source {
            Some(label) => menu.item(
                MenuItem::new(label, IconName::RefreshCw)
                    .on_click(move |window, cx| refresh(&refreshed, window, cx)),
            ),
            None => menu,
        };
        let menu = match data.anilist_id {
            Some(anilist_id) => menu.item(
                MenuItem::new("Abrir no AniList", IconName::ExternalLink).on_click(move |_, cx| {
                    cx.open_url(&format!("https://anilist.co/anime/{anilist_id}"))
                }),
            ),
            None => menu,
        };
        let menu = match data.mal_id {
            Some(mal_id) => menu.item(
                MenuItem::new("Abrir no MyAnimeList", IconName::ExternalLink)
                    .on_click(move |_, cx| cx.open_url(&mal::page("anime", mal_id))),
            ),
            None => menu,
        };
        let menu = match source.is_some() || data.mal_id.is_some() {
            true => menu.separator(),
            false => menu,
        };
        menu.item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| anime::remove(&removed, window, cx)),
        )
    })
}

/// Takes what AniList says of the anime now, such as how many episodes there are once it ends. Where
/// the user stands with it, and what they wrote, stays.
fn refresh(anime: &Anime, window: &mut Window, cx: &mut App) {
    let (anilist_id, mal_id) = (anime.data.anilist_id, anime.data.mal_id);
    if anilist_id.is_none() && mal_id.is_none() {
        return;
    }
    let (id, mine) = (anime.id, anime.data.clone());
    submit(
        window,
        cx,
        move |api| async move {
            // From where it came, AniList when it is there too.
            let found = match (anilist_id, mal_id) {
                (Some(anilist_id), _) => api.clone().anilist_anime(anilist_id).await?,
                (None, Some(mal_id)) => api.clone().mal_anime(mal_id).await?,
                (None, None) => return Err(crate::api::ApiError::NotFound),
            };
            let mut input = found.input();
            input.status = mine.status;
            input.started_on = mine.started_on;
            input.notes = mine.notes;
            input.progress = match input.episodes {
                Some(total) => mine.progress.min(total),
                None => mine.progress,
            };
            api.update_anime(id, input).await
        },
        |result, window, cx| {
            if let Ok(updated) = result {
                toast::success("Anime atualizado", window, cx);
                let edit = crate::edit::Edit::from(updated);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            }
        },
    );
}

fn section(content: impl IntoElement) -> Div {
    div().pb(SECTION_GAP).child(content)
}

fn synopsis(anime: &Anime) -> Div {
    let text = (anime.data.summary.clone())
        .unwrap_or_else(|| "O AniList não tem sinopse deste anime.".to_owned());
    section(
        v_flex().gap_3().child(section_title("Sinopse")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(text),
        ),
    )
}

/// Each time the anime was watched to its end, the latest first, with how it went.
fn history(anime: &Anime, watches: &[WatchEntry]) -> Div {
    let body = if watches.is_empty() {
        div()
            .text_step(theme::BODY)
            .text_color(color(theme::MUTED))
            .child(match anime.data.status {
                Some(AnimeStatus::Watching) => {
                    "Quando chegar ao fim, registre aqui como foi.".to_owned()
                }
                _ => "Você ainda não registrou que assistiu a este anime.".to_owned(),
            })
    } else {
        let total = watches.len();
        v_flex().gap_3().children(
            watches
                .iter()
                .enumerate()
                .map(|(index, entry)| watch_card(entry, total - index)),
        )
    };
    section(
        v_flex()
            .gap_3()
            .child(section_title("Assistido"))
            .child(body),
    )
}

fn watch_card(entry: &WatchEntry, time: usize) -> Div {
    let data = &entry.data;
    let when = match (data.started_on, data.finished_on) {
        (Some(start), Some(finish)) if start != finish => {
            format!("{} a {}", format::date(start), format::date(finish))
        }
        (_, Some(finish)) => format::date(finish),
        (Some(start), None) => format!("Desde {}", format::date(start)),
        (None, None) => "Sem data".to_owned(),
    };
    let edited = entry.clone();
    let removed = entry.id;
    panel()
        .p_4()
        .gap_2()
        .child(
            h_flex()
                .gap_3()
                .child(block_title(match time {
                    1 => "Primeira vez".to_owned(),
                    n => format!("{n}ª vez"),
                }))
                .child(
                    div()
                        .flex_1()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(when),
                )
                .children(data.rating.map(|rating| stars(rating, px(14.))))
                .child(
                    Dropdown::new(
                        ("watch-menu", entry.id as u64),
                        move |is_open| {
                            icon_only(
                                Button::new(("watch-more", removed as u64)),
                                IconName::Ellipsis,
                                24.,
                            )
                            .glassy_open(is_open)
                        },
                        move |_, _| {
                            let edited = edited.clone();
                            Menu::new()
                                .item(MenuItem::new("Editar registro", IconName::Pencil).on_click(
                                    move |window, cx| WatchForm::open_edit(&edited, window, cx),
                                ))
                                .item(
                                    MenuItem::new("Apagar registro", IconName::Trash).on_click(
                                        move |window, cx| remove_watch(removed, window, cx),
                                    ),
                                )
                        },
                    )
                    .anchor(Anchor::TopRight),
                ),
        )
        .children((!data.notes.trim().is_empty()).then(|| {
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(data.notes.clone())
        }))
}

/// Takes out one record of a watch, once the user says so: it is theirs, and cannot come back.
fn remove_watch(id: i64, window: &mut Window, cx: &mut App) {
    crate::widgets::confirm_removal(
        "Apagar registro?",
        "A data, a nota e o que você escreveu desta vez serão perdidos.",
        window,
        cx,
        move |window, cx| {
            submit(
                window,
                cx,
                move |api| async move { api.delete_watch(id).await },
                move |result, window, cx| {
                    if result.is_ok() {
                        toast::success("Registro apagado", window, cx);
                        let edit = crate::edit::Edit::WatchRemoved(id);
                        AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                    }
                },
            );
        },
    );
}

fn notes(anime: &Anime) -> Div {
    section(
        v_flex().gap_3().child(section_title("Anotações")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(anime.data.notes.clone()),
        ),
    )
}

/// What the anime is, as AniList describes it.
fn facts(anime: &Anime) -> Div {
    let data = &anime.data;
    let row = |label: &'static str, value: String| {
        h_flex()
            .gap_3()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .w(px(96.))
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::TEXT))
                    .child(value),
            )
    };
    let rows = [
        data.format
            .map(|f| ("Formato", format::anime_format(f).to_owned())),
        data.episodes.map(|n| {
            (
                "Episódios",
                format::count(n as usize, "episódio", "episódios"),
            )
        }),
        data.season
            .map(|season| ("Temporada", format::anime_season(season, data.season_year))),
        data.aired_on.map(|on| ("Estreia", format::date(on))),
        data.studio.clone().map(|studio| ("Estúdio", studio)),
        data.title_native
            .clone()
            .map(|native| ("Em japonês", native)),
    ];
    let card = fact_card("Sobre", None, None).children(
        rows.into_iter()
            .flatten()
            .map(|(label, value)| row(label, value)),
    );
    let card = match data.genres.is_empty() {
        true => card,
        false => card.child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(data.genres.iter().cloned().map(tag)),
        ),
    };
    card.when(data.anilist_id.is_none() && data.mal_id.is_none(), |card| {
        card.child(
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child("Adicionado só pelo nome, sem dados do AniList nem do MyAnimeList."),
        )
    })
}
