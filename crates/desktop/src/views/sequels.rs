//! What is coming of an anime: when the next episode airs, on its page, and the next season, offered
//! when one is recorded as watched. It enters the catalogue only with a click.

use chrono::{Local, Utc};
use gpui_kit::component::v_flex;
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, MediaKind, NextEpisode, Sequel};

use super::related;
use crate::{
    anime_news::{mine, sequel_cover},
    format,
    state::{AppState, flatten, in_main_window},
    theme::{self, TypeScale as _, color},
    toast,
    views::wishlist::today,
    widgets::fact_card,
};

/// What the user has to watch of an anime, or when there will be more.
pub enum Episode {
    /// The last one that aired, which the user has not counted.
    Out(u32),
    Coming(NextEpisode),
}

/// Of an anime the user is watching.
pub fn episode(anime: &Anime, state: &AppState) -> Option<Episode> {
    let outlook = state.outlooks.get(&anime.id)?;
    let now = Utc::now();
    let coming = outlook.coming(now);
    let last = outlook
        .aired_by(now)
        .filter(|aired| *aired > anime.data.progress);
    // One that ended has nothing left to wait for, and how far the user is says the rest.
    let is_airing = outlook.next_episode.is_some();
    last.filter(|_| is_airing)
        .map(Episode::Out)
        .or(coming.map(Episode::Coming))
}

/// When the next episode airs, among what an anime is.
pub fn next_episode(id: i64, cx: &App) -> Option<Div> {
    let next = (AppState::get(cx).outlooks.get(&id)?).coming(Utc::now())?;
    let when = format::air_time(next.airs_at.with_timezone(&Local), today());
    Some(
        fact_card("Próximo episódio", None, None).child(
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_step(theme::BODY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(theme::STRONG))
                        .child(format!("Episódio {}", next.number)),
                )
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(format!("Sai {when}")),
                ),
        ),
    )
}

/// Offers what goes on from an anime just recorded as watched, unless it is in the catalogue. One
/// added with its record is not known yet, so AniList is asked.
pub fn offer(id: i64, cx: &mut App) {
    let state = AppState::get(cx);
    if let Some(outlook) = state.outlooks.get(&id) {
        return show_offer(outlook.sequels.clone(), cx);
    }
    let data = state.anime(id).map(|anime| &anime.data);
    let is_known = data.is_some_and(|data| data.anilist_id.is_some() || data.mal_id.is_some());
    let Some(api) = state.api().filter(|_| is_known) else {
        return;
    };
    let request = api.spawn(move |api| api.anime_outlook(vec![id]));
    cx.spawn(async move |cx| {
        // Nobody asked for it, so a failure says nothing.
        let found = flatten(request.await)
            .ok()
            .and_then(|found| found.into_iter().next());
        if let Some(outlook) = found {
            cx.update(|cx| show_offer(outlook.sequels, cx));
        }
    })
    .detach();
}

fn show_offer(sequels: Vec<Sequel>, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(sequel) = (sequels.into_iter()).find(|sequel| mine(sequel, state).is_none()) else {
        return;
    };
    let message = toast::Message::new(sequel.title.clone())
        .label("Tem continuação")
        .detail(related::stands(
            MediaKind::Anime,
            Some(sequel.stage),
            sequel.starts,
        ))
        .covers([sequel_cover(&sequel)]);
    in_main_window(cx, |window, cx| {
        toast::offer(
            message,
            "Quero assistir",
            move |window, cx| {
                related::add::<Anime>(sequel.anilist_id, sequel.mal_id, window, cx);
            },
            window,
            cx,
        );
    });
}
