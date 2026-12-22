//! The page of an anime: what it fills in of the layout of [`super::media_page`], which leads with
//! the cover as AniList does. Its shelf, the episodes the user counted, the record of each time it
//! was seen to its end and what it is.

use crate::views::{
    add_anime::AddAnime, edit_media::EditMedia, media_art::MediaArtPicker, media_page,
};

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Selectable as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, AnimeStatus, MediaKind, WatchEntry};

use crate::{
    format,
    menu::{Dropdown, Menu, MenuItem},
    state::{AppState, save_media, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        anime::{self, status_icon, status_menu},
        mal, manage,
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, action_button, block_title, empty_state, fact_card, icon_only, panel,
        section_title, stars, tag,
    },
};

const SECTION_GAP: Pixels = px(32.);
/// Of the side of the buttons that count episodes.
const STEP_BUTTON: f32 = 28.;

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
    let data = &anime.data;
    // Watched to its end and on no shelf now: watching it again is all there is to do.
    let done = watches.first().filter(|_| data.status.is_none());
    let parts = media_page::Parts {
        key: format!("anime-{id}"),
        title: data.title.clone(),
        other_title: (data.title_romaji.clone()).or(data.title_native.clone()),
        banner_url: data.banner_url.clone(),
        cover_url: data.cover_url.clone(),
        cover_explicit: data.cover_explicit,
        actions: match done {
            Some(_) => watch_again(&anime),
            None => action(&anime, &watches),
        },
        progress: match done {
            Some(last) => Some(media_page::done_panel(
                "Assistido",
                (data.episodes)
                    .filter(|n| *n > 1)
                    .map(|n| format!("Todos os {n} episódios")),
                last.data.finished_on,
                watches.len(),
            )),
            None => progress(&anime, cx),
        },
        gear: gear(&anime).into_any_element(),
        synopsis: synopsis(&anime),
        side: [
            Some(facts(&anime)),
            mal::card(MediaKind::Anime, data.mal_id, cx),
        ]
        .into_iter()
        .flatten()
        .collect(),
        main: [Some(history(&anime, &watches)), notes(&anime)]
            .into_iter()
            .flatten()
            .collect(),
    };
    media_page::layout(parts, window, cx)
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
                .w_full()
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
    v_flex()
        .gap_2()
        .child(shelf.w_full())
        .child(record.w_full())
}

/// The one button of an anime watched and on no shelf: it goes back among those being watched, its
/// count from the start.
fn watch_again(anime: &Anime) -> Div {
    let again = anime.clone();
    v_flex().child(
        action_button(Button::new("watch-again").accented())
            .w_full()
            .icon(IconName::Play)
            .label("Assistir novamente")
            .on_click(move |_, window, cx| {
                anime::set_status(&again, Some(AnimeStatus::Watching), window, cx);
            }),
    )
}

/// How many episodes the user watched this time, and the buttons that count them.
fn progress(anime: &Anime, cx: &App) -> Option<Div> {
    let data = &anime.data;
    // A count on its way: the next one waits for it.
    let busy = AppState::get(cx).is_saving(MediaKind::Anime, anime.id);
    let total = data.episodes;
    let is_film = total == Some(1);
    let label = match total {
        Some(total) => format!("{} / {total}", data.progress),
        None => data.progress.to_string(),
    };
    let id = anime.id;
    (!is_film).then(|| {
        h_flex()
            .justify_between()
            .gap_3()
            .child(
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
                        .disabled(busy || data.progress == 0)
                        .on_click(move |_, window, cx| count(id, -1, window, cx)),
                    )
                    .child(
                        icon_only(
                            Button::new("episode-more").glassy(),
                            IconName::Plus,
                            STEP_BUTTON,
                        )
                        .tooltip("Assisti mais um")
                        .disabled(busy || total.is_some_and(|total| data.progress >= total))
                        .on_click(move |_, window, cx| count(id, 1, window, cx)),
                    ),
            )
    })
}

