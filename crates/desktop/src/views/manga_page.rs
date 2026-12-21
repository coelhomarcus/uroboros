//! The page of a manga, laid out as that of a game: the banner with its name over it, where it stands
//! and how far the user is beside it, and two columns under them, what is read on the left and what
//! it is on the right.

use std::sync::Arc;

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Selectable as _, h_flex, scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Manga, MangaStatus, ReadEntry};

use crate::{
    format,
    images::{Cache, ImageSize, Picture},
    menu::{Dropdown, Menu, MenuItem},
    shell::game_page_width,
    state::{AppState, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        game_page::banner,
        mal, manage,
        manga::{self, status_icon, status_menu},
        tiles::PAGE_PADDING,
        watch_form::WatchForm,
    },
    widgets::{
        Button, Glassy as _, action_button, aspect_ratio, block_title, empty_state, fact_card,
        icon_only, no_art, panel, placeholder, section_title, stars, tag,
    },
};

/// From this width of the page on, what the manga is gets a column of its own.
const WIDE_PAGE: Pixels = px(860.);
/// Past this the lines of text are too long to follow. Only the banner goes on to the edges.
const MAX_PAGE: Pixels = px(1560.);
const COLUMN_GAP: Pixels = px(32.);
const SECTION_GAP: Pixels = px(32.);
/// Of the line with the action of the page, under the banner.
const BAR: Pixels = px(84.);
/// Of the side of the buttons that count chapters.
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
    let Some(manga) = AppState::get(cx).manga(id).cloned() else {
        return empty_state(
            IconName::Tv,
            "Mangá não encontrado",
            "Ele pode ter saído do catálogo.",
        )
        .into_any_element();
    };
    let reads: Vec<ReadEntry> = AppState::get(cx).reads_of(id).cloned().collect();
    let room = Room::of(window, cx);
    let scroll = window.use_keyed_state(
        SharedString::from(format!("manga-scroll-{id}")),
        cx,
        |_, _| ScrollHandle::default(),
    );
    let scroll = scroll.read(cx).clone();

    let bar = h_flex()
        .size_full()
        .gap_6()
        .child(action(&manga, &reads))
        .child(progress(&manga))
        .child(div().flex_1())
        .child(gear(&manga));
    let about = v_flex()
        .w(room.text)
        .child(synopsis(&manga))
        .child(history(&manga, &reads))
        .children((!manga.data.notes.trim().is_empty()).then(|| notes(&manga)));
    let side = v_flex()
        .flex_none()
        .w(room.side)
        .gap_4()
        .child(facts(&manga))
        .children(mal::card(true, manga.data.mal_id, cx));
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
                .id(SharedString::from(format!("manga-page-{id}")))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(
                    v_flex()
                        .child(hero(&manga, room, window, cx))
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
fn backdrop(manga: &Manga, cx: &mut App) -> Backdrop {
    let data = &manga.data;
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

/// The backdrop with the name of the manga over it.
fn hero(manga: &Manga, room: Room, window: &Window, cx: &mut App) -> Div {
    let width = game_page_width(window, cx);
    let height = banner::height(window, cx);
    let image = match backdrop(manga, cx) {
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
                .child(name(manga, room, height));
        }
        Backdrop::None => return frame(height).bg(no_art()).child(name(manga, room, height)),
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
        .child(name(manga, room, height))
}

fn frame(height: Pixels) -> Div {
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(height)
        .overflow_hidden()
}

/// The name of the manga at the bottom of the banner, with its original name under it.
fn name(manga: &Manga, room: Room, height: Pixels) -> Div {
    let other = (manga.data.title_romaji.clone()).or(manga.data.title_native.clone());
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
                        .child(manga.data.title.clone()),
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
    h_flex().flex_none().gap_2().child(shelf).child(record)
}

/// How many chapters the user read this time, and the buttons that count them.
fn progress(manga: &Manga) -> Div {
    let data = &manga.data;
    let total = data.chapters;
    let is_one_shot = total == Some(1);
    let label = match total {
        Some(total) => format!("{} / {total}", data.progress),
        None => data.progress.to_string(),
    };
    let (less, more) = (manga.clone(), manga.clone());
    h_flex().flex_none().gap_3().when(!is_one_shot, |this| {
        this.child(
            v_flex()
                .child(
                    div()
                        .text_step(theme::LABEL)
                        .text_color(color(theme::MUTED))
                        .child("Capítulos"),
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
                        Button::new("chapter-less").glassy(),
                        IconName::Minus,
                        STEP_BUTTON,
                    )
                    .tooltip("Um capítulo a menos")
                    .disabled(data.progress == 0)
                    .on_click(move |_, window, cx| count(&less, -1, window, cx)),
                )
                .child(
                    icon_only(
                        Button::new("chapter-more").glassy(),
                        IconName::Plus,
                        STEP_BUTTON,
                    )
                    .tooltip("Li mais um")
                    .disabled(total.is_some_and(|total| data.progress >= total))
                    .on_click(move |_, window, cx| count(&more, 1, window, cx)),
                ),
        )
    })
}

/// Counts a chapter more or less. The first one puts the manga among those being read, and the last
/// one asks whether it was read to its end: only the user records that.
fn count(manga: &Manga, by: i32, window: &mut Window, cx: &mut App) {
    let mut input = manga.data.clone();
    let counted = input.progress.saturating_add_signed(by);
    input.progress = match input.chapters {
        Some(total) => counted.min(total),
        None => counted,
    };
    if input.progress == manga.data.progress {
        return;
    }
    if by > 0 && input.status != Some(MangaStatus::Reading) {
        input.status = Some(MangaStatus::Reading);
        input.started_on = input.started_on.or(Some(Local::now().date_naive()));
    }
    let is_last = by > 0 && input.chapters == Some(input.progress);
    let id = manga.id;
    submit(
        window,
        cx,
        move |api| async move { api.update_manga(id, input).await },
        move |result, window, cx| {
            let Ok(updated) = result else {
                return;
            };
            let edit = crate::edit::Edit::from(updated.clone());
            AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            if is_last {
                WatchForm::open_new_read(&updated, window, cx);
            }
        },
    );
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
                    cx.open_url(&format!("https://anilist.co/manga/{anilist_id}"))
                }),
            ),
            None => menu,
        };
        let menu = match data.mal_id {
            Some(mal_id) => menu.item(
                MenuItem::new("Abrir no MyAnimeList", IconName::ExternalLink)
                    .on_click(move |_, cx| cx.open_url(&mal::page("manga", mal_id))),
            ),
            None => menu,
        };
        let menu = match source.is_some() || data.mal_id.is_some() {
            true => menu.separator(),
            false => menu,
        };
        menu.item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| manga::remove(&removed, window, cx)),
        )
    })
}

