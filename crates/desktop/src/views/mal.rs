//! How MyAnimeList rates an anime or a manga, in a card of its page. Read when the page opens, never
//! kept, so the numbers are those of now.

use gpui_kit::component::h_flex;
use gpui_kit::{prelude::*, *};

use crate::{
    format,
    state::{AppState, Loaded},
    theme::{self, TypeScale as _, color},
    widgets::{fact_card, placeholder},
};

/// The card, when MyAnimeList can be asked and knows what the page shows. Its lines are there from
/// the start, so nothing moves when the numbers come.
pub fn card(is_manga: bool, mal_id: Option<i64>, cx: &App) -> Option<Div> {
    let state = AppState::get(cx);
    let mal_id = mal_id.filter(|_| state.integrations.mal)?;
    let stats = state.mal_stats.get(&(is_manga, mal_id));
    let value = |text: Option<String>| -> AnyElement {
        match stats {
            None | Some(Loaded::Pending) => h_flex()
                .h(theme::CAPTION.line)
                .child(placeholder().w(px(64.)).h(px(12.)))
                .into_any_element(),
            Some(_) => div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::TEXT))
                .child(text.unwrap_or_else(|| "—".into()))
                .into_any_element(),
        }
    };
    let ready = match stats {
        Some(Loaded::Ready(stats)) => Some(*stats),
        _ => None,
    };
    let rows = [
        ("Nota", ready.and_then(|s| s.mean).map(format::score)),
        (
            "Ranking",
            ready.and_then(|s| s.rank).map(|rank| format!("#{rank}")),
        ),
        (
            "Popularidade",
            ready
                .and_then(|s| s.popularity)
                .map(|place| format!("#{place}")),
        ),
        (
            "Membros",
            ready.and_then(|s| s.members).map(format::compact),
        ),
    ];
    Some(
        fact_card("MyAnimeList", None, None).children(rows.into_iter().map(|(label, text)| {
            h_flex()
                .gap_3()
                .child(
                    div()
                        .flex_none()
                        .w(px(96.))
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(label),
                )
                .child(value(text))
        })),
    )
}

/// Its page on MyAnimeList, `kind` being "anime" or "manga".
pub fn page(kind: &str, mal_id: i64) -> String {
    format!("https://myanimelist.net/{kind}/{mal_id}")
}
