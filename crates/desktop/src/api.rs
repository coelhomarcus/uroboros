//! The way to the catalogue and the providers, which run inside the app.
//!
//! The backend keeps the routes of the server it once was, answered in memory: no socket, no
//! token. Its database and HTTP clients need Tokio while GPUI has its own executor, so requests run
//! on a private runtime and GPUI tasks await their `JoinHandle`.

use std::{future::Future, sync::OnceLock};

use reqwest::Url;
use serde::{Serialize, de::DeserializeOwned};
use tokio::{runtime::Runtime, task::JoinHandle};
use uroboros_backend::{
    Backend,
    http::{Method, Request, StatusCode, header},
};
use uroboros_shared::{
    AccountFriends, AccountProfile, AchievementReport, AddPlatformGame, Anime, AnimeInput,
    AnimeOutlook, AnimeResult, Artwork, ArtworkGame, ArtworkKind, ArtworkSource, BoxArt,
    Collection, CollectionInput, CollectionTier, Comic, ComicInput, ComicReadEntry, ComicReadInput,
    ComicResult, CoversSwitched, ErrorBody, Film, FilmInput, FilmResult, FilmWatchEntry,
    FilmWatchInput, FinishedEntry, FinishedInput, FoundOffer, FriendOwner, GalleryImage,
    GalleryInput, GalleryNote, GalleryOwner, Game, GameInput, HidePlatformGame, IntegrationStatus,
    Library, LinkPlatformGame, MalStats, Manga, MangaInput, MangaResult, MatchReport, MediaArt,
    MediaKind, MediaSource, MergeGames, NewsItem, PageArt, Platform, PlatformGame,
    PlayStationOffer, PricePoint, Provider, ReadEntry, ReadInput, RelatedWork, RemovedAnime,
    RemovedComic, RemovedFilm, RemovedGame, RemovedManga, RemovedSeries, SearchResult, Series,
    SeriesInput, SeriesResult, SeriesWatchEntry, SeriesWatchInput, Service, ServiceHealth,
    Showcase, StorePrice, SyncReport, Tier, Translation, TranslationRequest, WatchEntry,
    WatchInput,
};

pub type ApiResult<T> = Result<T, ApiError>;

/// Messages are shown to the user, hence the Portuguese.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ApiError {
    #[error("Esse item não existe mais. Atualize a lista.")]
    NotFound,
    #[error("{0} sem credenciais. Configure em Configurações > Integrações.")]
    NotConfigured(String),
    #[error("O serviço externo falhou: {0}")]
    Upstream(String),
    #[error("Os dados não foram aceitos: {0}")]
    Rejected(String),
    #[error("Erro inesperado: {0}")]
    Other(String),
}

pub fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("the Tokio runtime must start")
    })
}

/// A game to present: of the catalogue, or of an account by its id there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    Game(i64),
    Account(Platform, String),
}

#[derive(Clone)]
pub struct Api {
    backend: Backend,
}

/// One request being put together, as reqwest would.
struct Call {
    method: Method,
    url: Url,
    body: Option<String>,
}

impl Call {
    fn query(mut self, pairs: &[(&str, &str)]) -> Self {
        self.url.query_pairs_mut().extend_pairs(pairs);
        self
    }

    fn json(mut self, body: &impl Serialize) -> ApiResult<Self> {
        self.body = Some(serde_json::to_string(body).map_err(|e| ApiError::Other(e.to_string()))?);
        Ok(self)
    }

    fn body(mut self, body: String) -> Self {
        self.body = Some(body);
        self
    }
}

impl Api {
    pub fn new(backend: Backend) -> Self {
        Self { backend }
    }

    pub fn backend(&self) -> &Backend {
        &self.backend
    }
    /// Runs `request` on the Tokio runtime.
    pub fn spawn<T, F>(&self, request: impl FnOnce(Self) -> F) -> JoinHandle<ApiResult<T>>
    where
        T: Send + 'static,
        F: Future<Output = ApiResult<T>> + Send + 'static,
    {
        runtime().spawn(request(self.clone()))
    }

