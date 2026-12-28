//! A cover of the wall and a line of the list: the art, and what is said under it.

use std::time::Duration;

use super::*;

/// The name of a column that has none, but keeps its place.
const BLANK: &str = " ";
/// Odd, as its icon is: the strokes of "+" fall on one column of pixels, with as much on each side.
const JOIN_BUTTON: Pixels = px(29.);
const JOIN_ICON: Pixels = px(17.);

/// A cover of a [`wall`]: the name is for the pointer, and under it only what the user made of it.
pub(super) fn bare_cover(tile: Tile, width: Pixels, query: &str, cx: &mut App) -> AnyElement {
    let menu = tile.menu.clone();
    let image = artwork(
        &tile.title,
        tile.cover_url.as_deref(),
        tile.cover_explicit,
        tile.shape,
        width,
        cx,
    );
    let badge = match &tile.details {
        Details::Finished { time, .. } | Details::Done { time, .. } => (*time > 1).then(|| {
            over_art()
                .text_color(color(theme::ACCENT))
                .child(format!("{time}ª vez"))
        }),
        Details::Standing { .. } | Details::Media { .. } => None,
        _ => tile.discount.map(discount_badge),
    };
    let more = match &tile.details {
        Details::Finished { on, .. } | Details::Done { on, .. } => on.map(format::date),
        Details::Standing { finish, .. } => finish.and_then(|(on, _)| on).map(format::date),
        Details::Media {
            medium,
            progress,
            total,
            by_volume,
            done,
            ..
        } => (*progress > 0)
            .then(|| match medium {
                Medium::Anime | Medium::Film | Medium::Series => {
                    format::episodes(*progress, *total)
                }
                Medium::Manga if *by_volume => format::volumes(*progress, *total),
                Medium::Manga => format::chapters(*progress, *total),
                Medium::Comic => format::issues(*progress, *total),
            })
            .or_else(|| done.and_then(|(on, _)| on).map(format::date)),
        // What there is no room for under the cover.
        Details::Wished {
            price,
            was,
            release,
            since,
            ..
        } => (was.as_ref().map(|was| format!("Antes {was}")))
            .or_else(|| price.clone().filter(|_| release.is_some()))
            .or_else(|| since.map(|since| format!("Desde {}", format::date(since)))),
        Details::Account { more, .. } => more.clone(),
        _ => None,
    };
    // The drawing of its system, or its name for one without a drawing.
    let launch = Launch::new(&tile, cx);
    let system = tile.system.map(|system| match system_icon(&system) {
        Some(icon) => icon.flex_none().into_any_element(),
        None if more.is_some() => div()
            .flex_none()
            .child(format!("{system} ·"))
            .into_any_element(),
        None => div().flex_none().child(system).into_any_element(),
    });
    let note = note(&tile.details);
    let related = match &tile.details {
        Details::Related {
            work,
            shelf,
            is_adding,
        } => Some((work.clone(), *shelf, *is_adding)),
        _ => None,
    };
    let is_adding = related.as_ref().is_some_and(|(.., is_adding)| *is_adding);
    let join = match &tile.details {
        Details::Account {
            join: Some(join),
            id,
            ..
        } => Some((*join, id.clone())),
        _ => None,
    };
    // Stars and shelves sit under the middle of the cover; the line of a wish is read from the left.
    let is_centered = !matches!(tile.details, Details::Wished { .. });
    let (owned, plus) = match &tile.details {
        Details::Wished { owned, plus, .. } => (owned.clone(), plus.clone()),
        _ => (None, None),
    };
    let height = tile.shape.height(width);
    let searching = !query.trim().is_empty();
    let title = crate::widgets::highlight(tile.title, query);
    let shade = color(theme::BACKGROUND);
    motion::draw(move |window, cx| {
        window.with_id(tile.key.clone(), |window| {
            let (pointer, hover, press) = motion::pointer(window, cx);
            let focus = window
                .use_keyed_state("keyboard", cx, |_, cx| cx.focus_handle().tab_stop(true))
                .read(cx)
                .clone();
            let focused = focus.is_focused(window);
            let unit = motion::distance(cx, 1.);
            let is_over = pointer.read(cx).over || focused;
            let (was_over, shine) =
                motion::changed("shine", is_over, Duration::from_millis(620), window, cx);
            // Light crosses the cover once when it is reached, and not when it is left.
            let shine = (was_over == Some(false) && !cx.reduce_motion()).then_some(shine);
            let keyboard = launch.clone();
            let bounds = launch.source.clone();
            menu.on(tile.key.clone(), move |is_open| {
                let amount = if is_open || focused || is_adding {
                    1.
                } else {
                    hover
                };
                let caption = if searching { 1. } else { amount };
                let lift = unit * (press * 2. - amount * 3.);
                let zoom = if unit == px(0.) {
                    0.
                } else {
                    0.045 * amount - 0.05 * press
                };
                motion::track(v_flex().id(tile.key), pointer)
                    .track_focus(&focus)
                    .on_key_down(move |event, w, cx| {
                        if event.keystroke.key == "enter" {
                            cx.stop_propagation();
                            keyboard.open(w, cx);
                        }
                    })
                    .flex_none()
                    .w(width)
                    .gap(WALL_NOTE_GAP)
                    .cursor_pointer()
                    .on_click(move |_, window, cx| launch.open(window, cx))
                    .child(
                        div()
                            .relative()
                            .w(width)
                            .h(height)
                            // Zoom the rounded frame, art and outline together. A rectangular
                            // overflow clip would leave square slivers around the outline. Only
                            // this moves: were the tile to rise with it, its lower edge would leave
                            // the pointer that is on it, fall back under it, and never settle.
                            .child(
                                div()
                                    .absolute()
                                    .left(width * (-zoom / 2.))
                                    .top(height * (-zoom / 2.) + lift)
                                    .w(width * (1. + zoom))
                                    .h(height * (1. + zoom))
                                    .rounded(theme::RADIUS)
                                    .when(amount > 0., |el| {
                                        el.shadow(vec![
                                            BoxShadow::new(
                                                px(0.),
                                                px(6.) * amount,
                                                color(theme::BACKGROUND).opacity(0.65 * amount),
                                            )
                                            .blur_radius(px(14.) * amount),
                                            BoxShadow::new(
                                                px(0.),
                                                px(0.),
                                                color(theme::ACCENT).opacity(0.26 * amount),
                                            )
                                            .blur_radius(px(20.) * amount),
                                        ])
                                    })
                                    .child(image.absolute().inset_0().size_full())
                                    .children(shine.map(|t| motion::sweep(t, 0.2)))
                                    .child(crate::menu::measure(bounds))
                                    .child(
                                        h_flex()
                                            .absolute()
                                            .top_2()
                                            .left_2()
                                            .right_2()
                                            .gap_1()
                                            .children(badge)
                                            .children(plus.clone().map(plus_badge))
                                            .children(
                                                (related.as_ref())
                                                    .and_then(|(_, shelf, _)| *shelf)
                                                    .map(standing_badge),
                                            ),
                                    )
                                    .children(
                                        owned
                                            .clone()
                                            .map(|on| owned_badge(on).absolute().top_2().right_2()),
                                    )
                                    .child(
                                        div()
                                            // Without an id GPUI never repaints it when the pointer leaves.
                                            .id("shade")
                                            .absolute()
                                            .inset_0()
                                            .rounded(theme::RADIUS)
                                            .border_2()
                                            .border_color(accent_outline().opacity(amount))
                                            .bg(linear_gradient(
                                                180.,
                                                linear_color_stop(shade.opacity(0.1), 0.3),
                                                linear_color_stop(shade.opacity(0.95), 0.85),
                                            ))
                                            .opacity(caption),
                                    ),
                            )
                            // Outside the frame that grows: in it, the lines of the name would be
                            // broken again at every width on the way, and its words jump between
                            // them. It only fades, since text moves by whole pixels.
                            .child(
                                v_flex()
                                    .id("name")
                                    .absolute()
                                    .inset_0()
                                    .justify_end()
                                    .px_2p5()
                                    .py_2()
                                    .opacity(caption)
                                    // The name of one that is related stands under it already.
                                    .children((related.as_ref()).filter(|_| amount > 0.).map(
                                        |(work, shelf, is_adding)| {
                                            related_action(work, shelf.is_some(), *is_adding)
                                        },
                                    ))
                                    .when(related.is_none(), |this| {
                                        this.child(
                                            div()
                                                .text_step(theme::CAPTION)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(color(theme::STRONG))
                                                .line_clamp(3)
                                                .text_ellipsis()
                                                .child(title),
                                        )
                                    })
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .gap_1p5()
                                            .text_step(theme::LABEL)
                                            .text_color(color(theme::TEXT))
                                            .children(system)
                                            .children(
                                                more.map(|more| div().truncate().child(more)),
                                            ),
                                    ),
                            )
                            .children(join.filter(|_| amount > 0.).map(|(join, id)| {
                                // As far from the edges of the frame that grew as a badge is.
                                join_button(join, id)
                                    .absolute()
                                    .top((px(8.) + lift - height * (zoom / 2.)).round())
                                    .right((px(8.) - width * (zoom / 2.)).round())
                                    .opacity(amount)
                            })),
                    )
                    .child(match &related {
                        Some((work, ..)) => related_note(work),
                        None => h_flex()
                            .h(CARD_DETAILS)
                            .when(is_centered, |this| this.justify_center())
                            .text_step(theme::LABEL)
                            .text_color(color(theme::MUTED))
                            .children(note),
                    })
            })
        })
    })
    .into_any_element()
}

