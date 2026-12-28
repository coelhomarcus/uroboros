//! The in-memory copy of the library and the actions shared by every screen.

mod actions;
mod anime;
mod friends;
mod game_page;
mod health;
mod matching;
mod navigation;
mod prices;

pub use actions::{
    add_to_catalogue, change, change_game, remove_anime, remove_comic, remove_film, remove_game,
    remove_manga, remove_series, save_logo_place, save_media, set_hidden, show_all_hidden, submit,
    sync_account, sync_accounts, undo_game,
};

pub use matching::Search;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Context, Entity, Global, SharedString, Task,
    WeakEntity, Window,
};
use uroboros_backend::{Backend, config::ProviderSettings};
use uroboros_shared::{
    AccountFriends, AccountProfile, AchievementReport, AnimeOutlook, BoxArt, FinishedEntry,
    FriendOwner, GalleryImage, GalleryOwner, Game, GameStatus, IntegrationStatus, Library,
    LogoPlace, NewsItem, PageArt, Platform, PlatformGame, Service, ServiceHealth, Showcase,
    StorePrice,
};

use crate::{
    anime_news::AnimeNews,
    api::{Api, ApiError, ApiResult, Subject, runtime},
    backup,
    config::{self, Config},
    drive,
    edit::{self, Edit},
    index::Index,
    nav::{History, Route},
    theme, toast,
    wish_news::WishNews,
};

/// The backend keeps its answer for a little less.
const FRIENDS_INTERVAL: Duration = Duration::from_secs(60);
/// What a game announced is asked for again after this, when its page is opened.
const NEWS_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// The stores are asked again for the prices, for a sale that begins while the app is open. As often
/// as the accounts sync.
const PRICES_INTERVAL: Duration = Duration::from_secs(2 * 60 * 60);

/// The parts of the settings, one on screen at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    /// The name and picture of the user, over the accounts.
    Profile,
    General,
    /// What the catalogue is missing, and the search for it.
    Catalogue,
    /// The theme and what the title bar shows.
    Appearance,
    Integrations,
    /// The games hidden from their accounts, which leave everything but the catalogue.
    Hidden,
    Backup,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// The catalogue is being opened or read.
    Loading,
    Ready,
    Failed(SharedString),
}

/// How far the search for what the catalogue is missing is.
#[derive(Debug, Clone, Copy, Default)]
pub struct MatchProgress {
    pub done: usize,
    pub total: usize,
    pub matched: usize,
}

/// The achievements of a game, as far as they have been read.
#[derive(Debug, Clone)]
pub enum Achievements {
    Pending,
    Ready(AchievementReport),
    Failed(SharedString),
}

/// The Portuguese of a description, as far as it is known.
#[derive(Debug, Clone, PartialEq)]
pub enum Translated {
    /// Looking for a translation made before.
    Checking,
    /// Never translated: it waits for the user to ask.
    Untranslated,
    Pending,
    Ready(String),
    Failed(SharedString),
}

/// The presentation of a game, as far as it has been read.
#[derive(Debug, Clone)]
pub enum Presentation {
    Pending,
    // Boxed: it is far larger than the other two.
    Ready(Box<Showcase>),
    Failed(SharedString),
}

/// Something read from the server on demand, as far as it has been read.
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded<T> {
    Pending,
    Ready(T),
    Failed(SharedString),
}

/// Whose relations: which of the two it is, and its ids on AniList and on MyAnimeList.
pub type RelationsOf = (uroboros_shared::MediaKind, Option<i64>, Option<i64>);

/// What AniList said is tied to an anime or a manga, and when it was asked.
pub struct Relations {
    asked: Instant,
    pub works: Loaded<Vec<uroboros_shared::RelatedWork>>,
}

/// The friends on the connected accounts, as last read.
#[derive(Debug, Clone, PartialEq)]
pub enum Friends {
    Pending,
    Ready(Vec<AccountFriends>),
    Failed(ApiError),
}

/// Where a request for the time to beat of a game stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Pending,
    Done,
    /// Why, as the server put it.
    Failed(SharedString),
}