/// Counts an episode more or less. The first one puts the anime among those being watched, and the
/// last one asks whether it was watched to its end: only the user records that.
fn count(id: i64, by: i32, window: &mut Window, cx: &mut App) {
    // What it is now, not what the page showed: a count may have come in since.
    let Some(anime) = AppState::get(cx).anime(id).cloned() else {
        return;
    };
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
    save_media(
        MediaKind::Anime,
        id,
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
        let (edited, linked, personalized) = (anime.id, anime.id, anime.id);
        let menu = menu.item(
            MenuItem::new("Editar", IconName::Pencil)
                .on_click(move |window, cx| EditMedia::open(MediaKind::Anime, edited, window, cx)),
        );
        // The sites say which art there is by the ids they know it by.
        let menu = match source {
            Some(_) => menu.item(MenuItem::new("Personalizar", IconName::Image).on_click(
                move |window, cx| MediaArtPicker::open(MediaKind::Anime, personalized, window, cx),
            )),
            None => menu,
        };
        let menu = menu.item(
            MenuItem::new(
                match source {
                    Some(_) => "Trocar o vínculo",
                    None => "Buscar no AniList ou no MyAnimeList",
                },
                IconName::Link,
            )
            .on_click(move |window, cx| AddAnime::open_link(linked, window, cx)),
        );
        let menu = match source {
            Some(label) => menu.item(
                MenuItem::new(label, IconName::RefreshCw)
                    .on_click(move |window, cx| refresh(&refreshed, window, cx)),
            ),
            None => menu,
        };
        // Where it is on the sites, apart from what changes it.
        let menu = match data.anilist_id.is_some() || data.mal_id.is_some() {
            true => menu.separator(),
            false => menu,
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
                    .on_click(move |_, cx| cx.open_url(&mal::page(MediaKind::Anime, mal_id))),
            ),
            None => menu,
        };
        menu.separator().item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| anime::remove(&removed, window, cx)),
        )
    })
}

/// Takes what AniList says of the anime now, such as how many episodes there are once it ends. Where
/// the user stands with it, what they wrote and the art they chose stay.
fn refresh(anime: &Anime, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let current = AppState::get(cx).anime(anime.id).cloned();
    let Some(anime) = current.as_ref() else {
        return;
    };
    let (anilist_id, mal_id) = (anime.data.anilist_id, anime.data.mal_id);
    if anilist_id.is_none() && mal_id.is_none() {
        return;
    }
    let (id, mine) = (anime.id, anime.data.clone());
    save_media(
        MediaKind::Anime,
        id,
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
            // The art is chosen in "Personalizar": what the site shows only fills what is missing.
            input.cover_url = mine.cover_url.or(input.cover_url);
            input.banner_url = mine.banner_url.or(input.banner_url);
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

/// The synopsis, or why there is none.
fn synopsis(anime: &Anime) -> String {
    let data = &anime.data;
    // Where it came from is where the synopsis would have come from.
    let missing = match (data.anilist_id, data.mal_id) {
        (Some(_), _) => "O AniList não tem sinopse deste anime.",
        (None, Some(_)) => "O MyAnimeList não tem sinopse deste anime.",
        (None, None) => "Sem sinopse: foi adicionado só pelo nome.",
    };
    data.summary.clone().unwrap_or_else(|| missing.to_owned())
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

fn notes(anime: &Anime) -> Option<Div> {
    if anime.data.notes.trim().is_empty() {
        return None;
    }
    Some(section(
        v_flex().gap_3().child(section_title("Anotações")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(anime.data.notes.clone()),
        ),
    ))
}

/// What the anime is, as AniList describes it.
fn facts(anime: &Anime) -> Div {
    let data = &anime.data;
    let row = media_page::fact;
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
                .child(
                    "Adicionado só pelo nome. A engrenagem busca os dados dele no AniList ou no \
                     MyAnimeList.",
                ),
        )
    })
}
