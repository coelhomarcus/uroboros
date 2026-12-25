//! What is coming of the anime, as AniList says it: the next episode, and what goes on from each. It
//! is read again now and then, and never saved.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use gpui_kit::Context;

use super::{AppState, flatten};
use crate::{news::News, views::notices};

/// How often AniList is asked again about every anime. An episode that airs in between is known from
/// the time it was going to.
const LIFETIME: Duration = Duration::from_secs(60 * 60);
/// After it failed to answer.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// How often the episodes that were going to air are looked at.
const INTERVAL: Duration = Duration::from_secs(5 * 60);

/// An anime by the ids it is asked about with: linked to another one, it is asked about again.
type Asked = (i64, Option<i64>, Option<i64>);

/// What AniList was asked about, and when it is asked about all of it again.
#[derive(Default)]
pub struct Outlooks {
    asked: HashSet<Asked>,
    due: Option<Instant>,
}

impl AppState {
    pub(super) fn watch_anime(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(INTERVAL).await;
                let shown = this.update(cx, |this, cx| {
                    this.load_outlooks(cx);
                    // "Amanhã" becomes "hoje" by itself.
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Asks what is coming of the anime not asked about yet, or of all of them when it is time. A
    /// bonus, as the prices are: a failure keeps what was known and says nothing.
    pub(super) fn load_outlooks(&mut self, cx: &mut Context<Self>) {
        self.look_at_anime(cx);
        let Some(api) = self.api.clone() else { return };
        let wanted: HashSet<Asked> = (self.library.anime.iter())
            .map(|anime| (anime.id, anime.data.anilist_id, anime.data.mal_id))
            .filter(|(_, anilist, mal)| anilist.is_some() || mal.is_some())
            .collect();
        self.outlooks
            .retain(|id, _| wanted.iter().any(|(wanted, ..)| wanted == id));
        let now = Instant::now();
        let is_due = self.outlooks_read.due.is_none_or(|due| due <= now);
        let asked = std::mem::take(&mut self.outlooks_read.asked);
        let ids: Vec<i64> = (wanted.iter())
            .filter(|anime| is_due || !asked.contains(anime))
            .map(|(id, ..)| *id)
            .collect();
        self.outlooks_read.asked = wanted;
        if ids.is_empty() {
            return;
        }
        if is_due {
            self.outlooks_read.due = Some(now + LIFETIME);
        }
        let request = api.spawn({
            let ids = ids.clone();
            move |api| api.anime_outlook(ids)
        });
        cx.spawn(async move |this, cx| {
            let result = flatten(request.await);
            this.update(cx, |this, cx| {
                match result {
                    Ok(outlooks) => {
                        // The answer leaves out what AniList does not have.
                        this.outlooks.retain(|id, _| !ids.contains(id));
                        let outlooks = outlooks.into_iter();
                        this.outlooks
                            .extend(outlooks.map(|outlook| (outlook.anime_id, outlook)));
                        this.look_at_anime(cx);
                    }
                    Err(error) => {
                        tracing::info!("cannot read what is coming of the anime: {error}");
                        this.outlooks_read.due = Some(Instant::now() + RETRY);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Looks for what is new among the anime, and tells the user.
    fn look_at_anime(&mut self, cx: &mut Context<Self>) {
        let mut news = std::mem::take(&mut self.anime_news);
        let before = news.clone();
        let fresh = news.look(self, self.config.quiet_anime);
        self.anime_news = news;
        if self.anime_news != before {
            self.anime_news.save();
        }
        if !fresh.is_empty() {
            Self::tell(fresh, self.anime_news.list(self), cx);
        }
    }

    /// Tells the user what is `fresh` of `news`.
    pub(super) fn tell(fresh: Vec<String>, mut news: Vec<News>, cx: &mut Context<Self>) {
        news.retain(|news| fresh.contains(&news.key));
        cx.notify();
        // The state is being changed, and a notice reads it.
        cx.defer(move |cx| notices::tell(news, cx));
    }

    /// The user saw everything told until now.
    pub fn see_news(&mut self, cx: &mut Context<Self>) {
        if self.wish_news.has_unseen() {
            self.wish_news.see_all();
            self.wish_news.save();
        }
        if self.anime_news.has_unseen() {
            self.anime_news.see_all();
            self.anime_news.save();
        }
        cx.notify();
    }

    /// Takes what the user wants to be told of, dropping what was told of what they do not.
    pub fn set_quiet(
        &mut self,
        topic: crate::news::Topic,
        is_quiet: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        match topic {
            crate::news::Topic::Wishes => {
                self.config.quiet_wishes = is_quiet;
                if is_quiet {
                    self.wish_news.forget();
                    self.wish_news.save();
                }
            }
            crate::news::Topic::Anime => {
                self.config.quiet_anime = is_quiet;
                if is_quiet {
                    self.anime_news.forget();
                    self.anime_news.save();
                }
            }
        }
        cx.notify();
        self.config.save()
    }
}
