//! The page of an anime or a manga, which leads with the cover as AniList does: its shelf, how far the
//! user counted, the record of each time it was seen to its end and what it is. [`layout`] lays it
//! out.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Selectable as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{MediaKind, MediaSource};

use super::media::{self, Input as _, Media, Seen, stand};
use crate::{
    api::ApiError,
    format,
    grow::grow,
    menu::{Dropdown, Menu, MenuItem},
    nav::MediaShelf,
    state::{AppState, save_media, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        add_media::AddMedia,
        captures,
        edit_media::{self, EditMedia},
        mal, manage,
        media_count::{self, Unit},
        related, sequels,
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, action_button, block_title, confirm_removal, empty_state, fact_card,
        icon_only, panel, section_title, stars, tag,
    },
};

mod layout;

pub fn render<M: Media>(id: i64, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = AppState::get(cx);
    let Some(work) = M::find(state, id).cloned() else {
        return empty_state(
            M::GROUP.icon(),
            format!("{} não encontrado", M::TEXT.name),
            "Ele pode ter saído do catálogo.",
        )
        .into_any_element();
    };
    let entries = M::entries_of(state, id);
    let entries: Vec<Seen> = entries.iter().map(|entry| M::seen(entry)).collect();
    let input = work.data();
    let data = input.fields();
    // Seen to its end and on no shelf now: seeing it again is all there is to do.
    let done = (entries.first()).filter(|_| input.shelf() == MediaShelf::NoStatus);
    let related = related::section(
        (M::KIND, data.anilist_id, data.mal_id),
        layout::main_width(window),
        window,
        cx,
    )
    .map(section);
    // It may arrive after the page opened.
    let related = grow(
        SharedString::from(format!("{}-{id}-related", M::KIND.as_str())),
        div().children(related),
        window,
        cx,
    );
    let parts = layout::Parts {
        key: format!("{}-{id}", M::KIND.as_str()),
        owner: M::owner(id),
        title: data.title.clone(),
        other_title: data.other_title().cloned(),
        banner_url: data.banner_url.cloned(),
        cover_url: data.cover_url.cloned(),
        cover_explicit: data.cover_explicit,
        actions: match done {
            Some(_) => begin_again::<M>(id),
            None => action(&work, entries.len()),
        },
        progress: match done {
            Some(last) => Some(layout::done_panel(
                M::TEXT.done,
                (M::total(input).filter(|n| *n > 1))
                    .map(|n| format!("Todos os {}", Unit::of::<M>(input).count(n as usize))),
                last.finished_on,
                entries.len(),
            )),
            None => media_count::on_page(M::KIND, id, window, cx),
        },
        gear: gear(&work).into_any_element(),
        synopsis: synopsis::<M>(input),
        side: [
            (M::KIND == MediaKind::Anime)
                .then(|| sequels::next_episode(id, cx))
                .flatten(),
            Some(facts::<M>(input)),
            mal::card(M::KIND, data.mal_id, cx),
        ]
        .into_iter()
        .flatten()
        .collect(),
        main: [
            Some(history(&work, &entries)),
            Some(related),
            notes(data.notes),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    layout::layout(parts, window, cx)
}

/// Its shelf, which changes it, and the button that records it seen, `times` times until now.
fn action<M: Media>(work: &M, times: usize) -> Div {
    let current = stand::<M>(work.data().shelf());
    let (menu_of, recorded) = (work.clone(), work.clone());
    let shelf = Dropdown::new(
        "media-shelf",
        move |is_open| {
            action_button(Button::new("media-shelf").tinted_glass(current.tint))
                .w_full()
                .icon(current.icon)
                .label(current.label)
                .dropdown_caret(true)
                .selected(is_open)
        },
        move |_, _| media::shelf_menu(&menu_of),
    );
    let record = action_button(Button::new("record").glassy())
        .icon(IconName::CircleCheck)
        .label(match times {
            0 => format!("Registrar {}", M::GROUP.done().0),
            _ => M::TEXT.done_again.to_owned(),
        })
        .on_click(move |_, window, cx| WatchForm::open_new(&recorded, window, cx));
    v_flex()
        .gap_2()
        .child(shelf.w_full())
        .child(record.w_full())
}

/// The one button of one seen to its end and on no shelf: it goes back among those being seen, its
/// count from the start.
fn begin_again<M: Media>(id: i64) -> Div {
    v_flex().child(
        action_button(Button::new("begin-again").accented())
            .w_full()
            .icon(M::TEXT.current)
            .label(M::TEXT.begin_again)
            .on_click(move |_, window, cx| {
                media::put_on::<M>(id, MediaShelf::Current, window, cx);
            }),
    )
}

/// What is done now and then: bringing it up to date, opening it on AniList, taking it out.
fn gear<M: Media>(work: &M) -> impl IntoElement + use<M> {
    let id = work.id();
    let data = work.data().fields();
    let (anilist_id, mal_id) = (data.anilist_id, data.mal_id);
    manage::gear(move |menu, _| {
        let source = match (anilist_id, mal_id) {
            (Some(_), _) => Some("Atualizar pelo AniList"),
            (None, Some(_)) => Some("Atualizar pelo MyAnimeList"),
            (None, None) => None,
        };
        let menu = menu.item(MenuItem::new("Editar", IconName::Pencil).on_click(
            move |window, cx| EditMedia::open(M::KIND, id, edit_media::Tab::Details, window, cx),
        ));
        let menu = menu.item(
            MenuItem::new("Adicionar capturas…", IconName::ImagePlus)
                .on_click(move |window, cx| captures::choose(M::owner(id), window, cx)),
        );
        let menu = menu.item(
            MenuItem::new(
                match source {
                    Some(_) => "Trocar o vínculo",
                    None => "Buscar no AniList ou no MyAnimeList",
                },
                IconName::Link,
            )
            .on_click(move |window, cx| AddMedia::<M>::open_link(id, window, cx)),
        );
        let menu = match source {
            Some(label) => menu.item(
                MenuItem::new(label, IconName::RefreshCw)
                    .on_click(move |window, cx| refresh::<M>(id, window, cx)),
            ),
            None => menu,
        };
        // Where it is on the sites, apart from what changes it.
        let menu = match source.is_some() {
            true => menu.separator(),
            false => menu,
        };
        let menu = match anilist_id {
            Some(anilist_id) => menu.item(
                MenuItem::new("Abrir no AniList", IconName::ExternalLink).on_click(move |_, cx| {
                    cx.open_url(&format!(
                        "https://anilist.co/{}/{anilist_id}",
                        M::KIND.as_str()
                    ))
                }),
            ),
            None => menu,
        };
        let menu = match mal_id {
            Some(mal_id) => menu.item(
                MenuItem::new("Abrir no MyAnimeList", IconName::ExternalLink)
                    .on_click(move |_, cx| cx.open_url(&mal::page(M::KIND, mal_id))),
            ),
            None => menu,
        };
        menu.separator().item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| media::remove::<M>(id, window, cx)),
        )
    })
}