/// Takes what AniList says of the manga now, such as how many chapters there are once it ends. Where
/// the user stands with it, and what they wrote, stays.
fn refresh(manga: &Manga, window: &mut Window, cx: &mut App) {
    let (anilist_id, mal_id) = (manga.data.anilist_id, manga.data.mal_id);
    if anilist_id.is_none() && mal_id.is_none() {
        return;
    }
    let (id, mine) = (manga.id, manga.data.clone());
    submit(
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
            input.progress = match input.chapters {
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
    div().pb(SECTION_GAP).child(content)
}

fn synopsis(manga: &Manga) -> Div {
    let text = (manga.data.summary.clone())
        .unwrap_or_else(|| "O AniList não tem sinopse deste mangá.".to_owned());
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

fn notes(manga: &Manga) -> Div {
    section(
        v_flex().gap_3().child(section_title("Anotações")).child(
            div()
                .text_step(theme::BODY)
                .text_color(color(theme::TEXT))
                .whitespace_normal()
                .child(manga.data.notes.clone()),
        ),
    )
}

/// What the manga is, as AniList describes it.
fn facts(manga: &Manga) -> Div {
    let data = &manga.data;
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
                .child("Adicionado só pelo nome, sem dados do AniList nem do MyAnimeList."),
        )
    })
}
