//! Finding what the works the user chose are missing, such as those without a cover, one at a time.
//! How each is looked up is what [`crate::views::complete`] knows.

use gpui_kit::{Context, Task};

use super::AppState;
use crate::{
    api::Api,
    edit::{self, Edit},
    index::Index,
};

/// Looks one work up, and answers with what it became. `None` when nothing was found, or nothing it
/// did not have.
pub type Search = Box<dyn FnOnce(&Api, &mut Context<AppState>) -> Task<Option<Edit>>>;

impl AppState {
    /// Looks some works up, after those already waiting for it: one at a time, to stay within the
    /// rate limits of the providers.
    pub fn complete(&mut self, searches: Vec<Search>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone().filter(|_| !searches.is_empty()) else {
            return;
        };
        let is_running = self.matching.is_some();
        self.matching.get_or_insert_default().total += searches.len();
        self.to_match.extend(searches);
        cx.notify();
        if is_running {
            return;
        }
        cx.spawn(async move |this, cx| {
            let (mut found_games, mut found_anime) = (false, false);
            while let Ok(Some(answer)) = this.update(cx, |this, cx| {
                let search = this.to_match.pop_front()?;
                Some(search(&api, cx))
            }) {
                let found = answer.await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        // Not one removed in the meantime. What was saved is shown even when the
                        // user stopped the search while it was on its way.
                        if let Some(found) = found.filter(|found| this.has(found)) {
                            found_games |= matches!(found, Edit::Game(_));
                            found_anime |= found.is_of_anime();
                            edit::apply(&mut this.library, found);
                            this.index = Index::of(&this.library);
                            this.revision += 1;
                            if let Some(progress) = this.matching.as_mut() {
                                progress.matched += 1;
                            }
                        }
                        cx.notify();
                        let Some(progress) = this.matching.as_mut() else {
                            return false;
                        };
                        progress.done += 1;
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                // Once for all of them: each asks the providers.
                if found_games {
                    this.load_box_previews(cx);
                }
                if found_anime {
                    this.load_outlooks(cx);
                }
                this.matching = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Whether the work an edit is about is still in the catalogue.
    fn has(&self, edit: &Edit) -> bool {
        match edit {
            Edit::Game(game) => self.game(game.id).is_some(),
            Edit::Anime(anime) => self.anime(anime.id).is_some(),
            Edit::Manga(manga) => self.manga(manga.id).is_some(),
            Edit::Comic(comic) => self.comic(comic.id).is_some(),
            Edit::Film(film) => self.film(film.id).is_some(),
            Edit::Series(series) => self.series(series.id).is_some(),
            _ => false,
        }
    }

    pub fn stop_matching(&mut self, cx: &mut Context<Self>) {
        self.to_match.clear();
        self.matching = None;
        cx.notify();
    }
}
