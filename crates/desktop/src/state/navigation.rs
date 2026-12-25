//! Where the window is: the pages, the history of the arrows and the tabs of the settings.

use std::time::{Duration, Instant};

use gpui_kit::{App, Context};
use uroboros_shared::{GalleryOwner, GameStatus, MediaKind};

use super::{AppState, Loaded, Relations, RelationsOf, SettingsTab};
use crate::nav::{Route, Section, Tab};

impl AppState {
    pub fn navigate(route: Route, cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            if state.route != route {
                state.history.leave(state.route);
            }
            state.show(route, cx);
        });
    }

    /// Opens a tab where it was left.
    pub fn open_tab(tab: Tab, cx: &mut App) {
        let state = Self::get(cx);
        let target = state.history.target(tab, state.route);
        Self::navigate(target, cx);
    }

    /// Opens a section of a tab where it was left.
    pub fn open_section(section: Section, cx: &mut App) {
        let state = Self::get(cx);
        let target = state.history.section_target(section, state.route);
        Self::navigate(target, cx);
    }

    pub fn back(cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            if let Some(route) = state.history.back(state.route) {
                state.show(route, cx);
            }
        });
    }

    /// Opens the page of a catalogue game: among the wishes when it is only wished for, else in
    /// the diary.
    pub fn open_game(id: i64, cx: &mut App) {
        let state = Self::get(cx);
        let is_only_wished = (state.game(id)).is_some_and(|game| {
            game.data.status == Some(GameStatus::Wishlist) && state.finished_of(id).next().is_none()
        });
        let page = match is_only_wished {
            true => Route::Wished(id),
            false => Route::Game(id),
        };
        Self::navigate(page, cx);
    }

    /// Opens the page of what an image of the gallery is of, in its tab.
    pub fn open_owner(owner: GalleryOwner, cx: &mut App) {
        match owner {
            GalleryOwner::Game(id) => Self::open_game(id, cx),
            GalleryOwner::Anime(id) => Self::navigate(Route::AnimePage(id), cx),
            GalleryOwner::Manga(id) => Self::navigate(Route::MangaPage(id), cx),
        }
    }

    pub fn forward(cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            if let Some(route) = state.history.forward(state.route) {
                state.show(route, cx);
            }
        });
    }

    /// Leaves the page of a game being removed, for good.
    pub fn leave_game(id: i64, cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            for page in [Route::Game(id), Route::Wished(id)] {
                state.history.forget(page, state.route);
                if state.route == page {
                    let fallback = page.home().unwrap_or(Route::Catalogue);
                    let previous = state.history.back(page).unwrap_or(fallback);
                    state.history.forget(page, previous);
                    state.show(previous, cx);
                }
            }
        });
    }

    /// Leaves the page of an anime being removed, for good.
    pub fn leave_anime(id: i64, cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            let page = Route::AnimePage(id);
            state.history.forget(page, state.route);
            if state.route == page {
                let previous = state.history.back(page).unwrap_or(Route::Anime);
                state.history.forget(page, previous);
                state.show(previous, cx);
            }
        });
    }

    /// Leaves the page of a manga being removed, for good.
    pub fn leave_manga(id: i64, cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            let page = Route::MangaPage(id);
            state.history.forget(page, state.route);
            if state.route == page {
                let previous = state.history.back(page).unwrap_or(Route::Manga);
                state.history.forget(page, previous);
                state.show(previous, cx);
            }
        });
    }

    fn show(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != route {
            self.route = route;
            // What was not saved of it stays behind.
            self.placing_logo = None;
            cx.notify();
        }
        if let Some(id) = self.page_game(route) {
            self.load_game_page(id, cx);
        }
        let media = match route {
            Route::AnimePage(id) => (self.anime(id))
                .map(|anime| (MediaKind::Anime, anime.data.anilist_id, anime.data.mal_id)),
            Route::MangaPage(id) => (self.manga(id))
                .map(|manga| (MediaKind::Manga, manga.data.anilist_id, manga.data.mal_id)),
            _ => None,
        };
        if let Some(of) = media {
            self.load_relations(of, cx);
            if let (kind, _, Some(mal_id)) = of {
                self.load_mal_stats(kind, mal_id, cx);
            }
        }
    }

    /// The catalogue game whose page a route shows: in the diary or among the wishes.
    pub(super) fn page_game(&self, route: Route) -> Option<i64> {
        match route {
            Route::Game(id) | Route::Wished(id) => Some(id),
            _ => None,
        }
    }

    /// How MyAnimeList rates what a page shows, once a run: the numbers do not change by the minute.
    /// Also asked by a page that finds them missing: the key may have been saved, or the id brought
    /// in, after it opened.
    pub fn load_mal_stats(&mut self, kind: MediaKind, mal_id: i64, cx: &mut Context<Self>) {
        let key = (kind, mal_id);
        if !self.integrations.mal
            || matches!(
                self.mal_stats.get(&key),
                Some(Loaded::Pending | Loaded::Ready(_))
            )
        {
            return;
        }
        let Some(api) = self.api() else { return };
        self.mal_stats.insert(key, Loaded::Pending);
        let request = api.spawn(move |api| api.mal_stats(kind, mal_id));
        cx.spawn(async move |this, cx| {
            let result = super::flatten(request.await);
            this.update(cx, |this, cx| {
                let entry = match result {
                    Ok(stats) => Loaded::Ready(stats),
                    Err(error) => Loaded::Failed(error.to_string().into()),
                };
                this.mal_stats.insert(key, entry);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Asks AniList what is tied to an anime or a manga. What it said before stays until it answers
    /// again, and when it fails to.
    pub fn load_relations(&mut self, of: RelationsOf, cx: &mut Context<Self>) {
        /// A sequel may be announced while the app stays open, and the notice of it opens the page.
        const LIFETIME: Duration = Duration::from_secs(60 * 60);
        let (kind, anilist_id, mal_id) = of;
        let known = self.relations.get(&of);
        let is_fresh = known.is_some_and(|known| match known.works {
            Loaded::Pending => true,
            Loaded::Ready(_) => known.asked.elapsed() < LIFETIME,
            Loaded::Failed(_) => false,
        });
        // One added by its name alone is on no site.
        if is_fresh || (anilist_id.is_none() && mal_id.is_none()) {
            return;
        }
        let Some(api) = self.api() else { return };
        let asked = Instant::now();
        let before = self.relations.remove(&of).map(|known| known.works);
        let works = match before {
            Some(works @ Loaded::Ready(_)) => works,
            _ => Loaded::Pending,
        };
        self.relations.insert(of, Relations { asked, works });
        cx.notify();
        let request = api.spawn(move |api| api.media_relations(kind, anilist_id, mal_id));
        cx.spawn(async move |this, cx| {
            let result = super::flatten(request.await);
            this.update(cx, |this, cx| {
                let Some(known) = this.relations.get_mut(&of) else {
                    return;
                };
                match (result, &known.works) {
                    (Ok(works), _) => known.works = Loaded::Ready(works),
                    (Err(_), Loaded::Ready(_)) => {}
                    (Err(error), _) => known.works = Loaded::Failed(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn open_settings(tab: SettingsTab, cx: &mut App) {
        Self::global(cx).update(cx, |state, cx| {
            state.settings_tab = tab;
            // What the syncs and searches found since it was last read.
            if tab == SettingsTab::Integrations {
                state.load_health(cx);
            }
            cx.notify();
        });
        Self::navigate(Route::Settings, cx);
    }
}
