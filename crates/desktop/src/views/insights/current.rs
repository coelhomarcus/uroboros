//! What is being watched and read now, two kinds side by side under the games, each a row of covers with
//! how far the user is, the latest touched first.
use super::{Stats, detail};
use crate::{
    format,
    hint::Hint as _,
    nav::{Group, MediaShelf, Route},
    state::AppState,
    theme::{self, TypeScale as _, color},
    views::{
        media::{Input as _, Media},
        media_count::Unit,
        sequels::{self, Episode},
        up_next::{COVER, GAP},
        wishlist::today,
    },
    widgets::{self, Button, Glassy as _, Shape, frosted, section_title},
};
use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, MediaKind};

/// What a cover of the row shows.
struct Shown {
    id: i64,
    title: String,
    cover_url: Option<String>,
    explicit: bool,
    /// "12/28", or the count alone when nobody knows how many there are. `None` of what has one part
    /// only.
    progress: Option<String>,
    /// The same, said whole under the pointer.
    said: String,
    /// The episode that airs next, or that aired and was not watched.
    next: Option<Next>,
    opens: Route,
}

fn progress(count: u32, total: Option<u32>) -> String {
    match total {
        Some(total) => format!("{count}/{total}"),
        None => count.to_string(),
    }
}

struct Next {
    /// "Ep. 8 sexta", for the room there is.
    short: String,
    /// The same, said whole under the pointer.
    said: String,
    is_out: bool,
}

fn next(anime: &Anime, state: &AppState) -> Option<Next> {
    Some(match sequels::episode(anime, state)? {
        Episode::Out(number) => Next {
            short: format!("Ep. {number} saiu"),
            said: format!("o episódio {number} já saiu"),
            is_out: true,
        },
        Episode::Coming(next) => {
            let airs_on = next.airs_at.with_timezone(&Local).date_naive();
            let day = format::air_day(airs_on, today());
            Next {
                short: format!("Ep. {} {day}", next.number),
                said: format!("o episódio {} sai {day}", next.number),
                is_out: false,
            }
        }
    })
}

/// Those of one kind being watched or read now.
pub(super) fn going_on<M: Media>(stats: &Stats, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let (one, _) = M::GROUP.names();
    let shown = (stats.counted(M::KIND).current.iter())
        .filter_map(|&id| {
            let input = M::find(state, id)?.data();
            let data = input.fields();
            let total = M::total(input);
            Some(Shown {
                id,
                title: data.title.clone(),
                cover_url: data.cover_url.cloned(),
                explicit: data.cover_explicit,
                progress: (total != Some(1)).then(|| progress(data.progress, total)),
                said: match total {
                    Some(1) => MediaShelf::Current.title(M::KIND).to_owned(),
                    _ => Unit::of::<M>(input).progress(data.progress, total),
                },
                next: (M::KIND == MediaKind::Anime)
                    .then(|| next(state.anime(id)?, state))
                    .flatten(),
                opens: M::page(id),
            })
        })
        .collect();
    let title = match M::KIND {
        // Some are watched and some are read: each says which.
        MediaKind::Anime => "Assistindo animes",
        MediaKind::Film => "Assistindo filmes",
        MediaKind::Series => "Assistindo séries",
        MediaKind::Manga => "Lendo mangás",
        MediaKind::Comic => "Lendo quadrinhos",
    };
    section(
        M::GROUP,
        title,
        format!(
            "{} {one} entra aqui ao ir para “{}”.",
            M::GROUP.agree("Um", "Uma"),
            MediaShelf::Current.title(M::KIND)
        ),
        M::on_shelf(MediaShelf::Current),
        shown,
        cx,
    )
}

fn section(
    group: Group,
    title: &'static str,
    empty: String,
    shelf: Route,
    shown: Vec<Shown>,
    cx: &mut App,
) -> Div {
    let tint = color(theme::SUCCESS);
    let icon = |size: Pixels| Icon::new(group.icon()).size(size).text_color(tint);
    let height = Shape::Poster.height(COVER);
    let count = shown.len();
    let heading = h_flex()
        .h(theme::CONTROL_HEIGHT)
        .gap_2()
        .child(icon(px(17.)))
        .child(section_title(title))
        .child(detail(count.to_string()))
        .child(div().flex_1())
        .when(count > 0, |el| {
            el.child(
                // Others share the row: its name would not fit beside the title in a small window.
                widgets::icon_only(Button::new(title).glassy(), IconName::ArrowRight, 28.)
                    .tooltip("Ver todos")
                    .on_click(move |_, _, cx| AppState::navigate(shelf, cx)),
            )
        });
    let body = if shown.is_empty() {
        v_flex()
            .h(height)
            .justify_center()
            .items_center()
            .gap_2()
            .child(icon(px(30.)))
            .child(widgets::block_title("Nada em andamento"))
            .child(detail(empty).text_center())
            .into_any_element()
    } else {
        let covers: Vec<AnyElement> = (shown.into_iter())
            .map(|shown| cover(group, shown, cx).into_any_element())
            .collect();
        div()
            .id(title)
            .overflow_x_scroll()
            .child(h_flex().h(height).gap(GAP).children(covers))
            .into_any_element()
    };
    widgets::panel()
        .flex_none()
        .p_4()
        .gap_3()
        .child(heading)
        .child(body)
}

/// A cover with how far the user is over its head and the next episode on its foot, where one without
/// art has its name, and all of it under the pointer.
fn cover(group: Group, shown: Shown, cx: &mut App) -> impl IntoElement + use<> {
    let pill = || {
        frosted(
            h_flex()
                .absolute()
                .left_1p5()
                .right_1p5()
                .h(px(22.))
                .px_1p5()
                .justify_center()
                .rounded_full(),
        )
        .text_step(theme::LABEL)
        .font_weight(FontWeight::BOLD)
        .text_color(color(theme::STRONG))
    };
    let badge =
        (shown.progress).map(|progress| pill().top_1p5().child(div().truncate().child(progress)));
    let said = match &shown.next {
        Some(next) => format!("{} · {} · {}", shown.title, shown.said, next.said),
        None => format!("{} · {}", shown.title, shown.said),
    };
    let next = (shown.next)
        // Without art, its name is there.
        .filter(|_| shown.cover_url.is_some())
        .map(|next| {
            pill()
                .bottom_1p5()
                // "Ep. 1181 31 dez" takes all the room there is.
                .left_1()
                .right_1()
                .px_1()
                .font_weight(FontWeight::SEMIBOLD)
                .when(next.is_out, |pill| pill.text_color(color(theme::SUCCESS)))
                .child(div().truncate().child(next.short))
        });
    let opens = shown.opens;
    div()
        .id((group.label(), shown.id as u64))
        .relative()
        .flex_none()
        .w(COVER)
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|el| {
            el.shadow(vec![
                BoxShadow::new(px(0.), px(0.), color(theme::ACCENT).opacity(0.35))
                    .blur_radius(px(14.)),
            ])
        })
        .hint(said)
        .child(widgets::poster(
            &shown.title,
            shown.cover_url.as_deref(),
            shown.explicit,
            COVER,
            cx,
        ))
        .children(badge)
        .children(next)
        .on_click(move |_, _, cx| AppState::navigate(opens, cx))
}