/// What is said under a cover of a wall: the stars of a finished game or where it stands, and the
/// wishlists of a wished one, with the date it comes out or else its price.
pub(super) fn note(details: &Details) -> Option<Div> {
    match details {
        Details::Finished { on, rating, .. } => Some(finish_note(*on, *rating)),
        Details::Done {
            medium, on, rating, ..
        } => Some(done_note(*medium, *on, *rating)),
        Details::Media {
            medium,
            shelf,
            progress,
            total,
            done,
            is_named,
            ..
        } => {
            // Being watched or read says more than how the last time went, and how far it got most.
            if let Some(current) = shelf.filter(|shelf| shelf.is_current) {
                return Some(match total {
                    // Of one part only, there is no count to tell.
                    Some(1) => current.badge(),
                    _ => progress_note(current, *progress, *total),
                });
            }
            let shelf = shelf.filter(|_| *is_named);
            (done.map(|(on, rating)| done_note(*medium, on, rating)))
                .or_else(|| shelf.map(Shelf::badge))
        }
        Details::ToPlay { time, .. } => time.clone().map(time_note),
        // It says more, under a cover that is not of a wall: `related_note`.
        Details::Related { .. } => None,
        Details::Account {
            state,
            is_in_catalogue,
            ..
        } => Some(account_note(state.clone(), *is_in_catalogue)),
        Details::Standing {
            status,
            finish,
            is_named,
        } => {
            let status = status.filter(|_| *is_named);
            // A replay going on says more than how the last one went.
            (status.filter(|status| matches!(status, GameStatus::Playing | GameStatus::Ongoing)))
                .map(status_badge)
                .or_else(|| finish.map(|(on, rating)| finish_note(on, rating)))
                .or_else(|| status.map(status_badge))
        }
        Details::Wished {
            price, release, on, ..
        } => {
            let logos = (on.iter()).map(|platform| platform_icon(*platform).size_3().flex_none());
            // Better its name than a logo alone.
            let name = match on.as_slice() {
                [platform] => Some(format::platform(*platform).to_owned()),
                _ => None,
            };
            let text = release.clone().or_else(|| price.clone()).or(name);
            Some(h_flex().min_w_0().gap_1p5().children(logos).children(
                text.map(|text| div().truncate().text_color(color(theme::TEXT)).child(text)),
            ))
        }
    }
}

