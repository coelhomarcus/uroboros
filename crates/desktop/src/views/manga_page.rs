//! The page of a manga: what it fills in of the layout of [`super::media_page`], which leads with
//! the cover as AniList does. Its shelf, the chapters the user counted, the record of each time it
//! was seen to its end and what it is.

use crate::views::{
    add_manga::AddManga,
    captures,
    edit_media::{self, EditMedia},
    media_count, media_page,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Selectable as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{GalleryOwner, Manga, MangaStatus, MediaKind, ReadEntry};

use crate::{
    format,
    menu::{Dropdown, Menu, MenuItem},
    state::{AppState, save_media, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        mal, manage,
        manga::{self, status_icon, status_menu},
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, action_button, block_title, empty_state, fact_card, icon_only, panel,
        section_title, stars, tag,
    },
};

pub fn render(id: i64, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(manga) = AppState::get(cx).manga(id).cloned() else {
        return empty_state(
            IconName::BookOpen,
            "Mangá não encontrado",
            "Ele pode ter saído do catálogo.",
        )
        .into_any_element();
    };
    let reads: Vec<ReadEntry> = AppState::get(cx).reads_of(id).cloned().collect();
    let data = &manga.data;
    // Read to its end and on no shelf now: reading it again is all there is to do.
    let done = reads.first().filter(|_| data.status.is_none());
    let parts = media_page::Parts {
        key: format!("manga-{id}"),
        owner: GalleryOwner::Manga(id),
        title: data.title.clone(),
        other_title: (data.title_romaji.clone()).or(data.title_native.clone()),
        banner_url: data.banner_url.clone(),
        cover_url: data.cover_url.clone(),
        cover_explicit: data.cover_explicit,
        actions: match done {
            Some(_) => read_again(&manga),
            None => action(&manga, &reads),
        },
        progress: match done {
            Some(last) => Some(media_page::done_panel(
                "Lido",
                (data.total())
                    .filter(|n| *n > 1)
                    .map(|n| match data.counts_volumes() {
                        true => format!("Todos os {n} volumes"),
                        false => format!("Todos os {n} capítulos"),
                    }),
                last.data.finished_on,
                reads.len(),
            )),
            None => media_count::on_page(MediaKind::Manga, id, window, cx),
        },
        gear: gear(&manga).into_any_element(),
        synopsis: synopsis(&manga),
        side: [
            Some(facts(&manga)),
            mal::card(MediaKind::Manga, data.mal_id, cx),
        ]
        .into_iter()
        .flatten()
        .collect(),
        main: [Some(history(&manga, &reads)), notes(&manga)]
            .into_iter()
            .flatten()
            .collect(),
    };
    media_page::layout(parts, window, cx)
}

/// The shelf of the manga, which changes it, and the button that records it read.
fn action(manga: &Manga, reads: &[ReadEntry]) -> Div {
    let current = manga.data.status;
    let menu_of = manga.clone();
    let shelf = Dropdown::new(
        "manga-shelf",
        move |is_open| {
            let tint = current.map_or(color(theme::MUTED), theme::manga_status_color);
            let label = current.map_or("Sem situação", format::manga_status);
            let icon = current.map_or(IconName::CircleDashed, status_icon);
            action_button(Button::new("manga-shelf").tinted_glass(tint))
                .w_full()
                .icon(icon)
                .label(label)
                .dropdown_caret(true)
                .selected(is_open)
        },
        move |_, _| status_menu(&menu_of),
    );
    let recorded = manga.clone();
    let record = action_button(Button::new("record-read").glassy())
        .icon(IconName::CircleCheck)
        .label(match reads.len() {
            0 => "Registrar lido",
            _ => "Leu de novo",
        })
        .on_click(move |_, window, cx| WatchForm::open_new_read(&recorded, window, cx));
    v_flex()
        .gap_2()
        .child(shelf.w_full())
        .child(record.w_full())
}

/// The one button of a manga read and on no shelf: it goes back among those being read, its count
/// from the start.
fn read_again(manga: &Manga) -> Div {
    let again = manga.clone();
    v_flex().child(
        action_button(Button::new("read-again").accented())
            .w_full()
            .icon(IconName::BookOpen)
            .label("Ler novamente")
            .on_click(move |_, window, cx| {
                manga::set_status(&again, Some(MangaStatus::Reading), window, cx);
            }),
    )
}

/// What is done now and then: bringing it up to date, opening it on AniList, taking it out.
fn gear(manga: &Manga) -> impl IntoElement + use<> {
    let manga = manga.clone();
    manage::gear(move |menu, _| {
        let (refreshed, removed) = (manga.clone(), manga.clone());
        let data = &manga.data;
        let source = match (data.anilist_id, data.mal_id) {
            (Some(_), _) => Some("Atualizar pelo AniList"),
            (None, Some(_)) => Some("Atualizar pelo MyAnimeList"),
            (None, None) => None,
        };
        let (edited, linked) = (manga.id, manga.id);
        let menu = menu.item(MenuItem::new("Editar", IconName::Pencil).on_click(
            move |window, cx| {
                EditMedia::open(
                    MediaKind::Manga,
                    edited,
                    edit_media::Tab::Details,
                    window,
                    cx,
                )
            },
        ));
        let menu = menu.item(
            MenuItem::new("Adicionar capturas…", IconName::ImagePlus).on_click(
                move |window, cx| captures::choose(GalleryOwner::Manga(edited), window, cx),
            ),
        );
        let menu = menu.item(
            MenuItem::new(
                match source {
                    Some(_) => "Trocar o vínculo",
                    None => "Buscar no AniList ou no MyAnimeList",
                },
                IconName::Link,
            )
            .on_click(move |window, cx| AddManga::open_link(linked, window, cx)),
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
                    cx.open_url(&format!("https://anilist.co/manga/{anilist_id}"))
                }),
            ),
            None => menu,
        };
        let menu = match data.mal_id {
            Some(mal_id) => menu.item(
                MenuItem::new("Abrir no MyAnimeList", IconName::ExternalLink)
                    .on_click(move |_, cx| cx.open_url(&mal::page(MediaKind::Manga, mal_id))),
            ),
            None => menu,
        };
        menu.separator().item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| manga::remove(&removed, window, cx)),
        )
    })
}