/// Takes what the site it came from says of it now, such as how many episodes there are once it ends.
/// Where the user stands with it, what they wrote and the art they chose stay.
fn refresh<M: Media>(id: i64, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let Some(mine) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| async move {
            let data = mine.fields();
            // From where it came, AniList when it is there too.
            let (source, on_site) = match (data.anilist_id, data.mal_id) {
                (Some(anilist_id), _) => (MediaSource::Anilist, anilist_id),
                (None, Some(mal_id)) => (MediaSource::Mal, mal_id),
                (None, None) => return Err(ApiError::NotFound),
            };
            let mut found = M::look_up(api.clone(), source, on_site).await?;
            let total = M::total(&found);
            found.keep(&mine, total);
            // The art is chosen in the tab "Arte" of "Editar": what the site shows only fills what is
            // missing.
            let art = found.fields_mut();
            if data.cover_url.is_some() {
                *art.cover_url = data.cover_url.cloned();
            }
            if data.banner_url.is_some() {
                *art.banner_url = data.banner_url.cloned();
            }
            M::update(api, id, found).await
        },
        |result, window, cx| {
            if let Ok(updated) = result {
                toast::success(format!("{} atualizado", M::TEXT.name), window, cx);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![updated.into()], cx));
            }
        },
    );
}

fn section(content: impl IntoElement) -> Div {
    div().pb(layout::SECTION_GAP).child(content)
}