/// Under a work tied to another: what it is to it, its name and what it is by itself.
fn related_note(work: &RelatedWork) -> Div {
    v_flex()
        .min_w_0()
        .pt_0p5()
        .child(
            div()
                .truncate()
                .text_step(theme::LABEL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::ACCENT))
                .child(format::relation(work.relation)),
        )
        .child(
            div()
                .text_step(theme::CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::STRONG))
                .line_clamp(2)
                .text_ellipsis()
                .child(work.title.clone()),
        )
        .child(
            div()
                .truncate()
                .text_step(theme::LABEL)
                .text_color(color(theme::MUTED))
                .child(related::details(work)),
        )
}

/// Over the cover of a work tied to another, under the pointer: where a click on it goes, and the
/// way into the catalogue for one that is not there.
fn related_action(work: &RelatedWork, is_mine: bool, is_adding: bool) -> Div {
    let (kind, anilist_id, mal_id) = (work.work.kind(), work.anilist_id, work.mal_id);
    let (icon, label) = match is_adding {
        true => (IconName::LoaderCircle, "Adicionando…"),
        false => (IconName::Plus, MediaShelf::Planning.title(kind)),
    };
    let (goes, way) = match is_mine {
        true => ("Abrir a página", IconName::ArrowRight),
        false => ("Ver no AniList", IconName::ExternalLink),
    };
    let glow = color(theme::BACKGROUND).blend(color(theme::PRIMARY).opacity(theme::glow()));
    v_flex()
        .gap_2()
        .child(
            h_flex()
                .justify_center()
                .gap_1p5()
                .text_step(theme::LABEL)
                .text_color(color(theme::TEXT))
                .child(goes)
                .child(Icon::new(way).size_3().flex_none()),
        )
        .when(!is_mine, |this| {
            this.child(
                h_flex()
                    .id("add-related")
                    .w_full()
                    .h(px(30.))
                    .justify_center()
                    .gap_1p5()
                    .rounded(theme::RADIUS_SM)
                    .border_1()
                    .border_color(accent_outline())
                    .bg(glow)
                    .text_step(theme::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(theme::STRONG))
                    .hover(|this| this.bg(glow.blend(color(theme::STRONG).opacity(0.12))))
                    .child(Icon::new(icon).size(px(15.)).flex_none())
                    .child(label)
                    .on_click(move |_, window, cx| {
                        // The cover it is on opens the work.
                        cx.stop_propagation();
                        related::add_one(kind, anilist_id, mal_id, window, cx);
                    }),
            )
        })
}