/// Takes what AniList says of the manga now, such as how many chapters there are once it ends. Where
/// the user stands with it, what they wrote and the art they chose stay.
fn refresh(manga: &Manga, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let current = AppState::get(cx).manga(manga.id).cloned();
    let Some(manga) = current.as_ref() else {
        return;
    };
    let (anilist_id, mal_id) = (manga.data.anilist_id, manga.data.mal_id);
    if anilist_id.is_none() && mal_id.is_none() {
        return;
    }
    let (id, mine) = (manga.id, manga.data.clone());
    save_media(
        MediaKind::Manga,
        id,
        window,
        cx,
        move |api| async move {
            // From where it came, AniList when it is there too.
            let found = match (anilist_id, mal_id) {
                (Some(anilist_id), _) => api.clone().anilist_manga(anilist_id).await?,
                (None, Some(mal_id)) => api.clone().mal_manga(mal_id).await?,
                (None, None) => return Err(crate::api::ApiError::NotFound),
            };
            let mut input = found.input();
            input.status = mine.status;
            input.started_on = mine.started_on;
            input.notes = mine.notes;
            // The art is chosen in the tab "Arte" of "Editar": what the site shows only fills what is
            // missing.
            input.cover_url = mine.cover_url.or(input.cover_url);
            input.banner_url = mine.banner_url.or(input.banner_url);
            input.progress = match input.total() {
                Some(total) => mine.progress.min(total),
                None => mine.progress,
            };
            api.update_manga(id, input).await
        },
        |result, window, cx| {
            if let Ok(updated) = result {
                toast::success("Mangá atualizado", window, cx);
                let edit = crate::edit::Edit::from(updated);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            }
        },
    );
}