    pub async fn library(self) -> ApiResult<Library> {
        self.get("library").await
    }

    pub async fn integrations(self) -> ApiResult<IntegrationStatus> {
        self.get("integrations").await
    }

    pub async fn integration_health(self) -> ApiResult<Vec<ServiceHealth>> {
        self.get("integrations/health").await
    }

    /// Asks `service` whether it works, and answers how every service went.
    pub async fn check_integration(self, service: Service) -> ApiResult<Vec<ServiceHealth>> {
        self.post(&format!("integrations/health/{}", service.as_str()))
            .await
    }

    pub async fn create_game(&self, input: GameInput) -> ApiResult<Game> {
        self.with_body(Method::POST, "games", &input).await
    }

    pub async fn update_game(&self, id: i64, input: GameInput) -> ApiResult<Game> {
        self.with_body(Method::PUT, &format!("games/{id}"), &input)
            .await
    }

    pub async fn delete_game(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("games/{id}")).await
    }

    /// Folds `from` into the game `id`, the same game added more than once.
    pub async fn merge_games(self, id: i64, from: Vec<i64>) -> ApiResult<Game> {
        self.with_body(
            Method::POST,
            &format!("games/{id}/merge"),
            &MergeGames { from },
        )
        .await
    }

    /// Takes back the removal of a game, with what hung on it.
    pub async fn restore_game(self, removed: RemovedGame) -> ApiResult<()> {
        let request = self
            .request(Method::POST, "games/restore")?
            .json(&removed)?;
        self.send(request).await.map(drop)
    }

    pub async fn match_game(&self, id: i64) -> ApiResult<MatchReport> {
        self.post(&format!("games/{id}/match")).await
    }

    /// The game with the times the server found. Without them when nothing was found.
    pub async fn find_time_to_beat(&self, id: i64) -> ApiResult<Game> {
        self.post(&format!("games/{id}/time-to-beat")).await
    }

    pub async fn create_anime(&self, input: AnimeInput) -> ApiResult<Anime> {
        self.with_body(Method::POST, "anime", &input).await
    }

    pub async fn update_anime(&self, id: i64, input: AnimeInput) -> ApiResult<Anime> {
        self.with_body(Method::PUT, &format!("anime/{id}"), &input)
            .await
    }

    pub async fn delete_anime(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("anime/{id}")).await
    }

    /// Takes back the removal of an anime, with its watches.
    pub async fn restore_anime(&self, removed: &RemovedAnime) -> ApiResult<()> {
        let request = self.request(Method::POST, "anime/restore")?.json(removed)?;
        self.send(request).await.map(drop)
    }

    /// The anime of `source` that may be the one searched for. MyAnimeList answers when AniList
    /// fails, and each result says where it came from.
    pub async fn search_anime(
        self,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<AnimeResult>> {
        let request = (self.request(Method::GET, "anime/search")?)
            .query(&[("q", &query), ("source", source.as_str())]);
        self.decode(request).await
    }

    /// What MyAnimeList says of one anime now.
    pub async fn mal_anime(self, mal_id: i64) -> ApiResult<AnimeResult> {
        self.get(&format!("anime/mal/{mal_id}")).await
    }

    /// How the users of MyAnimeList rate an anime or a manga now.
    pub async fn mal_stats(self, kind: MediaKind, mal_id: i64) -> ApiResult<MalStats> {
        self.get(&format!("{}/mal/{mal_id}/stats", kind.as_str()))
            .await
    }

    /// The next episode of these anime of the catalogue, and what continues them.
    pub async fn anime_outlook(self, ids: Vec<i64>) -> ApiResult<Vec<AnimeOutlook>> {
        self.with_body(Method::POST, "anime/outlook", &ids).await
    }

    /// What AniList says of one anime now.
    pub async fn anilist_anime(self, anilist_id: i64) -> ApiResult<AnimeResult> {
        self.get(&format!("anime/anilist/{anilist_id}")).await
    }

    pub async fn create_watch(&self, input: WatchInput) -> ApiResult<WatchEntry> {
        self.with_body(Method::POST, "watched", &input).await
    }

    pub async fn update_watch(&self, id: i64, input: WatchInput) -> ApiResult<WatchEntry> {
        self.with_body(Method::PUT, &format!("watched/{id}"), &input)
            .await
    }

    pub async fn delete_watch(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("watched/{id}")).await
    }

    pub async fn create_manga(&self, input: MangaInput) -> ApiResult<Manga> {
        self.with_body(Method::POST, "manga", &input).await
    }

    pub async fn update_manga(&self, id: i64, input: MangaInput) -> ApiResult<Manga> {
        self.with_body(Method::PUT, &format!("manga/{id}"), &input)
            .await
    }

    pub async fn delete_manga(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("manga/{id}")).await
    }

    /// Takes back the removal of a manga, with its reads.
    pub async fn restore_manga(&self, removed: &RemovedManga) -> ApiResult<()> {
        let request = self.request(Method::POST, "manga/restore")?.json(removed)?;
        self.send(request).await.map(drop)
    }

    /// The manga of `source` that may be the one searched for.
    pub async fn search_manga(
        self,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<MangaResult>> {
        let request = (self.request(Method::GET, "manga/search")?)
            .query(&[("q", &query), ("source", source.as_str())]);
        self.decode(request).await
    }

    /// What MyAnimeList says of one manga now.
    pub async fn mal_manga(self, mal_id: i64) -> ApiResult<MangaResult> {
        self.get(&format!("manga/mal/{mal_id}")).await
    }

    /// The covers and banners the sites have of an anime, a manga or a comic, to choose from.
    pub async fn media_art(self, kind: MediaKind, on: OnSites) -> ApiResult<MediaArt> {
        self.get(&media_path("art", kind, on)).await
    }

    /// What is tied to an anime or a manga: what it was made from, what comes before and after it.
    pub async fn media_relations(
        self,
        kind: MediaKind,
        anilist_id: Option<i64>,
        mal_id: Option<i64>,
    ) -> ApiResult<Vec<RelatedWork>> {
        let on = OnSites {
            anilist_id,
            mal_id,
            ..OnSites::default()
        };
        self.get(&media_path("relations", kind, on)).await
    }

    /// Puts the cover of MyAnimeList on every anime and manga that has AniList's.
    pub async fn switch_to_mal_covers(self) -> ApiResult<CoversSwitched> {
        self.post("media/covers/mal").await
    }

    /// What AniList says of one manga now.
    pub async fn anilist_manga(self, anilist_id: i64) -> ApiResult<MangaResult> {
        self.get(&format!("manga/anilist/{anilist_id}")).await
    }

    pub async fn create_read(&self, input: ReadInput) -> ApiResult<ReadEntry> {
        self.with_body(Method::POST, "read", &input).await
    }

    pub async fn update_read(&self, id: i64, input: ReadInput) -> ApiResult<ReadEntry> {
        self.with_body(Method::PUT, &format!("read/{id}"), &input)
            .await
    }

    pub async fn delete_read(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("read/{id}")).await
    }

    pub async fn create_comic(&self, input: ComicInput) -> ApiResult<Comic> {
        self.with_body(Method::POST, "comics", &input).await
    }

    pub async fn update_comic(&self, id: i64, input: ComicInput) -> ApiResult<Comic> {
        self.with_body(Method::PUT, &format!("comics/{id}"), &input)
            .await
    }

    pub async fn delete_comic(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("comics/{id}")).await
    }

    /// Takes back the removal of a comic, with its reads.
    pub async fn restore_comic(&self, removed: &RemovedComic) -> ApiResult<()> {
        let request = (self.request(Method::POST, "comics/restore")?).json(removed)?;
        self.send(request).await.map(drop)
    }

    /// The comics of Comic Vine that may be the one searched for.
    pub async fn search_comics(self, query: String) -> ApiResult<Vec<ComicResult>> {
        let request = (self.request(Method::GET, "comics/search")?).query(&[("q", &query)]);
        self.decode(request).await
    }

    /// What Comic Vine says of one comic now, with what a search leaves out.
    pub async fn comicvine_comic(self, comicvine_id: i64) -> ApiResult<ComicResult> {
        self.get(&format!("comics/comicvine/{comicvine_id}")).await
    }

    pub async fn create_comic_read(&self, input: ComicReadInput) -> ApiResult<ComicReadEntry> {
        self.with_body(Method::POST, "comic-reads", &input).await
    }

    pub async fn update_comic_read(
        &self,
        id: i64,
        input: ComicReadInput,
    ) -> ApiResult<ComicReadEntry> {
        self.with_body(Method::PUT, &format!("comic-reads/{id}"), &input)
            .await
    }

    pub async fn delete_comic_read(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("comic-reads/{id}")).await
    }

    pub async fn create_film(&self, input: FilmInput) -> ApiResult<Film> {
        self.with_body(Method::POST, "films", &input).await
    }

    pub async fn update_film(&self, id: i64, input: FilmInput) -> ApiResult<Film> {
        self.with_body(Method::PUT, &format!("films/{id}"), &input)
            .await
    }

    pub async fn delete_film(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("films/{id}")).await
    }

    /// Takes back the removal of a film, with its watches.
    pub async fn restore_film(&self, removed: &RemovedFilm) -> ApiResult<()> {
        let request = (self.request(Method::POST, "films/restore")?).json(removed)?;
        self.send(request).await.map(drop)
    }

    /// The films of TMDB that may be the one searched for.
    pub async fn search_films(self, query: String) -> ApiResult<Vec<FilmResult>> {
        let request = (self.request(Method::GET, "films/search")?).query(&[("q", &query)]);
        self.decode(request).await
    }

    /// What TMDB says of one film now, with what a search leaves out.
    pub async fn tmdb_film(self, tmdb_id: i64) -> ApiResult<FilmResult> {
        self.get(&format!("films/tmdb/{tmdb_id}")).await
    }

    pub async fn create_film_watch(&self, input: FilmWatchInput) -> ApiResult<FilmWatchEntry> {
        self.with_body(Method::POST, "film-watches", &input).await
    }

    pub async fn update_film_watch(
        &self,
        id: i64,
        input: FilmWatchInput,
    ) -> ApiResult<FilmWatchEntry> {
        self.with_body(Method::PUT, &format!("film-watches/{id}"), &input)
            .await
    }

    pub async fn delete_film_watch(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("film-watches/{id}")).await
    }

    pub async fn create_series(&self, input: SeriesInput) -> ApiResult<Series> {
        self.with_body(Method::POST, "series", &input).await
    }

    pub async fn update_series(&self, id: i64, input: SeriesInput) -> ApiResult<Series> {
        self.with_body(Method::PUT, &format!("series/{id}"), &input)
            .await
    }

    pub async fn delete_series(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("series/{id}")).await
    }

    /// Takes back the removal of a series, with its watches.
    pub async fn restore_series(&self, removed: &RemovedSeries) -> ApiResult<()> {
        let request = (self.request(Method::POST, "series/restore")?).json(removed)?;
        self.send(request).await.map(drop)
    }

    /// The series of TMDB that may be the one searched for.
    pub async fn search_series(self, query: String) -> ApiResult<Vec<SeriesResult>> {
        let request = (self.request(Method::GET, "series/search")?).query(&[("q", &query)]);
        self.decode(request).await
    }

    /// What TMDB says of one series now, with what a search leaves out.
    pub async fn tmdb_series(self, tmdb_id: i64) -> ApiResult<SeriesResult> {
        self.get(&format!("series/tmdb/{tmdb_id}")).await
    }

    pub async fn create_series_watch(
        &self,
        input: SeriesWatchInput,
    ) -> ApiResult<SeriesWatchEntry> {
        self.with_body(Method::POST, "series-watches", &input).await
    }

    pub async fn update_series_watch(
        &self,
        id: i64,
        input: SeriesWatchInput,
    ) -> ApiResult<SeriesWatchEntry> {
        self.with_body(Method::PUT, &format!("series-watches/{id}"), &input)
            .await
    }

    pub async fn delete_series_watch(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("series-watches/{id}")).await
    }

    pub async fn create_finished(&self, input: FinishedInput) -> ApiResult<FinishedEntry> {
        self.with_body(Method::POST, "finished", &input).await
    }

    pub async fn update_finished(&self, id: i64, input: FinishedInput) -> ApiResult<FinishedEntry> {
        self.with_body(Method::PUT, &format!("finished/{id}"), &input)
            .await
    }

    pub async fn create_collection(&self, name: String) -> ApiResult<Collection> {
        let input = CollectionInput { name };
        self.with_body(Method::POST, "collections", &input).await
    }

    pub async fn rename_collection(&self, id: i64, name: String) -> ApiResult<Collection> {
        let input = CollectionInput { name };
        self.with_body(Method::PUT, &format!("collections/{id}"), &input)
            .await
    }

    pub async fn delete_collection(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("collections/{id}")).await
    }

    pub async fn add_to_collection(&self, id: i64, game_id: i64) -> ApiResult<Collection> {
        let path = format!("collections/{id}/games/{game_id}");
        self.decode(self.request(Method::PUT, &path)?).await
    }

    pub async fn remove_from_collection(&self, id: i64, game_id: i64) -> ApiResult<Collection> {
        let path = format!("collections/{id}/games/{game_id}");
        self.decode(self.request(Method::DELETE, &path)?).await
    }

    pub async fn order_collection(&self, id: i64, games: Vec<i64>) -> ApiResult<Collection> {
        self.with_body(Method::PUT, &format!("collections/{id}/order"), &games)
            .await
    }

    pub async fn set_collection_tier(
        &self,
        id: i64,
        game_id: i64,
        tier: Option<Tier>,
    ) -> ApiResult<Collection> {
        let path = format!("collections/{id}/games/{game_id}/tier");
        self.with_body(Method::PUT, &path, &CollectionTier { tier })
            .await
    }

    /// Names an image already in the store as one of the gallery of `owner`.
    pub async fn add_gallery_image(
        &self,
        owner: GalleryOwner,
        input: GalleryInput,
    ) -> ApiResult<GalleryImage> {
        self.with_body(Method::POST, &owner.route(), &input).await
    }

    pub async fn set_gallery_note(&self, id: i64, note: String) -> ApiResult<GalleryImage> {
        self.with_body(Method::PUT, &format!("gallery/{id}"), &GalleryNote { note })
            .await
    }

    pub async fn delete_gallery_image(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("gallery/{id}")).await
    }

    /// The new order of the games to play next, which may add or leave some out.
    pub async fn set_up_next(&self, games: Vec<i64>) -> ApiResult<Vec<i64>> {
        self.with_body(Method::PUT, "up-next", &games).await
    }

    pub async fn delete_finished(&self, id: i64) -> ApiResult<()> {
        self.delete(&format!("finished/{id}")).await
    }

    /// Empties the reviews of every playthrough.
    pub async fn clear_reviews(&self) -> ApiResult<()> {
        self.delete("finished/notes").await
    }

    /// Empties the notes of every game.
    pub async fn clear_notes(&self) -> ApiResult<()> {
        self.delete("games/notes").await
    }

    /// Everything in the catalogue, as the JSON of a backup file.
    pub async fn backup(self) -> ApiResult<String> {
        self.text(self.request(Method::GET, "backup")?).await
    }

    /// Replaces the whole catalogue with a backup file, passed on as it was read.
    pub async fn restore(self, backup: String) -> ApiResult<()> {
        let request = self.request(Method::POST, "restore")?.body(backup);
        self.send(request).await.map(drop)
    }

    pub async fn search(self, provider: Provider, query: String) -> ApiResult<Vec<SearchResult>> {
        let request = self
            .request(Method::GET, "search")?
            .query(&[("provider", provider.as_str()), ("q", &query)]);
        self.decode(request).await
    }

    pub async fn artwork_games(
        self,
        source: ArtworkSource,
        title: String,
    ) -> ApiResult<Vec<ArtworkGame>> {
        let request = self
            .request(Method::GET, "artwork/games")?
            .query(&[("source", artwork_source(source)), ("title", &title)]);
        self.decode(request).await
    }

    /// The small square icon of a game, from SteamGridDB, if it has one.
    pub async fn game_icon(
        self,
        title: String,
        steam_app_id: Option<i64>,
    ) -> ApiResult<Option<String>> {
        let mut request = self
            .request(Method::GET, "icon")?
            .query(&[("title", &title)]);
        if let Some(id) = steam_app_id {
            request = request.query(&[("steam_app_id", &id.to_string())]);
        }
        self.decode(request).await
    }

    /// What to draw the top of the page of a game with, when the user chose nothing.
    pub async fn page_art(self, title: String, steam_app_id: Option<i64>) -> ApiResult<PageArt> {
        let mut request = self
            .request(Method::GET, "page-art")?
            .query(&[("title", &title)]);
        if let Some(id) = steam_app_id {
            request = request.query(&[("steam_app_id", &id.to_string())]);
        }
        self.decode(request).await
    }

    pub async fn box_previews(self) -> ApiResult<std::collections::HashMap<i64, BoxArt>> {
        self.get("box-previews").await
    }

    /// The boxes a game was sold in, the best first. `novel` is its id on VNDB.
    pub async fn game_boxes(self, id: i64, novel: Option<String>) -> ApiResult<Vec<BoxArt>> {
        let mut request = self.request(Method::GET, &format!("games/{id}/boxes"))?;
        if let Some(novel) = novel {
            request = request.query(&[("novel", &novel)]);
        }
        self.decode(request).await
    }

    pub async fn additional_boxes(self, id: i64) -> ApiResult<Vec<BoxArt>> {
        Ok(self.backend.additional_boxes(id).await)
    }

    pub async fn steam_news(self, app_id: i64) -> ApiResult<Vec<NewsItem>> {
        self.get(&format!("steam/apps/{app_id}/news")).await
    }

    pub async fn artwork(
        self,
        source: ArtworkSource,
        kind: ArtworkKind,
        game: Option<i64>,
        title: String,
        steam_app_id: Option<i64>,
    ) -> ApiResult<Vec<Artwork>> {
        let kind = match kind {
            ArtworkKind::Cover => "cover",
            ArtworkKind::Hero => "hero",
            ArtworkKind::Logo => "logo",
        };
        let mut request = self.request(Method::GET, "artwork")?.query(&[
            ("source", artwork_source(source)),
            ("kind", kind),
            ("title", &title),
        ]);
        if let Some(id) = game {
            request = request.query(&[("game", &id.to_string())]);
        }
        if let Some(id) = steam_app_id {
            request = request.query(&[("steam_app_id", &id.to_string())]);
        }
        self.decode(request).await
    }

    pub async fn sync_platform(self, platform: Platform) -> ApiResult<SyncReport> {
        self.post(&format!("platform-games/sync/{}", platform.as_str()))
            .await
    }

    pub async fn add_platform_game(self, request: AddPlatformGame) -> ApiResult<Game> {
        self.with_body(Method::POST, "platform-games/add", &request)
            .await
    }

    pub async fn link_platform_game(&self, link: LinkPlatformGame) -> ApiResult<PlatformGame> {
        self.with_body(Method::PUT, "platform-games/link", &link)
            .await
    }

    /// Of every account linked to a game of the catalogue, or of one account.
    pub async fn achievements(self, subject: Subject) -> ApiResult<AchievementReport> {
        match subject {
            Subject::Game(id) => self.get(&format!("games/{id}/achievements")).await,
            Subject::Account(platform, external_id) => {
                let request = self
                    .request(Method::GET, "platform-games/achievements")?
                    .query(&[
                        ("platform", platform.as_str()),
                        ("external_id", &external_id),
                    ]);
                self.decode(request).await
            }
        }
    }

    /// Screenshots and description of a game, from the stores that know it.
    pub async fn showcase(self, subject: Subject) -> ApiResult<Showcase> {
        match subject {
            Subject::Game(id) => self.get(&format!("games/{id}/showcase")).await,
            Subject::Account(platform, external_id) => {
                let request = self
                    .request(Method::GET, "platform-games/showcase")?
                    .query(&[
                        ("platform", platform.as_str()),
                        ("external_id", &external_id),
                    ]);
                self.decode(request).await
            }
        }
    }

    /// The Steam friends who own an app, and how long each played it.
    pub async fn friends_owning(self, app_id: i64) -> ApiResult<Vec<FriendOwner>> {
        self.get(&format!("steam/apps/{app_id}/friends")).await
    }

    /// The PlayStation friends who played a title, such as `PPSA01234_00`.
    pub async fn friends_playing(self, title_id: String) -> ApiResult<Vec<FriendOwner>> {
        self.get(&format!("playstation/titles/{title_id}/friends"))
            .await
    }

    /// Name and avatar of the connected accounts that have them.
    pub async fn account_profiles(self) -> ApiResult<Vec<AccountProfile>> {
        self.get("accounts/profiles").await
    }

    /// What the friends on the connected accounts are doing.
    pub async fn friends(self) -> ApiResult<Vec<AccountFriends>> {
        self.get("accounts/friends").await
    }

    /// The Portuguese of a text, or with `cached_only` only one made before, which is free.
    pub async fn translate(self, request: TranslationRequest) -> ApiResult<Option<Translation>> {
        self.with_body(Method::POST, "translations", &request).await
    }

    /// Prices of the apps Steam sells. Free ones are left out.
    pub async fn steam_prices(self, app_ids: Vec<i64>) -> ApiResult<Vec<StorePrice>> {
        self.with_body(Method::POST, "prices/steam", &app_ids).await
    }

    pub async fn playstation_offers(
        self,
        product_ids: Vec<String>,
    ) -> ApiResult<Vec<PlayStationOffer>> {
        self.with_body(Method::POST, "prices/playstation", &product_ids)
            .await
    }

    pub async fn playstation_offers_by_title(
        self,
        titles: Vec<String>,
    ) -> ApiResult<Vec<FoundOffer>> {
        self.with_body(Method::POST, "prices/playstation/search", &titles)
            .await
    }

    pub async fn playstation_price_history(self, product_id: String) -> ApiResult<Vec<PricePoint>> {
        let request = self.request(
            Method::GET,
            &format!("prices/playstation/{product_id}/history"),
        )?;
        self.decode(request).await
    }

    pub async fn steam_price_history(self, app_id: i64) -> ApiResult<Vec<PricePoint>> {
        let request = self.request(Method::GET, &format!("prices/steam/{app_id}/history"))?;
        self.decode(request).await
    }

    pub async fn hide_platform_game(&self, request: HidePlatformGame) -> ApiResult<PlatformGame> {
        self.with_body(Method::PUT, "platform-games/hidden", &request)
            .await
    }

    fn request(&self, method: Method, path: &str) -> ApiResult<Call> {
        // Only the path and the query reach the routes; the host is a placeholder.
        let url = Url::parse("http://uroboros.invalid/api/")
            .and_then(|base| base.join(path))
            .map_err(|e| ApiError::Other(e.to_string()))?;
        Ok(Call {
            method,
            url,
            body: None,
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> ApiResult<T> {
        self.decode(self.request(Method::GET, path)?).await
    }

    async fn post<T: DeserializeOwned>(&self, path: &str) -> ApiResult<T> {
        self.decode(self.request(Method::POST, path)?).await
    }

    async fn with_body<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &impl Serialize,
    ) -> ApiResult<T> {
        self.decode(self.request(method, path)?.json(body)?).await
    }

    async fn delete(&self, path: &str) -> ApiResult<()> {
        self.send(self.request(Method::DELETE, path)?)
            .await
            .map(drop)
    }

    async fn decode<T: DeserializeOwned>(&self, call: Call) -> ApiResult<T> {
        let body = self.send(call).await?;
        serde_json::from_slice(&body).map_err(|e| ApiError::Other(e.to_string()))
    }

    async fn text(&self, call: Call) -> ApiResult<String> {
        let body = self.send(call).await?;
        String::from_utf8(body).map_err(|e| ApiError::Other(e.to_string()))
    }

    async fn send(&self, call: Call) -> ApiResult<Vec<u8>> {
        let target = match call.url.query() {
            Some(query) => format!("{}?{query}", call.url.path()),
            None => call.url.path().to_owned(),
        };
        let request = Request::builder()
            .method(call.method)
            .uri(target)
            .header(header::CONTENT_TYPE, "application/json")
            .body(call.body.unwrap_or_default().into())
            .map_err(|e| ApiError::Other(e.to_string()))?;
        let (status, body) = self.backend.call(request).await;
        if status.is_success() {
            return Ok(body.to_vec());
        }
        let detail = serde_json::from_slice::<ErrorBody>(&body)
            .map_or_else(|_| status.to_string(), |body| body.error);
        Err(match status {
            StatusCode::NOT_FOUND => ApiError::NotFound,
            StatusCode::CONFLICT => {
                // The backend answers in English: only the name of the provider is shown.
                let name = detail.trim_end_matches(" is not configured");
                ApiError::NotConfigured(name.to_owned())
            }
            StatusCode::BAD_GATEWAY => ApiError::Upstream(detail),
            StatusCode::UNPROCESSABLE_ENTITY => ApiError::Rejected(detail),
            _ => ApiError::Other(detail),
        })
    }
}

/// What an anime, a manga or a comic is on each site that describes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnSites {
    pub anilist_id: Option<i64>,
    pub mal_id: Option<i64>,
    /// Of a comic only, which has no other.
    pub comicvine_id: Option<i64>,
    /// Of a film or a series only. TMDB numbers the two apart, so it says nothing without its kind.
    pub tmdb_id: Option<i64>,
}