pub struct AppState {
    pub config: Config,
    pub phase: Phase,
    pub route: Route,
    pub history: History,
    pub settings_tab: SettingsTab,
    /// Whoever changes it works out `index` again.
    pub library: Library,
    index: Index,
    pub integrations: IntegrationStatus,
    /// How each service answered, which says whether it works and not only whether it has keys.
    pub health: Vec<ServiceHealth>,
    /// The services being asked whether they work.
    pub checking: HashSet<Service>,
    pub matching: Option<MatchProgress>,
    /// The accounts being synced because the user asked, for the activity of the title bar.
    pub syncing: Vec<Platform>,
    to_match: VecDeque<Search>,
    /// Games whose time to beat was looked up since the app started.
    pub time_lookups: HashMap<i64, Lookup>,
    /// Steam prices of the catalogue and the wishlist, by app id. Empty until they arrive.
    pub prices: HashMap<i64, StorePrice>,
    /// The prices were asked for and have not arrived.
    pub prices_pending: bool,
    /// What is new among the wishes.
    pub wish_news: WishNews,
    /// The next episode of each anime and what continues it, by its id. Empty until AniList answers.
    pub outlooks: HashMap<i64, AnimeOutlook>,
    outlooks_read: anime::Outlooks,
    /// What is new among the anime.
    pub anime_news: AnimeNews,
    /// The anime and manga being added from the page of another, by their id on AniList, which gives
    /// no two of them the same.
    pub adding_media: HashSet<i64>,
    /// What is tied to the anime and manga opened since the app started.
    pub relations: HashMap<RelationsOf, Relations>,
    /// What the PlayStation Store asks for the games of the PlayStation wishlist, by product id, as
    /// the prices of Steam are kept, and all it says of them, PlayStation Plus included.
    pub playstation_prices: HashMap<String, StorePrice>,
    pub playstation_offers: HashMap<String, uroboros_shared::PlayStationOffer>,
    /// The offers of the PlayStation Store for games wished elsewhere, by their folded titles.
    pub found_offers: HashMap<String, uroboros_shared::PlayStationOffer>,
    /// What the app saw the PlayStation Store ask for a product on each day, by product id.
    pub playstation_history: HashMap<String, Vec<uroboros_shared::PricePoint>>,
    /// What the app saw Steam charge for a game on each day, by app id, for the pages that showed it.
    pub price_history: HashMap<i64, Vec<uroboros_shared::PricePoint>>,
    /// The connected accounts as the sidebar shows them.
    pub profiles: Vec<AccountProfile>,
    reading_profiles: Option<Task<()>>,
    pub friends: Friends,
    /// Achievements of the games opened since the app started.
    pub achievements: HashMap<Subject, Achievements>,
    /// The logos and banners looked up for the pages opened since the app started, by what they are
    /// looked up by: the title and the Steam app.
    pub page_art: HashMap<(String, Option<i64>), Loaded<PageArt>>,
    /// How MyAnimeList rates the anime and manga opened since the app started, by what they are and
    /// their id there. Never saved: the numbers change.
    pub mal_stats: HashMap<(uroboros_shared::MediaKind, i64), Loaded<uroboros_shared::MalStats>>,
    /// The anime, manga and comics with a change on its way, which takes no other until it is done.
    saving_media: std::collections::HashSet<(uroboros_shared::MediaKind, i64)>,
    /// The icon of each game asked for, by its id: `None` once looked for and not found.
    pub icons: HashMap<i64, Option<String>>,
    /// How far the check of the art of every page went, while it runs: done and in all.
    pub page_art_check: Option<(usize, usize)>,
    /// The boxes found for the games whose page was opened, by their id.
    boxes: HashMap<i64, Vec<BoxArt>>,
    /// The first local edition, available before the page is opened.
    box_previews: HashMap<i64, BoxArt>,
    box_revision: u64,
    pub box_index: uroboros_backend::sync::BoxIndex,
    /// What the developer of each Steam game announced, and when it was asked for.
    pub news: HashMap<i64, (Instant, Loaded<Vec<NewsItem>>)>,
    /// The logo the user is placing on the page open now, and where it is so far.
    pub placing_logo: Option<(Subject, LogoPlace)>,
    /// Presentations of the games opened since the app started.
    pub presentations: HashMap<Subject, Presentation>,
    /// Descriptions put into Portuguese, by their original text.
    pub translations: HashMap<String, Translated>,
    /// The Steam friends who own each app looked at since the app started. Only in memory.
    pub owners: HashMap<i64, Loaded<Vec<FriendOwner>>>,
    /// The PlayStation friends who played a title, by its title id.
    pub players: HashMap<String, Loaded<Vec<FriendOwner>>>,
    /// Grows whenever the library or the prices change, so that what is worked out from them
    /// can be kept until then.
    pub revision: u64,
    /// The backup on Google Drive.
    pub drive: drive::Status,
    api: Option<Api>,
}

