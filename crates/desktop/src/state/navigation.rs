//! Where the window is: the pages, the history of the arrows and the tabs of the settings.

use gpui_kit::{App, Context};
use uroboros_shared::{GalleryOwner, GameStatus, MediaKind};

use super::{AppState, Loaded, SettingsTab};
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

    /// Opens a section of the games where it was left.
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
        let mal = match route {
            Route::AnimePage(id) => (self.anime(id))
                .and_then(|a| a.data.mal_id)
                .map(|m| (MediaKind::Anime, m)),
            Route::MangaPage(id) => (self.manga(id))
                .and_then(|m| m.data.mal_id)
                .map(|m| (MediaKind::Manga, m)),
            _ => None,
        };
        if let Some((kind, mal_id)) = mal {
            self.load_mal_stats(kind, mal_id, cx);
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