/// Where the user stands with it, over its art.
fn standing_badge(shelf: Shelf) -> Div {
    over_art()
        .text_color(color(theme::STRONG))
        .child(Icon::new(shelf.icon).size_3().text_color(shelf.tint))
        .child(shelf.label)
}

/// What the account says of a game, ticked once the catalogue has it.
pub(super) fn account_note(state: String, is_in_catalogue: bool) -> Div {
    h_flex()
        .min_w_0()
        .gap_1p5()
        .when(is_in_catalogue, |this| {
            this.child(
                Icon::new(IconName::CircleCheck)
                    .size_3()
                    .flex_none()
                    .text_color(color(theme::SUCCESS)),
            )
        })
        .child(div().truncate().child(state))
}

/// Over any art, so it is not of glass. What it is on keeps its own click.
pub(super) fn join_button(join: Join, (platform, id): (Platform, String)) -> Stateful<Div> {
    div()
        .id("join")
        .flex()
        .flex_none()
        .size(JOIN_BUTTON)
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SM)
        .cursor_pointer()
        .bg(color(theme::BACKGROUND).opacity(0.88))
        .text_color(color(theme::STRONG))
        .hover(|this| {
            this.bg(color(theme::BACKGROUND).blend(color(theme::PRIMARY).opacity(theme::glow())))
        })
        .hint(join.label())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            join.run(platform, &id, window, cx);
        })
        .child(Icon::new(join.icon()).size(JOIN_ICON))
}

/// The stars it got, or when it was finished for one without any.
pub(super) fn finish_note(on: Option<NaiveDate>, rating: Option<u8>) -> Div {
    match rating {
        Some(rating) => stars(rating, WALL_STAR),
        None => finished_badge(on.map_or_else(|| "Zerado".to_owned(), format::date)),
    }
}

