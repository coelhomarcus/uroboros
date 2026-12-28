//! The galleries: every image the user added to the games, the anime, the manga or the comics, each in its own
//! tab, or to all of them, opened from the profile. The latest first and by month, as large as the
//! window lets them be. One opens in the viewer, as large as it goes; they are narrowed down to those
//! of one title, and that of everything to one of the groups too.

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{GalleryImage, GalleryOwner, Screenshot};

use crate::{
    format,
    hint::Hint as _,
    menu::{Dropdown, Menu, MenuItem},
    nav::{Group, Route},
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        gallery::{self, Album, Source},
        tiles::PAGE_PADDING,
    },
    widgets::{self, Button, Glassy as _, empty_state},
};

/// The narrowest a screenshot is on the wall; more fit as the window grows.
const NARROWEST: Pixels = px(260.);
const GAP: Pixels = px(14.);
const EVERYTHING: &str = "Todas as capturas";
/// Under each: what it is of, and when it came.
const CAPTION: Pixels = px(44.);

/// The gallery of `group`, or that of everything.
pub fn render(group: Option<Group>, w: &mut Window, cx: &mut App) -> AnyElement {
    let whole = group.map_or(Album::All, Album::Of);
    let key = group.map_or(Group::ALL.len(), |group| group as usize);
    let filter = w.use_keyed_state(("gallery-filter", key), cx, |_, _| whole);
    let mut shown = *filter.read(cx);
    let mut album = gallery::album(shown, cx);
    if album.is_empty() {
        // One whose images are all gone shows everything again.
        shown = whole;
        album = gallery::album(shown, cx);
    }
    let source = Source::Album(shown);
    let room = w.viewport_size().width - PAGE_PADDING * 2. - theme::SCROLL_GUTTER;
    let columns = ((room + GAP) / (NARROWEST + GAP)).floor().max(1.) as usize;
    let width = ((room - GAP * (columns as f32 - 1.)) / columns as f32).floor();
    let height = (width * 9. / 16.).floor();

    let head = head(album.len(), group, shown, filter, cx);
    if album.is_empty() {
        return v_flex()
            .size_full()
            .child(div().px(PAGE_PADDING).child(head))
            .child(empty_state(
                IconName::Camera,
                "Nenhuma captura ainda",
                format!(
                    "Elas entram pela engrenagem da página de {}, ou arrastando imagens até ela.",
                    group.map_or("cada um".to_owned(), |group| {
                        format!("{} {}", group.agree("um", "uma"), group.names().0)
                    })
                ),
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
    let scroll = crate::nav::scroll_of(group.map_or(Route::Captures, Route::Gallery), cx);
    div()
        .relative()
        .size_full()
        .child(
            v_flex()
                .id(("gallery-page", key))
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

/// "3 jogos, 1 anime e 2 mangás": of how many of each there are images.
fn of_what(owners: &[GalleryOwner]) -> String {
    let mut parts: Vec<String> = (Group::ALL.into_iter())
        .filter_map(|group| {
            let count = (owners.iter())
                .filter(|owner| Group::of(**owner) == group)
                .count();
            let (one, many) = group.names();
            (count > 0).then(|| format::count(count, one, many))
        })
        .collect();
    match parts.pop() {
        Some(last) if parts.is_empty() => last,
        Some(last) => format!("{} e {last}", parts.join(", ")),
        None => String::new(),
    }
}

/// The name of the page, how many images there are and of what, and the menu that narrows them down.
fn head(
    count: usize,
    within: Option<Group>,
    shown: Album,
    filter: Entity<Album>,
    cx: &mut App,
) -> Div {
    let state = AppState::get(cx);
    let mut owners: Vec<GalleryOwner> = (state.library.gallery.iter())
        .map(|image| image.owner)
        .filter(|owner| within.is_none_or(|group| Group::of(*owner) == group))
        .collect();
    owners.sort_unstable();
    owners.dedup();
    let mut named: Vec<(GalleryOwner, String)> = (owners.iter())
        .filter_map(|owner| Some((*owner, state.title_of(*owner)?.to_owned())))
        .collect();
    named.sort_by_key(|(_, title)| format::fold(title));
    let every = |group: Group| {
        format!(
            "{} {}",
            group.agree("Todos os", "Todas as"),
            group.names().1
        )
    };
    let (label, icon) = match shown {
        Album::All => (EVERYTHING.to_owned(), IconName::LayoutGrid),
        Album::Of(_) if within.is_some() => (EVERYTHING.to_owned(), IconName::LayoutGrid),
        Album::Of(group) => (every(group), group.icon()),
        Album::One(owner) => (
            state.title_of(owner).unwrap_or_default().to_owned(),
            Group::of(owner).icon(),
        ),
    };
    let captures = format::count(count, "captura", "capturas");
    let details = match shown {
        Album::One(_) => captures,
        Album::Of(_) if owners.is_empty() => captures,
        Album::Of(group) => {
            owners.retain(|owner| Group::of(*owner) == group);
            format!("{captures} de {}", of_what(&owners))
        }
        Album::All if owners.is_empty() => captures,
        Album::All => format!("{captures} de {}", of_what(&owners)),
    };
    let has_any = !named.is_empty();
    let picker = Dropdown::new(
        "gallery-of",
        move |is_open| {
            Button::new("gallery-of-button")
                .icon(icon)
                .label(label.clone())
                .dropdown_caret(true)
                .glassy_open(is_open)
        },
        move |_, _| {
            let pick = |album: Album| {
                let filter = filter.clone();
                move |_: &mut Window, cx: &mut App| {
                    filter.update(cx, |shown, cx| {
                        *shown = album;
                        cx.notify();
                    })
                }
            };
            let line = |label: String, icon, album: Album| {
                MenuItem::new(label, icon)
                    .checked(shown == album)
                    .on_click(pick(album))
            };
            let menu = Menu::new().min_w(px(240.)).item(line(
                EVERYTHING.into(),
                IconName::LayoutGrid,
                within.map_or(Album::All, Album::Of),
            ));
            // Each group under a line of its own, which has them all: where there is only one, the
            // line over it is that.
            Group::ALL.into_iter().fold(menu, |menu, group| {
                let mut of_group = (named.iter())
                    .filter(|(owner, _)| Group::of(*owner) == group)
                    .peekable();
                if of_group.peek().is_none() {
                    return menu;
                }
                let menu = menu.separator().when(within.is_none(), |menu| {
                    menu.item(line(every(group), group.icon(), Album::Of(group)))
                });
                of_group.fold(menu, |menu, (owner, title)| {
                    let owner = *owner;
                    menu.item(
                        line(title.clone(), group.icon(), Album::One(owner))
                            .picture(move |cx| widgets::owner_icon(owner, px(16.), cx)),
                    )
                })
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
        .when(has_any, |el| el.child(picker))
}

/// A screenshot of the wall, over what it is of and when it came. A click opens the viewer at it.
fn card(
    index: usize,
    image: &GalleryImage,
    shot: &Screenshot,
    source: &Source,
    width: Pixels,
    height: Pixels,
    cx: &mut App,
) -> Div {
    let owner = image.owner;
    let title = (AppState::get(cx).title_of(owner))
        .unwrap_or_default()
        .to_owned();
    let added = image.added_at.with_timezone(&Local);
    let note = image.note.clone();
    let id = image.id as u64;
    let source = source.clone();
    let icon = widgets::owner_icon(owner, px(16.), cx);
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
                        .on_click(move |_, _, cx| AppState::open_owner(owner, cx))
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

#[cfg(test)]
mod tests {
    use super::{GalleryOwner, of_what};

    #[test]
    fn says_of_how_many_of_each_there_are_images() {
        let (game, anime) = (GalleryOwner::Game, GalleryOwner::Anime);
        assert_eq!(of_what(&[game(1)]), "1 jogo");
        assert_eq!(of_what(&[game(1), anime(1), anime(2)]), "1 jogo e 2 animes");
        assert_eq!(
            of_what(&[
                game(1),
                anime(1),
                GalleryOwner::Manga(1),
                GalleryOwner::Comic(1),
                GalleryOwner::Film(1),
                GalleryOwner::Series(1),
                GalleryOwner::Series(2)
            ]),
            "1 jogo, 1 anime, 1 mangá, 1 quadrinho, 1 filme e 2 séries"
        );
    }
}