impl OnSites {
    /// The site that describes it, and what it is there: AniList when more than one does.
    pub fn source(&self) -> Option<(MediaSource, i64)> {
        [
            (MediaSource::Anilist, self.anilist_id),
            (MediaSource::Mal, self.mal_id),
            (MediaSource::ComicVine, self.comicvine_id),
            (MediaSource::Tmdb, self.tmdb_id),
        ]
        .into_iter()
        .find_map(|(source, id)| Some((source, id?)))
    }
}

/// Asks something of an anime, a manga or a comic by its ids on the sites.
fn media_path(what: &str, kind: MediaKind, on: OnSites) -> String {
    let ids = [
        ("anilist_id", on.anilist_id),
        ("mal_id", on.mal_id),
        ("comicvine_id", on.comicvine_id),
        ("tmdb_id", on.tmdb_id),
    ];
    (ids.into_iter())
        .filter_map(|(name, id)| Some((name, id?)))
        .fold(
            format!("media/{what}?kind={}", kind.as_str()),
            |path, (name, id)| format!("{path}&{name}={id}"),
        )
}

fn artwork_source(source: ArtworkSource) -> &'static str {
    match source {
        ArtworkSource::Steamgriddb => "steamgriddb",
        ArtworkSource::Rawg => "rawg",
    }
}

#[cfg(test)]
mod tests {
    use super::{MediaKind, OnSites, media_path};

    #[test]
    fn asks_for_a_series_as_one() {
        let on = OnSites {
            tmdb_id: Some(1396),
            ..OnSites::default()
        };
        assert_eq!(
            media_path("art", MediaKind::Series, on),
            "media/art?kind=series&tmdb_id=1396"
        );
    }
}