/// The stars it got, or when it was seen to its end for one without any.
pub(super) fn done_note(medium: Medium, on: Option<NaiveDate>, rating: Option<u8>) -> Div {
    match rating {
        Some(rating) => stars(rating, WALL_STAR),
        None => done_badge(on.map_or_else(|| medium.done().to_owned(), format::date)),
    }
}

pub(super) fn done_badge(text: String) -> Div {
    h_flex()
        .flex_none()
        .gap_1p5()
        .text_step(theme::LABEL)
        .text_color(color(theme::TEXT))
        .child(
            Icon::new(IconName::CircleCheck)
                .size(px(14.))
                .text_color(color(theme::SUCCESS)),
        )
        .child(text)
}

/// How far into it the user is, "5/28", in the colour of its shelf.
pub(super) fn progress_note(shelf: Shelf, progress: u32, total: Option<u32>) -> Div {
    let text = match total {
        Some(total) => format!("{progress}/{total}"),
        None => progress.to_string(),
    };
    h_flex()
        .flex_none()
        .gap_1p5()
        .text_color(color(theme::TEXT))
        .child(Icon::new(shelf.icon).size_3().text_color(shelf.tint))
        .child(text)
}

pub(super) fn finished_badge(text: String) -> Div {
    h_flex()
        .flex_none()
        .gap_1p5()
        .text_step(theme::LABEL)
        .text_color(color(theme::TEXT))
        .child(
            Icon::new(IconName::Trophy)
                .size(px(14.))
                .text_color(color(theme::GOLD)),
        )
        .child(text)
}

pub(super) fn time_note(text: String) -> Div {
    h_flex()
        .flex_none()
        .gap_1()
        .child(Icon::new(IconName::Clock).size_3())
        .child(text)
}

pub(super) fn replay(time: usize) -> Option<Div> {
    (time > 1).then(|| tag(format!("{time}ª vez")).text_color(color(theme::ACCENT)))
}

/// A mark that stands on a cover, dark enough to be read over any art.
fn over_art() -> Div {
    h_flex()
        .flex_none()
        .gap_1()
        .px_1p5()
        .py_0p5()
        .rounded(theme::RADIUS_XS)
        .bg(color(theme::BACKGROUND).opacity(0.88))
        .text_step(theme::LABEL)
        .font_weight(FontWeight::SEMIBOLD)
}

/// That the user already has a wished game, and where, said where the eye goes first.
pub(super) fn owned_badge(on: String) -> Stateful<Div> {
    over_art()
        .id(SharedString::from(format!("owned-{on}")))
        .text_color(color(theme::SUCCESS))
        .child(Icon::new(IconName::Check).size_3())
        .child("Já tem")
        .hint(format!("Você já tem esse jogo: {on}"))
}

/// The wishlists a game is on. Two names do not fit in a column: then only the logos say it.
pub(super) fn wished_on(on: &[Platform]) -> Div {
    let is_named = on.len() < 2;
    h_flex()
        .flex_none()
        .gap_1()
        .children((on.iter()).map(|platform| platform_tag(*platform, is_named)))
}

pub(super) fn list_score(rating: Option<u8>) -> Div {
    h_flex().gap_2().map(|el| match rating {
        Some(n) => el.child(stars(n, px(14.))).child(
            div()
                .text_color(color(theme::TEXT))
                .font_weight(FontWeight::SEMIBOLD)
                .child(n.to_string()),
        ),
        None => el.child("—"),
    })
}