fn section(content: impl IntoElement) -> Div {
    div().pb(media_page::SECTION_GAP).child(content)
}

/// The synopsis, or why there is none.
fn synopsis(manga: &Manga) -> String {
    let data = &manga.data;
    // Where it came from is where the synopsis would have come from.
    let missing = match (data.anilist_id, data.mal_id) {
        (Some(_), _) => "O AniList não tem sinopse deste mangá.",
        (None, Some(_)) => "O MyAnimeList não tem sinopse deste mangá.",
        (None, None) => "Sem sinopse: foi adicionado só pelo nome.",
    };
    data.summary.clone().unwrap_or_else(|| missing.to_owned())
}

/// Each time the manga was read to its end, the latest first, with how it went.
fn history(manga: &Manga, reads: &[ReadEntry]) -> Div {
    let body = if reads.is_empty() {
        div()
            .text_step(theme::BODY)
            .text_color(color(theme::MUTED))
            .child(match manga.data.status {
                Some(MangaStatus::Reading) => {
                    "Quando chegar ao fim, registre aqui como foi.".to_owned()
                }
                _ => "Você ainda não registrou que leu este mangá.".to_owned(),
            })
    } else {
        let total = reads.len();
        v_flex().gap_3().children(
            reads
                .iter()
                .enumerate()
                .map(|(index, entry)| read_card(entry, total - index)),
        )
    };
    section(v_flex().gap_3().child(section_title("Lido")).child(body))
}

fn read_card(entry: &ReadEntry, time: usize) -> Div {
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
                        ("read-menu", entry.id as u64),
                        move |is_open| {
                            icon_only(
                                Button::new(("read-more", removed as u64)),
                                IconName::Ellipsis,
                                24.,
                            )
                            .glassy_open(is_open)
                        },
                        move |_, _| {
                            let edited = edited.clone();
                            Menu::new()
                                .item(MenuItem::new("Editar registro", IconName::Pencil).on_click(
                                    move |window, cx| {
                                        WatchForm::open_edit_read(&edited, window, cx)
                                    },
                                ))
                                .item(
                                    MenuItem::new("Apagar registro", IconName::Trash).on_click(
                                        move |window, cx| remove_read(removed, window, cx),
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

/// Takes out one record of a read, once the user says so: it is theirs, and cannot come back.
fn remove_read(id: i64, window: &mut Window, cx: &mut App) {
    crate::widgets::confirm_removal(
        "Apagar registro?",
        "A data, a nota e o que você escreveu desta vez serão perdidos.",
        window,
        cx,
        move |window, cx| {
            submit(
                window,
                cx,
                move |api| async move { api.delete_read(id).await },
                move |result, window, cx| {
                    if result.is_ok() {
                        toast::success("Registro apagado", window, cx);
                        let edit = crate::edit::Edit::ReadRemoved(id);
                        AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                    }
                },
            );
        },
    );
}

fn notes(manga: &Manga) -> Option<Div> {
    if manga.data.notes.trim().is_empty() {
        return None;
    }
    Some(section(
        v_flex().gap_3().child(section_title("Anotações")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(manga.data.notes.clone()),
        ),
    ))
}

/// What the manga is, as AniList describes it.
fn facts(manga: &Manga) -> Div {
    let data = &manga.data;
    let row = media_page::fact;
    let rows = [
        (data.format).map(|f| {
            let name = format::manga_format(f, data.country.as_deref());
            ("Formato", name.to_owned())
        }),
        (data.chapters).map(|n| {
            (
                "Capítulos",
                format::count(n as usize, "capítulo", "capítulos"),
            )
        }),
        (data.volumes).map(|n| ("Volumes", format::count(n as usize, "volume", "volumes"))),
        data.published_on.map(|on| ("Publicação", format::date(on))),
        data.authors.clone().map(|authors| ("Autores", authors)),
        data.title_native
            .clone()
            .map(|native| ("Título original", native)),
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