struct GlobalState(Entity<AppState>);

impl Global for GlobalState {}

impl AppState {
    pub fn init(config: Config, profiles: Vec<AccountProfile>, cx: &mut App) {
        theme::apply(config.theme, cx);
        let state = cx.new(|_| Self {
            config,
            phase: Phase::Loading,
            route: Route::Catalogue,
            history: History::default(),
            settings_tab: SettingsTab::General,
            library: Library::default(),
            index: Index::default(),
            integrations: IntegrationStatus::default(),
            health: Vec::new(),
            checking: HashSet::new(),
            matching: None,
            syncing: Vec::new(),
            to_match: VecDeque::new(),
            time_lookups: HashMap::new(),
            prices: HashMap::new(),
            prices_pending: false,
            wish_news: WishNews::load(),
            outlooks: HashMap::new(),
            outlooks_read: Default::default(),
            anime_news: AnimeNews::load(),
            adding_media: HashSet::new(),
            relations: HashMap::new(),
            price_history: HashMap::new(),
            playstation_prices: HashMap::new(),
            playstation_offers: HashMap::new(),
            playstation_history: HashMap::new(),
            found_offers: HashMap::new(),
            profiles,
            reading_profiles: None,
            friends: Friends::Pending,
            achievements: HashMap::new(),
            page_art: HashMap::new(),
            mal_stats: HashMap::new(),
            saving_media: std::collections::HashSet::new(),
            icons: HashMap::new(),
            page_art_check: None,
            boxes: HashMap::new(),
            box_previews: HashMap::new(),
            box_revision: 0,
            box_index: Default::default(),
            news: HashMap::new(),
            placing_logo: None,
            presentations: HashMap::new(),
            translations: HashMap::new(),
            owners: HashMap::new(),
            players: HashMap::new(),
            revision: 0,
            drive: drive::Status::default(),
            api: None,
        });
        state.update(cx, |state, cx| {
            state.follow_drive(cx);
            state.open_catalogue(cx);
            state.watch_friends(cx);
            state.watch_prices(cx);
            state.watch_anime(cx);
        });
        cx.set_global(GlobalState(state));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalState>().0.clone()
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<GlobalState>().0.read(cx)
    }

    pub fn api(&self) -> Option<Api> {
        self.api.clone()
    }

    /// The server has the credentials to sync this account.
    pub fn is_configured(&self, platform: Platform) -> bool {
        match platform {
            Platform::Steam => self.integrations.steam,
            Platform::Playstation => self.integrations.playstation,
            Platform::Vndb => self.integrations.vndb,
        }
    }