pub(super) fn list_heading(details: &Details) -> impl IntoElement + use<> {
    let names = match details {
        // Never in a list.
        Details::Related { .. } => return div(),
        Details::Finished { .. } => ["Plataforma", "Terminado em", "Duração", "Nota"],
        Details::ToPlay { .. } => ["Plataforma", "Tempo para zerar", "Lançamento", ""],
        Details::Standing { .. } => ["Plataforma", "Situação", "Zerado em", "Nota"],
        Details::Wished { .. } => ["Lista", "Preço", "Lançamento", "Desejado desde"],
        Details::Media { medium, .. } => [
            medium.kind(),
            "Situação",
            medium.parts().unwrap_or(medium.done_on()),
            "Nota",
        ],
        Details::Done { medium, .. } => [medium.kind(), medium.done_on(), "Duração", "Nota"],
        Details::Account { id, .. } => match id.0 {
            Platform::Steam => [BLANK, "Tempo de jogo", "Data", BLANK],
            Platform::Playstation => ["Plataforma", "Tempo de jogo", "Data", "Troféus"],
            Platform::Vndb => [BLANK, "Situação", "Data", "Nota"],
        },
    };
    let (kind_icon, kind) = match details {
        Details::Media { medium, .. } | Details::Done { medium, .. } => medium.noun(),
        _ => (IconName::Gamepad2, "Jogo"),
    };
    h_flex()
        .h(LIST_HEADING)
        .px_3()
        .pb_2()
        .gap_4()
        .font_weight(FontWeight::SEMIBOLD)
        .text_step(theme::LABEL)
        .text_color(color(theme::MUTED))
        .child(
            h_flex()
                .flex_1()
                .gap_2()
                .child(Icon::new(kind_icon).size_3())
                .child(kind),
        )
        .children(
            names
                .into_iter()
                .filter(|name| !name.is_empty())
                .map(|name| {
                    if name == BLANK {
                        return div().flex_none().w(COLUMN);
                    }
                    let icon = match name {
                        "Nota" => IconName::Star,
                        "Situação" | "Lista" => IconName::Layers,
                        "Plataforma" => IconName::Gamepad2,
                        // That of what the list is of: a TV for anime, a book for manga.
                        "Formato" => kind_icon,
                        "Editora" | "Produção" | "Canal" => IconName::Building2,
                        "Episódios" | "Capítulos" | "Edições" => IconName::ListOrdered,
                        "Duração" | "Tempo para zerar" | "Tempo de jogo" => IconName::Clock,
                        "Troféus" => IconName::Trophy,
                        "Preço" => IconName::Gift,
                        _ => IconName::Calendar,
                    };
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .w(COLUMN)
                        .child(Icon::new(icon).size_3())
                        .child(name)
                }),
        )
        .when(matches!(details, Details::Account { .. }), |this| {
            this.child(div().flex_none().w(JOIN_BUTTON))
        })
}