/// The synopsis, or why there is none.
fn synopsis<M: Media>(input: &M::Input) -> String {
    let data = input.fields();
    let name = M::GROUP.names().0;
    // Where it came from is where the synopsis would have come from.
    data.summary
        .cloned()
        .unwrap_or_else(|| match (data.anilist_id, data.mal_id) {
            (Some(_), _) => format!("O AniList não tem sinopse deste {name}."),
            (None, Some(_)) => format!("O MyAnimeList não tem sinopse deste {name}."),
            (None, None) => "Sem sinopse: foi adicionado só pelo nome.".into(),
        })
}

/// Each time it was seen to its end, the latest first, with how it went.
fn history<M: Media>(work: &M, entries: &[Seen]) -> Div {
    let body = if entries.is_empty() {
        div()
            .text_step(theme::BODY)
            .text_color(color(theme::MUTED))
            .child(match work.data().shelf() {
                MediaShelf::Current => "Quando chegar ao fim, registre aqui como foi.",
                _ => M::TEXT.never_done,
            })
    } else {
        let total = entries.len();
        v_flex().gap_3().children(
            (entries.iter().enumerate())
                .map(|(index, entry)| record_card::<M>(entry, total - index)),
        )
    };
    section(
        v_flex()
            .gap_3()
            .child(section_title(M::TEXT.done))
            .child(body),
    )
}

fn record_card<M: Media>(entry: &Seen, time: usize) -> Div {
    let when = match (entry.started_on, entry.finished_on) {
        (Some(start), Some(finish)) if start != finish => {
            format!("{} a {}", format::date(start), format::date(finish))
        }
        (_, Some(finish)) => format::date(finish),
        (Some(start), None) => format!("Desde {}", format::date(start)),
        (None, None) => "Sem data".to_owned(),
    };
    let (id, work, record) = (entry.id, entry.work, entry.record());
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
                .children(entry.rating.map(|rating| stars(rating, px(14.))))
                .child(
                    Dropdown::new(
                        ("record-menu", id as u64),
                        move |is_open| {
                            icon_only(
                                Button::new(("record-more", id as u64)),
                                IconName::Ellipsis,
                                24.,
                            )
                            .glassy_open(is_open)
                        },
                        move |_, _| {
                            let record = record.clone();
                            Menu::new()
                                .item(MenuItem::new("Editar registro", IconName::Pencil).on_click(
                                    move |window, cx| {
                                        let record = record.clone();
                                        WatchForm::<M>::open_edit(id, work, record, window, cx)
                                    },
                                ))
                                .item(
                                    MenuItem::new("Apagar registro", IconName::Trash)
                                        .on_click(move |window, cx| forget::<M>(id, window, cx)),
                                )
                        },
                    )
                    .anchor(Anchor::TopRight),
                ),
        )
        .children((!entry.notes.trim().is_empty()).then(|| {
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(entry.notes.clone())
        }))
}

/// Takes out the record of one time, once the user says so: it is theirs, and cannot come back.
fn forget<M: Media>(id: i64, window: &mut Window, cx: &mut App) {
    confirm_removal(
        "Apagar registro?",
        "A data, a nota e o que você escreveu desta vez serão perdidos.",
        window,
        cx,
        move |window, cx| {
            submit(
                window,
                cx,
                move |api| M::forget(api, id),
                move |result, window, cx| {
                    if let Ok(edit) = result {
                        toast::success("Registro apagado", window, cx);
                        AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                    }
                },
            );
        },
    );
}

fn notes(notes: &str) -> Option<Div> {
    if notes.trim().is_empty() {
        return None;
    }
    Some(section(
        v_flex().gap_3().child(section_title("Anotações")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(notes.to_owned()),
        ),
    ))
}

/// What it is, as the sites describe it.
fn facts<M: Media>(input: &M::Input) -> Div {
    let data = input.fields();
    let card = fact_card("Sobre", None, None)
        .children((M::facts(input).into_iter()).map(|(label, value)| layout::fact(label, value)));
    let card = match data.genres.is_empty() {
        true => card,
        false => card.child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(data.genres.iter().cloned().map(tag)),
        ),
    };
    card.when(!data.is_linked(), |card| {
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