    /// Opens the database file, creating it the first time, then reads it. The accounts sync
    /// from then on, for as long as the app runs.
    pub fn open_catalogue(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Loading;
        cx.notify();
        let opening = runtime().spawn(async {
            let path = config::database_path()?;
            if let Some(dir) = path.parent() {
                tokio::fs::create_dir_all(dir).await?;
            }
            Backend::open(&path, &config::load_providers()).await
        });
        cx.spawn(async move |this, cx| {
            let opened = opening
                .await
                .map_err(anyhow::Error::from)
                .and_then(|opened| opened);
            this.update(cx, |this, cx| match opened {
                Ok(backend) => {
                    let api = Api::new(backend.clone());
                    this.look_again_for_boxes(backend.boxes_read(), cx);
                    // Before the syncs start, so that none ends unheard.
                    this.follow_syncs(api.clone(), backend.synced(), cx);
                    backend.enable_boxes(this.config.show_3d_boxes);
                    runtime().spawn(backend.run_syncs());
                    runtime().spawn(backup::run_daily(api.clone()));
                    runtime().spawn(drive::run(api.clone()));
                    this.api = Some(api);
                    this.friends = Friends::Pending;
                    this.reload(cx);
                }
                Err(error) => {
                    this.phase = Phase::Failed(
                        format!("Não foi possível abrir o catálogo: {error:#}").into(),
                    );
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Takes the keys and accounts the user saved, and reads again what depends on them.
    pub fn reconfigure(
        &mut self,
        settings: &ProviderSettings,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let Some(api) = self.api.clone() else {
            // Read when the catalogue opens.
            return Ok(());
        };
        api.backend().reconfigure(settings)?;
        self.box_revision += 1;
        self.boxes.clear();
        crate::images::forget_failures(cx);
        self.friends = Friends::Pending;
        self.reading_profiles = None;
        self.profiles.clear();
        self.reload(cx);
        Ok(())
    }

    /// Applies changes the server confirmed, without reading the library again.
    pub fn apply(&mut self, edits: Vec<Edit>, cx: &mut Context<Self>) {
        let before = self.library.clone();
        let changes_anime = (edits.iter()).any(Edit::is_of_anime);
        let adds_images = edits
            .iter()
            .any(|edit| matches!(edit, Edit::GalleryImage(_)));
        for edit in edits {
            if let Edit::Game(game) = &edit
                && let Some(app_id) = game.data.steam_app_id
            {
                self.load_price(app_id, cx);
            }
            edit::apply(&mut self.library, edit);
        }
        self.index = Index::of(&self.library);
        self.revision += 1;
        self.forget_old_presentations(&before, cx);
        if adds_images {
            self.load_gallery_icons(cx);
        }
        if changes_anime {
            self.load_outlooks(cx);
        }
        cx.notify();
    }

    /// Fetches the library again. The current one stays on screen meanwhile.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.fetch(cx).detach();
    }

    /// [`Self::reload`] for a caller that wants to know how it went.
    pub fn fetch(&mut self, cx: &mut Context<Self>) -> Task<ApiResult<()>> {
        let Some(api) = self.api.clone() else {
            return Task::ready(Ok(()));
        };
        cx.spawn(async move |this, cx| {
            let (library, integrations) = Self::read(&this, &api, cx).await;
            let outcome = library.as_ref().map(|_| ()).map_err(ApiError::clone);
            this.update(cx, |this, cx| {
                // First: what is read next depends on which accounts are connected.
                this.take_integrations(integrations);
                match library {
                    Ok(library) => {
                        this.take_library(library, cx);
                        this.load_profiles(cx);
                        this.load_health(cx);
                        this.load_friends(cx).detach();
                    }
                    Err(error) => this.phase = Phase::Failed(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
            outcome
        })
    }

    /// The library and the integrations as they are now. An edit that lands while they are read may
    /// not be in the answer, which would take it off the screen: they are read again.
    async fn read(
        this: &WeakEntity<Self>,
        api: &Api,
        cx: &mut AsyncApp,
    ) -> (ApiResult<Library>, ApiResult<IntegrationStatus>) {
        loop {
            let revision = this.read_with(cx, |this, _| this.revision).ok();
            let library = api.spawn(Api::library);
            let integrations = api.spawn(Api::integrations);
            let answer = (flatten(library.await), flatten(integrations.await));
            let now = this.read_with(cx, |this, _| this.revision).ok();
            if answer.0.is_err() || now == revision {
                return answer;
            }
        }
    }

    fn take_integrations(&mut self, integrations: ApiResult<IntegrationStatus>) {
        if let Ok(integrations) = integrations
            && self.integrations != integrations
        {
            self.integrations = integrations;
            // A source connected now may have the logo none of the others had.
            self.page_art.clear();
        }
    }

    fn take_library(&mut self, library: Library, cx: &mut Context<Self>) {
        self.index = Index::of(&library);
        let before = std::mem::replace(&mut self.library, library);
        self.revision += 1;
        self.forget_old_presentations(&before, cx);
        self.phase = Phase::Ready;
        self.load_prices(cx);
        self.load_outlooks(cx);
        self.load_gallery_icons(cx);
    }

    /// Shows what the scheduled sync wrote, each time it did. Nobody is waiting for it: when it
    /// changed nothing the page is left alone, and when it cannot be read what was there stays.
    fn follow_syncs(
        &mut self,
        api: Api,
        mut synced: tokio::sync::watch::Receiver<()>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            while synced.changed().await.is_ok() {
                let (library, integrations) = Self::read(&this, &api, cx).await;
                let shown = this.update(cx, |this, cx| {
                    this.take_integrations(integrations);
                    this.load_health(cx);
                    match library {
                        Ok(library) if this.library != library => this.take_library(library, cx),
                        Ok(_) => {}
                        Err(error) => tracing::warn!("cannot read what was synced: {error}"),
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Keeps [`Self::drive`] as the backup on Google Drive goes. It runs by itself, so what the user
    /// must act on is said wherever they are.
    fn follow_drive(&mut self, cx: &mut Context<Self>) {
        let mut status = drive::drive().status();
        cx.spawn(async move |this, cx| {
            while status.changed().await.is_ok() {
                let now = status.borrow_and_update().clone();
                let Ok(before) = this.update(cx, |this, cx| {
                    cx.notify();
                    std::mem::replace(&mut this.drive, now.clone())
                }) else {
                    break;
                };
                let Some(notice) = drive::notice(&before, &now, chrono::Utc::now()) else {
                    continue;
                };
                cx.update(|cx| {
                    in_main_window(cx, |window, cx| match notice {
                        Ok(message) => toast::success(message, window, cx),
                        Err(message) => toast::warning(message, window, cx),
                    });
                });
            }
        })
        .detach();
    }

    /// Refresh the names and pictures in the background. A failed provider
    /// leaves the last good profile in place until its account is disconnected.
    fn load_profiles(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let request = api.spawn(|api| api.account_profiles());
        self.reading_profiles = Some(cx.spawn(async move |this, cx| {
            let Ok(mut profiles) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                for old in &this.profiles {
                    if this.is_configured(old.platform)
                        && !profiles.iter().any(|new| new.platform == old.platform)
                    {
                        profiles.push(old.clone());
                    }
                }
                if this.profiles != profiles {
                    this.profiles.clone_from(&profiles);
                    runtime().spawn_blocking(move || {
                        if let Err(error) = crate::profile::cache_accounts(&profiles) {
                            tracing::warn!("cannot cache account profiles: {error:#}");
                        }
                    });
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub fn game(&self, id: i64) -> Option<&Game> {
        self.index.game(&self.library, id)
    }

    /// Whether an anime, a manga or a comic has a change on its way: its buttons wait for it.
    pub fn is_saving(&self, kind: uroboros_shared::MediaKind, id: i64) -> bool {
        self.saving_media.contains(&(kind, id))
    }

    /// Whether a change to it may be sent: only one at a time is.
    pub fn start_saving(&mut self, kind: uroboros_shared::MediaKind, id: i64) -> bool {
        self.saving_media.insert((kind, id))
    }

    pub fn done_saving(&mut self, kind: uroboros_shared::MediaKind, id: i64) {
        self.saving_media.remove(&(kind, id));
    }

    pub fn manga(&self, id: i64) -> Option<&uroboros_shared::Manga> {
        self.index.manga(&self.library, id)
    }

    /// Each time a manga was read to its end, the latest first.
    pub fn reads_of(&self, manga_id: i64) -> impl Iterator<Item = &uroboros_shared::ReadEntry> {
        self.index.reads_of(&self.library, manga_id)
    }

    pub fn comic(&self, id: i64) -> Option<&uroboros_shared::Comic> {
        self.index.comic(&self.library, id)
    }

    /// Each time a comic was read to its end, the latest first.
    pub fn comic_reads_of(
        &self,
        comic_id: i64,
    ) -> impl Iterator<Item = &uroboros_shared::ComicReadEntry> {
        self.index.comic_reads_of(&self.library, comic_id)
    }

    pub fn film(&self, id: i64) -> Option<&uroboros_shared::Film> {
        self.index.film(&self.library, id)
    }

    /// Each time a film was watched to its end, the latest first.
    pub fn film_watches_of(
        &self,
        film_id: i64,
    ) -> impl Iterator<Item = &uroboros_shared::FilmWatchEntry> {
        self.index.film_watches_of(&self.library, film_id)
    }

    pub fn series(&self, id: i64) -> Option<&uroboros_shared::Series> {
        self.index.series(&self.library, id)
    }

    /// Each time a series was watched to its end, the latest first.
    pub fn series_watches_of(
        &self,
        series_id: i64,
    ) -> impl Iterator<Item = &uroboros_shared::SeriesWatchEntry> {
        self.index.series_watches_of(&self.library, series_id)
    }

    pub fn anime(&self, id: i64) -> Option<&uroboros_shared::Anime> {
        self.index.anime(&self.library, id)
    }

    /// The user's own images of `owner`, in the order they were added.
    pub fn images_of(&self, owner: GalleryOwner) -> Vec<GalleryImage> {
        (self.library.gallery.iter())
            .filter(|image| image.owner == owner)
            .cloned()
            .collect()
    }

    /// What an image of the gallery is of, by name.
    pub fn title_of(&self, owner: GalleryOwner) -> Option<&str> {
        match owner {
            GalleryOwner::Game(id) => self.game(id).map(|game| game.data.title.as_str()),
            GalleryOwner::Anime(id) => self.anime(id).map(|anime| anime.data.title.as_str()),
            GalleryOwner::Manga(id) => self.manga(id).map(|manga| manga.data.title.as_str()),
            GalleryOwner::Comic(id) => self.comic(id).map(|comic| comic.data.title.as_str()),
            GalleryOwner::Film(id) => self.film(id).map(|film| film.data.title.as_str()),
            GalleryOwner::Series(id) => self.series(id).map(|series| series.data.title.as_str()),
        }
    }

    /// Each time an anime was watched to its end, the latest first.
    pub fn watches_of(&self, anime_id: i64) -> impl Iterator<Item = &uroboros_shared::WatchEntry> {
        self.index.watches_of(&self.library, anime_id)
    }

    pub fn finished_of(&self, game_id: i64) -> impl Iterator<Item = &FinishedEntry> {
        self.index.finished_of(&self.library, game_id)
    }

    /// The minutes the user played a game, as its accounts count them.
    pub fn minutes_played(&self, game_id: i64) -> i64 {
        (self.platform_games_of(game_id))
            .map(|game| game.playtime_minutes)
            .sum()
    }

    pub fn platform_games_of(&self, game_id: i64) -> impl Iterator<Item = &PlatformGame> {
        self.index.accounts_of(&self.library, game_id)
    }

    pub fn with_status(&self, status: GameStatus) -> impl Iterator<Item = &Game> {
        self.library
            .games
            .iter()
            .filter(move |game| game.data.status == Some(status))
    }

    /// Systems already used in the catalogue, most used first.
    pub fn known_systems(&self) -> Vec<SharedString> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let systems = self
            .library
            .finished
            .iter()
            .flat_map(|entry| [&entry.data.platform, &entry.data.played_on])
            .filter_map(|system| system.as_deref())
            .chain(
                self.library
                    .games
                    .iter()
                    .filter_map(|game| game.data.platform.as_deref()),
            );
        for system in systems {
            *counts.entry(system).or_default() += 1;
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        counts
            .into_iter()
            .map(|(system, _)| system.to_owned().into())
            .collect()
    }
}

/// The window of [`crate::shell::Shell`]. The friends have one of their own.
pub struct MainWindow(pub AnyWindowHandle);

impl Global for MainWindow {}

/// Dialogs and toasts are drawn inside the main window.
pub fn in_main_window(cx: &mut App, f: impl FnOnce(&mut Window, &mut App)) {
    if let Some(&MainWindow(handle)) = cx.try_global() {
        handle.update(cx, |_, window, cx| f(window, cx)).ok();
    }
}

pub fn notify_error(message: impl Into<toast::Message>, window: &mut Window, cx: &mut App) {
    toast::error(message, window, cx);
}

pub fn flatten<T>(result: Result<ApiResult<T>, tokio::task::JoinError>) -> ApiResult<T> {
    result.unwrap_or_else(|error| Err(ApiError::Other(error.to_string())))
}