pub(super) fn row(tile: Tile, query: &str, cx: &mut App) -> impl IntoElement + use<> {
    let menu = tile.menu.clone();
    let cell = || {
        h_flex()
            .flex_none()
            .w(COLUMN)
            .text_step(theme::CAPTION)
            .text_color(color(theme::MUTED))
    };
    let title = crate::widgets::highlight(tile.title.clone(), query);
    let height = row_height(tile.shape);
    let image = artwork(
        &tile.title,
        tile.cover_url.as_deref(),
        tile.cover_explicit,
        tile.shape,
        row_picture(tile.shape),
        cx,
    );
    let launch = Launch::new(&tile, cx);
    let bounds = launch.source.clone();
    motion::draw(move |w, cx| {
        w.with_id(tile.key.clone(), |w| {
            let (pointer, hover, press) = motion::pointer(w, cx);
            let focus = w
                .use_keyed_state("keyboard", cx, |_, cx| cx.focus_handle().tab_stop(true))
                .read(cx)
                .clone();
            let focused = focus.is_focused(w);
            let keyboard = launch.clone();
            menu.on(tile.key.clone(), move |is_open| {
                motion::track(h_flex().id(tile.key), pointer)
                    .track_focus(&focus)
                    .on_key_down(move |event, w, cx| {
                        if event.keystroke.key == "enter" {
                            cx.stop_propagation();
                            keyboard.open(w, cx);
                        }
                    })
                    .h(height)
                    .px_3()
                    .gap_4()
                    .rounded(theme::RADIUS_LG)
                    .border_1()
                    .border_color(color(theme::STRONG).opacity(0.075 + hover * 0.12))
                    .cursor_pointer()
                    .bg(color(theme::STRONG).opacity(0.035 + hover * 0.055 + press * 0.04))
                    .on_click(move |_, window, cx| launch.open(window, cx))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_4()
                            .child(image.child(crate::menu::measure(bounds)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(color(theme::STRONG))
                                                    .child(title),
                                            )
                                            .children(match &tile.details {
                                                Details::Wished {
                                                    owned: Some(on), ..
                                                } => Some(owned_badge(on.clone())),
                                                _ => None,
                                            }),
                                    )
                                    .children(tile.developer.map(|developer| {
                                        div()
                                            .truncate()
                                            .text_step(theme::LABEL)
                                            .text_color(color(theme::MUTED))
                                            .child(developer)
                                    })),
                            ),
                    )
                    .child(
                        cell()
                            .gap_2()
                            .children(tile.system.map(system_tag))
                            .children(match &tile.details {
                                Details::Wished {
                                    plus: Some(plus), ..
                                } => Some(plus_badge(plus.clone())),
                                _ => None,
                            })
                            .children(match &tile.details {
                                Details::Wished { on, .. } => Some(wished_on(on)),
                                Details::Finished { time, .. } | Details::Done { time, .. } => {
                                    replay(*time)
                                }
                                _ => None,
                            })
                            .children(
                                // The wishes have it beside the price.
                                (tile.discount)
                                    .filter(|_| !matches!(tile.details, Details::Wished { .. }))
                                    .map(discount_badge),
                            ),
                    )
                    .map(|this| match tile.details {
                        Details::Related { .. } => this,
                        Details::Finished {
                            on, days, rating, ..
                        }
                        | Details::Done {
                            on, days, rating, ..
                        } => this
                            .child(cell().children(on.map(format::date)))
                            .child(cell().children(days.map(format::days)))
                            .child(cell().child(list_score(rating))),
                        Details::Media {
                            medium,
                            shelf,
                            progress,
                            total,
                            done,
                            ..
                        } => {
                            let standing = (shelf.map(Shelf::badge))
                                .or_else(|| done.map(|_| done_badge(medium.done().into())));
                            let count = match total {
                                _ if medium.parts().is_none() => (done.and_then(|(on, _)| on))
                                    .map_or_else(|| "—".into(), format::date),
                                // Recording it to its end starts the count over: all of it, then.
                                Some(total) if shelf.is_none() && done.is_some() => {
                                    format!("{total}/{total}")
                                }
                                Some(total) => format!("{progress}/{total}"),
                                None if progress > 0 => progress.to_string(),
                                None => "—".into(),
                            };
                            this.child(
                                cell()
                                    .when(standing.is_none(), |el| el.child("—"))
                                    .children(standing),
                            )
                            .child(cell().child(count))
                            .child(cell().child(list_score(done.and_then(|(_, r)| r))))
                        }
                        Details::ToPlay { time, released } => this
                            .child(cell().children(time.map(time_note)))
                            .child(cell().children(released.map(format::date))),
                        Details::Standing { status, finish, .. } => {
                            let (finished_on, rating) = finish.unwrap_or_default();
                            let standing = (status.map(status_badge))
                                .or_else(|| finish.map(|_| finished_badge("Zerado".to_owned())));
                            this.child(
                                cell()
                                    .when(standing.is_none(), |el| el.child("—"))
                                    .children(standing),
                            )
                            .child(
                                cell().child(
                                    finished_on.map(format::date).unwrap_or_else(|| "—".into()),
                                ),
                            )
                            .child(cell().child(list_score(rating)))
                        }
                        Details::Account {
                            state,
                            on,
                            score,
                            is_in_catalogue,
                            join,
                            id,
                            ..
                        } => {
                            let date = on.map_or_else(|| "—".to_owned(), format::date);
                            this.child(cell().child(account_note(state, is_in_catalogue)))
                                .child(cell().child(date))
                                .child(cell().children(score))
                                .child(
                                    div()
                                        .flex_none()
                                        .size(JOIN_BUTTON)
                                        .children(join.map(|join| join_button(join, id))),
                                )
                        }
                        Details::Wished {
                            price,
                            release,
                            since,
                            ..
                        } => this
                            .child(
                                cell()
                                    .gap_2()
                                    .text_color(color(theme::TEXT))
                                    .children(price)
                                    .children(tile.discount.map(discount_badge)),
                            )
                            .child(cell().children(release))
                            .child(cell().children(since.map(format::date))),
                    })
                    .when(is_open || focused, |this| this.bg(sheen()))
            })
        })
    })
}
