//! The genres the user played in a year.
use super::{CARD, Stats, card, charts::heading, detail, stats::rating};
use crate::{
    format,
    hint::Hint as _,
    theme::{self, TypeScale as _, color},
    widgets,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{prelude::*, *};

/// Genres listed; the rest are counted.
const GENRES: usize = 3;

pub(super) fn genres(s: &Stats, width: Pixels) -> Div {
    let tint = color(theme::ACCENT);
    let most = s.genres.first().map_or(1, |g| g.finished).max(1);
    let best = s
        .best_genre()
        .and_then(|g| Some((g.name.clone(), g.average()?)));
    let rows = s.genres.iter().take(GENRES).enumerate().map(|(i, genre)| {
        let line = match genre.average() {
            Some(average) => format!("{} · média {}", genre.finished, rating(average)),
            None => genre.finished.to_string(),
        };
        v_flex()
            .id(("genre", i))
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .text_step(theme::CAPTION)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(genre.name.clone()),
                    )
                    .child(detail(line)),
            )
            .child(widgets::meter(
                genre.finished as f32 / most as f32,
                tint.opacity(0.65),
            ))
            .hint(format!(
                "{} · {}",
                genre.name,
                format::count(genre.finished, "zerado", "zerados")
            ))
    });
    card(width, CARD)
        .child(
            h_flex()
                .justify_between()
                .child(heading(IconName::Tag, "Gêneros", tint))
                .child(detail(format::count(s.genres.len(), "gênero", "gêneros"))),
        )
        .when(s.genres.is_empty(), |el| {
            el.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(detail("Os zerados do ano não dizem seus gêneros.")),
            )
        })
        .child(v_flex().gap_1p5().children(rows))
        .child(div().flex_1())
        .children(best.map(|(name, average)| {
            detail(format!("Mais bem avaliado: {name} · {}", rating(average))).truncate()
        }))
}
