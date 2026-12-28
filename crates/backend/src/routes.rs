//! The API the desktop speaks. The router is served in memory, never on a socket: the requests
//! are built and answered inside the app, which keeps the HTTP shape the tests drive.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, PoisonError, RwLock},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post, put},
};
use chrono::{TimeDelta, Utc};
use futures_util::StreamExt as _;
use serde::Deserialize;
use uroboros_shared::{
    AccountArtwork, AccountFriends, AccountProfile, AchievementReport, AddPlatformGame, Anime,
    AnimeInput, AnimeOutlook, AnimeResult, Artwork, ArtworkGame, ArtworkKind, ArtworkSource,
    BACKUP_VERSION, Backup, BoxArt, Collection, CollectionInput, CollectionTier, Comic, ComicInput,
    ComicReadEntry, ComicReadInput, ComicResult, CoversSwitched, Film, FilmInput, FilmResult,
    FilmWatchEntry, FilmWatchInput, FinishedEntry, FinishedInput, FoundOffer, FriendOwner,
    GalleryImage, GalleryInput, GalleryNote, GalleryOwner, Game, GameInput, GameStatus,
    HidePlatformGame, IntegrationStatus, Library, LinkPlatformGame, LogoPlace, MalStats, Manga,
    MangaInput, MangaResult, MatchReport, MediaArt, MediaKind, MediaSource, MergeGames, NewsItem,
    PageArt, Platform, PlatformGame, PlayStationOffer, PricePoint, Provider, ReadEntry, ReadInput,
    RelatedWork, RemovedAnime, RemovedComic, RemovedFilm, RemovedGame, RemovedManga, RemovedSeries,
    SearchResult, Series, SeriesInput, SeriesResult, SeriesWatchEntry, SeriesWatchInput, Service,
    ServiceHealth, Showcase, StorePrice, SyncReport, Translation, TranslationRequest, WatchEntry,
    WatchInput,
};

use crate::{
    config::Credentials,
    db::Db,
    error::{Error, Result},
    integrations::{BoxedGame, Endpoints, Health, Integrations},
    matching, showcase, sync,
};

const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// A backup carries every account game, which outgrows the usual limit.
const MAX_BACKUP_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub providers: Providers,
    pub syncs: sync::Running,
    pub boxes_read: tokio::sync::watch::Sender<sync::BoxIndex>,
    /// Changes each time a sync nobody asked for changed something.
    pub synced: tokio::sync::watch::Sender<()>,
}

impl AppState {
    /// The clients as the settings were when this was called. A request keeps the ones it
    /// started with even if the user saves other settings meanwhile.
    pub fn integrations(&self) -> Arc<Integrations> {
        self.providers.current()
    }
}

/// The clients of the providers, rebuilt whenever the user saves their settings.
#[derive(Clone)]
pub struct Providers {
    current: Arc<RwLock<Arc<Integrations>>>,
    endpoints: Endpoints,
    /// Outlives the clients, so that saving the keys of one service keeps how the others went.
    health: Health,
}

impl Providers {
    pub fn new(credentials: Credentials, endpoints: Endpoints) -> Result<Self> {
        let health = Health::default();
        let integrations =
            Integrations::new(credentials, endpoints.clone())?.with_health(health.clone());
        Ok(Self {
            current: Arc::new(RwLock::new(Arc::new(integrations))),
            endpoints,
            health,
        })
    }

    pub fn current(&self) -> Arc<Integrations> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Starts over with other credentials. What the old clients kept, such as sign-ins and the
    /// friends read a moment ago, goes with them.
    /// How the `changed` services went is forgotten: it says nothing of their new credentials.
    pub fn reconfigure(&self, credentials: Credentials, changed: &[Service]) -> Result<()> {
        self.health.forget(changed);
        let integrations = Integrations::new(credentials, self.endpoints.clone())?
            .with_health(self.health.clone());
        let integrations = Arc::new(integrations);
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = integrations;
        Ok(())
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/library", get(library))
        .route("/games", post(create_game))
        .route("/games/{id}", put(update_game).delete(delete_game))
        .route("/games/restore", post(restore_game))
        .route("/games/{id}/merge", post(merge_games))
        .route("/games/notes", delete(clear_notes))
        .route("/games/{id}/match", post(match_game))
        .route("/games/{id}/time-to-beat", post(find_time_to_beat))
        .route("/games/{id}/achievements", get(achievements))
        .route("/games/{id}/showcase", get(game_showcase))
        .route("/collections", post(create_collection))
        .route(
            "/collections/{id}",
            put(rename_collection).delete(delete_collection),
        )
        .route(
            "/collections/{id}/games/{game_id}",
            put(add_to_collection).delete(remove_from_collection),
        )
        .route("/collections/{id}/order", put(order_collection))
        .route(
            "/collections/{id}/games/{game_id}/tier",
            put(set_collection_tier),
        )
        .route("/up-next", put(set_up_next))
        .route("/games/{id}/gallery", post(add_game_image))
        .route("/anime/{id}/gallery", post(add_anime_image))
        .route("/manga/{id}/gallery", post(add_manga_image))
        .route("/comics/{id}/gallery", post(add_comic_image))
        .route("/films/{id}/gallery", post(add_film_image))
        .route("/series/{id}/gallery", post(add_series_image))
        .route(
            "/gallery/{id}",
            put(set_gallery_note).delete(delete_gallery_image),
        )
        .route("/finished", post(create_finished))
        .route("/finished/{id}", put(update_finished))
        .route("/finished/notes", delete(clear_reviews))
        .route("/finished/{id}", delete(delete_finished))
        .route("/anime", post(create_anime))
        .route("/anime/{id}", put(update_anime).delete(delete_anime))
        .route("/anime/restore", post(restore_anime))
        .route("/anime/search", get(search_anime))
        .route("/anime/outlook", post(anime_outlook))
        .route("/anime/anilist/{anilist_id}", get(anilist_anime))
        .route("/anime/mal/{mal_id}", get(mal_anime))
        .route("/anime/mal/{mal_id}/stats", get(mal_anime_stats))
        .route("/watched", post(create_watch))
        .route("/watched/{id}", put(update_watch).delete(delete_watch))
        .route("/manga", post(create_manga))
        .route("/manga/{id}", put(update_manga).delete(delete_manga))
        .route("/manga/restore", post(restore_manga))
        .route("/manga/search", get(search_manga))
        .route("/manga/anilist/{anilist_id}", get(anilist_manga))
        .route("/manga/mal/{mal_id}", get(mal_manga))
        .route("/manga/mal/{mal_id}/stats", get(mal_manga_stats))
        .route("/media/art", get(media_art))
        .route("/media/relations", get(media_relations))
        .route("/media/covers/mal", post(switch_to_mal_covers))
        .route("/read", post(create_read))
        .route("/read/{id}", put(update_read).delete(delete_read))
        .route("/comics", post(create_comic))
        .route("/comics/{id}", put(update_comic).delete(delete_comic))
        .route("/comics/restore", post(restore_comic))
        .route("/comics/search", get(search_comics))
        .route("/comics/comicvine/{comicvine_id}", get(comicvine_comic))
        .route("/comic-reads", post(create_comic_read))
        .route(
            "/comic-reads/{id}",
            put(update_comic_read).delete(delete_comic_read),
        )
        .route("/films", post(create_film))
        .route("/films/{id}", put(update_film).delete(delete_film))
        .route("/films/restore", post(restore_film))
        .route("/films/search", get(search_films))
        .route("/films/tmdb/{tmdb_id}", get(tmdb_film))
        .route("/film-watches", post(create_film_watch))
        .route(
            "/film-watches/{id}",
            put(update_film_watch).delete(delete_film_watch),
        )
        .route("/series", post(create_series))
        .route("/series/{id}", put(update_series).delete(delete_series))
        .route("/series/restore", post(restore_series))
        .route("/series/search", get(search_series))
        .route("/series/tmdb/{tmdb_id}", get(tmdb_series))
        .route("/series-watches", post(create_series_watch))
        .route(
            "/series-watches/{id}",
            put(update_series_watch).delete(delete_series_watch),
        )
        .route("/integrations", get(integrations))
        .route("/integrations/health", get(integration_health))
        .route("/integrations/health/{service}", post(check_integration))
        .route("/search", get(search))
        .route("/artwork", get(artwork))
        .route("/artwork/games", get(artwork_games))
        .route("/page-art", get(page_art))
        .route("/icon", get(game_icon))
        .route("/box-previews", get(box_previews))
        .route("/games/{id}/boxes", get(game_boxes))
        .route("/prices/steam", post(steam_prices))
        .route("/prices/steam/{app_id}/history", get(steam_price_history))
        .route("/prices/playstation", post(playstation_offers))
        .route(
            "/prices/playstation/search",
            post(playstation_offers_by_title),
        )
        .route(
            "/prices/playstation/{product_id}/history",
            get(playstation_price_history),
        )
        .route("/translations", post(translate))
        .route("/accounts/profiles", get(account_profiles))
        .route("/accounts/friends", get(account_friends))
        .route("/steam/apps/{app_id}/friends", get(friends_owning))
        .route(
            "/playstation/titles/{title_id}/friends",
            get(friends_playing),
        )
        .route("/steam/apps/{app_id}/news", get(steam_news))
        .route("/platform-games/sync/{platform}", post(sync_platform))
        .route("/platform-games/add", post(add_platform_game))
        .route("/platform-games/link", put(link_platform_game))
        .route("/platform-games/showcase", get(platform_game_showcase))
        .route(
            "/platform-games/achievements",
            get(platform_game_achievements),
        )
        .route("/platform-games/hidden", put(hide_platform_game))
        .route("/platform-games/artwork", put(set_account_artwork))
        .route("/backup", get(backup))
        .route(
            "/restore",
            post(restore).layer(DefaultBodyLimit::max(MAX_BACKUP_BYTES)),
        );
    Router::new()
        .nest("/api", api)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

async fn library(State(state): State<AppState>) -> Result<Json<Library>> {
    Ok(Json(state.db.library().await?))
}

async fn create_game(
    State(state): State<AppState>,
    Json(input): Json<GameInput>,
) -> Result<(StatusCode, Json<Game>)> {
    let game = state.db.create_game(&clean_game(input)?).await?;
    Ok((StatusCode::CREATED, Json(game)))
}

async fn update_game(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GameInput>,
) -> Result<Json<Game>> {
    Ok(Json(state.db.update_game(id, &clean_game(input)?).await?))
}

async fn delete_game(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_game(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Folds other games of the catalogue into this one.
async fn merge_games(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<MergeGames>,
) -> Result<Json<Game>> {
    if request.from.is_empty() {
        return Err(Error::Invalid("nothing to merge".into()));
    }
    Ok(Json(state.db.merge_games(id, &request.from).await?))
}

/// Takes back the removal of a game, with what hung on it.
async fn restore_game(
    State(state): State<AppState>,
    Json(removed): Json<RemovedGame>,
) -> Result<StatusCode> {
    state.db.restore_game(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A collection needs a name, without the spaces around it.
fn collection_name(input: CollectionInput) -> Result<String> {
    match clean_text(Some(input.name)) {
        Some(name) => Ok(name),
        None => Err(Error::Invalid("a collection needs a name".into())),
    }
}

async fn create_collection(
    State(state): State<AppState>,
    Json(input): Json<CollectionInput>,
) -> Result<(StatusCode, Json<Collection>)> {
    let collection = state.db.create_collection(&collection_name(input)?).await?;
    Ok((StatusCode::CREATED, Json(collection)))
}

async fn rename_collection(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<CollectionInput>,
) -> Result<Json<Collection>> {
    let name = collection_name(input)?;
    Ok(Json(state.db.rename_collection(id, &name).await?))
}

async fn delete_collection(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state.db.delete_collection(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_to_collection(
    State(state): State<AppState>,
    Path((id, game_id)): Path<(i64, i64)>,
) -> Result<Json<Collection>> {
    Ok(Json(state.db.add_to_collection(id, game_id).await?))
}

async fn remove_from_collection(
    State(state): State<AppState>,
    Path((id, game_id)): Path<(i64, i64)>,
) -> Result<Json<Collection>> {
    Ok(Json(state.db.remove_from_collection(id, game_id).await?))
}

async fn order_collection(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(games): Json<Vec<i64>>,
) -> Result<Json<Collection>> {
    Ok(Json(state.db.order_collection(id, &games).await?))
}

async fn set_collection_tier(
    State(state): State<AppState>,
    Path((id, game_id)): Path<(i64, i64)>,
    Json(input): Json<CollectionTier>,
) -> Result<Json<Collection>> {
    Ok(Json(
        state
            .db
            .set_collection_tier(id, game_id, input.tier)
            .await?,
    ))
}

async fn add_game_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Game(id), input).await
}

async fn add_anime_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Anime(id), input).await
}

async fn add_manga_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Manga(id), input).await
}

async fn add_comic_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Comic(id), input).await
}

async fn add_film_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Film(id), input).await
}

async fn add_series_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryInput>,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    add_gallery_image(&state, GalleryOwner::Series(id), input).await
}

async fn add_gallery_image(
    state: &AppState,
    owner: GalleryOwner,
    input: GalleryInput,
) -> Result<(StatusCode, Json<GalleryImage>)> {
    if !input.is_valid() {
        return Err(Error::Invalid("not an image of the gallery".into()));
    }
    let image = state.db.add_gallery_image(owner, &input).await?;
    Ok((StatusCode::CREATED, Json(image)))
}

async fn set_gallery_note(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<GalleryNote>,
) -> Result<Json<GalleryImage>> {
    let image = state.db.set_gallery_note(id, input.note.trim()).await?;
    Ok(Json(image))
}

async fn delete_gallery_image(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state.db.delete_gallery_image(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The whole queue at once: adding, taking out and moving a game are all a new order.
async fn set_up_next(
    State(state): State<AppState>,
    Json(games): Json<Vec<i64>>,
) -> Result<Json<Vec<i64>>> {
    if let Some(game) = repeated(&games) {
        return Err(Error::Invalid(format!("game {game} is in the queue twice")));
    }
    Ok(Json(state.db.set_up_next(&games).await?))
}

fn repeated(games: &[i64]) -> Option<i64> {
    let mut seen = HashSet::new();
    games.iter().copied().find(|game| !seen.insert(*game))
}

async fn match_game(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<MatchReport>> {
    let game = state.db.game(id).await?;
    let linked = state.db.platform_games_of(id).await?;
    let found = matching::describe(&state.integrations(), &game.data, &linked).await?;
    let game = state.db.apply_match(id, &game.data.title, &found).await?;
    Ok(Json(MatchReport { game }))
}

async fn achievements(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<AchievementReport>> {
    state.db.game(id).await?;
    let linked = state.db.platform_games_of(id).await?;
    Ok(Json(state.integrations().achievements(&linked).await))
}

async fn game_showcase(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Showcase>> {
    let game = state.db.game(id).await?;
    let linked = state.db.platform_games_of(id).await?;
    let found = showcase::of_game(&state.integrations(), &game.data, &linked).await?;
    Ok(Json(found))
}

#[derive(Deserialize)]
struct PlatformGameParams {
    platform: Platform,
    external_id: String,
}

async fn platform_game_showcase(
    State(state): State<AppState>,
    Query(params): Query<PlatformGameParams>,
) -> Result<Json<Showcase>> {
    let game = state
        .db
        .platform_game(params.platform, &params.external_id)
        .await?;
    let found = showcase::of_account_game(&state.integrations(), &game).await?;
    Ok(Json(found))
}

/// Those of one account, for a game that is not in the catalogue.
async fn platform_game_achievements(
    State(state): State<AppState>,
    Query(params): Query<PlatformGameParams>,
) -> Result<Json<AchievementReport>> {
    let game = (state.db)
        .platform_game(params.platform, &params.external_id)
        .await?;
    Ok(Json(state.integrations().achievements(&[game]).await))
}

/// Looks the times up again. When nothing is found, the times already known stay.
async fn find_time_to_beat(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Game>> {
    let game = state.db.game(id).await?;
    match matching::time_to_beat(&state.integrations(), &game.data).await? {
        Some(times) => Ok(Json(state.db.set_time_to_beat(id, &times).await?)),
        None => Ok(Json(game)),
    }
}

async fn create_finished(
    State(state): State<AppState>,
    Json(input): Json<FinishedInput>,
) -> Result<(StatusCode, Json<FinishedEntry>)> {
    let entry = state.db.create_finished(&clean_finished(input)?).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_finished(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<FinishedInput>,
) -> Result<Json<FinishedEntry>> {
    let input = clean_finished(input)?;
    Ok(Json(state.db.update_finished(id, &input).await?))
}

async fn delete_finished(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_finished(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_anime(
    State(state): State<AppState>,
    Json(input): Json<AnimeInput>,
) -> Result<(StatusCode, Json<Anime>)> {
    let anime = state.db.create_anime(&clean_anime(input)?).await?;
    Ok((StatusCode::CREATED, Json(anime)))
}

async fn update_anime(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<AnimeInput>,
) -> Result<Json<Anime>> {
    Ok(Json(state.db.update_anime(id, &clean_anime(input)?).await?))
}

async fn delete_anime(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_anime(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes back the removal of an anime, with its watches.
async fn restore_anime(
    State(state): State<AppState>,
    Json(removed): Json<RemovedAnime>,
) -> Result<StatusCode> {
    state.db.restore_anime(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct MediaSearch {
    q: String,
    /// AniList unless MyAnimeList is asked for.
    #[serde(default)]
    source: MediaSource,
}

#[derive(Deserialize)]
struct MediaParams {
    kind: MediaKind,
    anilist_id: Option<i64>,
    mal_id: Option<i64>,
    comicvine_id: Option<i64>,
    tmdb_id: Option<i64>,
}

/// The covers and banners to choose from for one of the catalogue. Nothing is saved: choosing one
/// is an edit the user makes.
async fn media_art(
    State(state): State<AppState>,
    Query(params): Query<MediaParams>,
) -> Result<Json<MediaArt>> {
    let integrations = state.integrations();
    let art = match params.kind {
        MediaKind::Comic => match params.comicvine_id {
            Some(id) => integrations.comic_art(id).await?,
            None => MediaArt::default(),
        },
        kind @ (MediaKind::Film | MediaKind::Series) => match params.tmdb_id {
            Some(id) => integrations.tmdb_art(kind, id).await?,
            None => MediaArt::default(),
        },
        kind => (integrations.media_art(kind, params.anilist_id, params.mal_id)).await,
    };
    Ok(Json(art))
}

/// What is tied to an anime or a manga, for its page. Nothing is saved.
async fn media_relations(
    State(state): State<AppState>,
    Query(params): Query<MediaParams>,
) -> Result<Json<Vec<RelatedWork>>> {
    let integrations = state.integrations();
    let related = integrations
        .relations(params.kind, params.anilist_id, params.mal_id)
        .await?;
    Ok(Json(related))
}

/// Puts the cover of MyAnimeList on every anime and manga that has AniList's and that MyAnimeList
/// knows, as the user asked. One MyAnimeList has no cover of, or that it fails on, keeps its own.
async fn switch_to_mal_covers(State(state): State<AppState>) -> Result<Json<CoversSwitched>> {
    /// Asked at once, as for the covers of a search.
    const AT_ONCE: usize = 6;
    let integrations = state.integrations();
    if !integrations.has_mal() {
        return Err(Error::NotConfigured("MyAnimeList"));
    }
    let candidates = state.db.anilist_covers().await?;
    let checked = candidates.len();
    let found: Vec<_> = futures_util::stream::iter(candidates)
        .map(|(kind, id, mal_id)| {
            let integrations = integrations.clone();
            async move { (kind, id, integrations.mal_cover(kind, mal_id).await) }
        })
        .buffered(AT_ONCE)
        .collect()
        .await;
    let mut changed = 0;
    for (kind, id, cover) in found {
        match cover {
            Ok(Some(url)) => {
                state.db.set_media_cover(kind, id, &url).await?;
                changed += 1;
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, id, "no cover from MyAnimeList"),
        }
    }
    Ok(Json(CoversSwitched { checked, changed }))
}

async fn search_anime(
    State(state): State<AppState>,
    Query(params): Query<MediaSearch>,
) -> Result<Json<Vec<AnimeResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    Ok(Json(
        state
            .integrations()
            .search_anime(params.source, query)
            .await?,
    ))
}

/// What AniList says of one anime now. Nothing is saved: bringing one of the catalogue up to date
/// is an edit the user makes.
async fn anilist_anime(
    State(state): State<AppState>,
    Path(anilist_id): Path<i64>,
) -> Result<Json<AnimeResult>> {
    match state.integrations().anime(anilist_id).await? {
        Some(anime) => Ok(Json(anime)),
        None => Err(Error::NotFound("AniList anime")),
    }
}

/// The next episode of each of these anime of the catalogue and what continues it, as AniList says
/// now. Nothing is saved.
async fn anime_outlook(
    State(state): State<AppState>,
    Json(ids): Json<HashSet<i64>>,
) -> Result<Json<Vec<AnimeOutlook>>> {
    let mut anime = state.db.anime_ids().await?;
    anime.retain(|anime| ids.contains(&anime.id));
    if anime.is_empty() {
        return Ok(Json(Vec::new()));
    }
    Ok(Json(state.integrations().outlooks(&anime).await?))
}

/// What MyAnimeList says of one anime now. Nothing is saved.
async fn mal_anime(
    State(state): State<AppState>,
    Path(mal_id): Path<i64>,
) -> Result<Json<AnimeResult>> {
    match state.integrations().mal_anime(mal_id).await? {
        Some(anime) => Ok(Json(anime)),
        None => Err(Error::NotFound("MyAnimeList anime")),
    }
}

/// How the users of MyAnimeList rate an anime now, for its page. Nothing is kept.
async fn mal_anime_stats(
    State(state): State<AppState>,
    Path(mal_id): Path<i64>,
) -> Result<Json<MalStats>> {
    match state
        .integrations()
        .mal_stats(MediaKind::Anime, mal_id)
        .await?
    {
        Some(stats) => Ok(Json(stats)),
        None => Err(Error::NotFound("MyAnimeList anime")),
    }
}

async fn mal_manga(
    State(state): State<AppState>,
    Path(mal_id): Path<i64>,
) -> Result<Json<MangaResult>> {
    match state.integrations().mal_manga(mal_id).await? {
        Some(manga) => Ok(Json(manga)),
        None => Err(Error::NotFound("MyAnimeList manga")),
    }
}

async fn mal_manga_stats(
    State(state): State<AppState>,
    Path(mal_id): Path<i64>,
) -> Result<Json<MalStats>> {
    match state
        .integrations()
        .mal_stats(MediaKind::Manga, mal_id)
        .await?
    {
        Some(stats) => Ok(Json(stats)),
        None => Err(Error::NotFound("MyAnimeList manga")),
    }
}

async fn create_watch(
    State(state): State<AppState>,
    Json(input): Json<WatchInput>,
) -> Result<(StatusCode, Json<WatchEntry>)> {
    let entry = state.db.create_watch(&clean_watch(input)?).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_watch(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<WatchInput>,
) -> Result<Json<WatchEntry>> {
    Ok(Json(state.db.update_watch(id, &clean_watch(input)?).await?))
}

async fn delete_watch(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_watch(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_manga(
    State(state): State<AppState>,
    Json(input): Json<MangaInput>,
) -> Result<(StatusCode, Json<Manga>)> {
    let manga = state.db.create_manga(&clean_manga(input)?).await?;
    Ok((StatusCode::CREATED, Json(manga)))
}

async fn update_manga(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<MangaInput>,
) -> Result<Json<Manga>> {
    Ok(Json(state.db.update_manga(id, &clean_manga(input)?).await?))
}

async fn delete_manga(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_manga(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes back the removal of a manga, with its reads.
async fn restore_manga(
    State(state): State<AppState>,
    Json(removed): Json<RemovedManga>,
) -> Result<StatusCode> {
    state.db.restore_manga(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn search_manga(
    State(state): State<AppState>,
    Query(params): Query<MediaSearch>,
) -> Result<Json<Vec<MangaResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    Ok(Json(
        state
            .integrations()
            .search_manga(params.source, query)
            .await?,
    ))
}

/// What AniList says of one manga now. Nothing is saved.
async fn anilist_manga(
    State(state): State<AppState>,
    Path(anilist_id): Path<i64>,
) -> Result<Json<MangaResult>> {
    match state.integrations().manga(anilist_id).await? {
        Some(manga) => Ok(Json(manga)),
        None => Err(Error::NotFound("AniList manga")),
    }
}

async fn create_read(
    State(state): State<AppState>,
    Json(input): Json<ReadInput>,
) -> Result<(StatusCode, Json<ReadEntry>)> {
    let entry = state.db.create_read(&clean_read(input)?).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_read(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ReadInput>,
) -> Result<Json<ReadEntry>> {
    Ok(Json(state.db.update_read(id, &clean_read(input)?).await?))
}

async fn delete_read(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_read(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_comic(
    State(state): State<AppState>,
    Json(input): Json<ComicInput>,
) -> Result<(StatusCode, Json<Comic>)> {
    let comic = state.db.create_comic(&clean_comic(input)?).await?;
    Ok((StatusCode::CREATED, Json(comic)))
}

async fn update_comic(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ComicInput>,
) -> Result<Json<Comic>> {
    Ok(Json(state.db.update_comic(id, &clean_comic(input)?).await?))
}

async fn delete_comic(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_comic(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes back the removal of a comic, with its reads.
async fn restore_comic(
    State(state): State<AppState>,
    Json(removed): Json<RemovedComic>,
) -> Result<StatusCode> {
    state.db.restore_comic(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ComicSearch {
    q: String,
}

async fn search_comics(
    State(state): State<AppState>,
    Query(params): Query<ComicSearch>,
) -> Result<Json<Vec<ComicResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    Ok(Json(state.integrations().search_comics(query).await?))
}

/// What Comic Vine says of one comic now. Nothing is saved.
async fn comicvine_comic(
    State(state): State<AppState>,
    Path(comicvine_id): Path<i64>,
) -> Result<Json<ComicResult>> {
    match state.integrations().comic(comicvine_id).await? {
        Some(comic) => Ok(Json(comic)),
        None => Err(Error::NotFound("Comic Vine comic")),
    }
}

async fn create_comic_read(
    State(state): State<AppState>,
    Json(input): Json<ComicReadInput>,
) -> Result<(StatusCode, Json<ComicReadEntry>)> {
    let entry = (state.db.create_comic_read(&clean_comic_read(input)?)).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_comic_read(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ComicReadInput>,
) -> Result<Json<ComicReadEntry>> {
    let entry = (state.db.update_comic_read(id, &clean_comic_read(input)?)).await?;
    Ok(Json(entry))
}

async fn delete_comic_read(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state.db.delete_comic_read(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_film(
    State(state): State<AppState>,
    Json(input): Json<FilmInput>,
) -> Result<(StatusCode, Json<Film>)> {
    let film = state.db.create_film(&clean_film(input)?).await?;
    Ok((StatusCode::CREATED, Json(film)))
}

async fn update_film(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<FilmInput>,
) -> Result<Json<Film>> {
    Ok(Json(state.db.update_film(id, &clean_film(input)?).await?))
}

async fn delete_film(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_film(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes back the removal of a film, with its watches.
async fn restore_film(
    State(state): State<AppState>,
    Json(removed): Json<RemovedFilm>,
) -> Result<StatusCode> {
    state.db.restore_film(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn search_films(
    State(state): State<AppState>,
    Query(params): Query<TmdbSearch>,
) -> Result<Json<Vec<FilmResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    Ok(Json(state.integrations().search_films(query).await?))
}

/// What TMDB says of one film now. Nothing is saved.
async fn tmdb_film(
    State(state): State<AppState>,
    Path(tmdb_id): Path<i64>,
) -> Result<Json<FilmResult>> {
    match state.integrations().film(tmdb_id).await? {
        Some(film) => Ok(Json(film)),
        None => Err(Error::NotFound("film")),
    }
}

async fn create_film_watch(
    State(state): State<AppState>,
    Json(input): Json<FilmWatchInput>,
) -> Result<(StatusCode, Json<FilmWatchEntry>)> {
    let entry = (state.db.create_film_watch(&clean_film_watch(input)?)).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_film_watch(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<FilmWatchInput>,
) -> Result<Json<FilmWatchEntry>> {
    let entry = (state.db.update_film_watch(id, &clean_film_watch(input)?)).await?;
    Ok(Json(entry))
}

async fn delete_film_watch(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state.db.delete_film_watch(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct TmdbSearch {
    q: String,
}

async fn create_series(
    State(state): State<AppState>,
    Json(input): Json<SeriesInput>,
) -> Result<(StatusCode, Json<Series>)> {
    let series = state.db.create_series(&clean_series(input)?).await?;
    Ok((StatusCode::CREATED, Json(series)))
}

async fn update_series(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<SeriesInput>,
) -> Result<Json<Series>> {
    Ok(Json(
        state.db.update_series(id, &clean_series(input)?).await?,
    ))
}

async fn delete_series(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode> {
    state.db.delete_series(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes back the removal of a series, with its watches.
async fn restore_series(
    State(state): State<AppState>,
    Json(removed): Json<RemovedSeries>,
) -> Result<StatusCode> {
    state.db.restore_series(&removed).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn search_series(
    State(state): State<AppState>,
    Query(params): Query<TmdbSearch>,
) -> Result<Json<Vec<SeriesResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    Ok(Json(state.integrations().search_series(query).await?))
}

/// What TMDB says of one series now. Nothing is saved.
async fn tmdb_series(
    State(state): State<AppState>,
    Path(tmdb_id): Path<i64>,
) -> Result<Json<SeriesResult>> {
    match state.integrations().series(tmdb_id).await? {
        Some(series) => Ok(Json(series)),
        None => Err(Error::NotFound("series")),
    }
}

async fn create_series_watch(
    State(state): State<AppState>,
    Json(input): Json<SeriesWatchInput>,
) -> Result<(StatusCode, Json<SeriesWatchEntry>)> {
    let entry = (state.db.create_series_watch(&clean_series_watch(input)?)).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

async fn update_series_watch(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<SeriesWatchInput>,
) -> Result<Json<SeriesWatchEntry>> {
    let entry = (state
        .db
        .update_series_watch(id, &clean_series_watch(input)?))
    .await?;
    Ok(Json(entry))
}

async fn delete_series_watch(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode> {
    state.db.delete_series_watch(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_reviews(State(state): State<AppState>) -> Result<StatusCode> {
    state.db.clear_reviews().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_notes(State(state): State<AppState>) -> Result<StatusCode> {
    state.db.clear_notes().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn integrations(State(state): State<AppState>) -> Json<IntegrationStatus> {
    Json(state.integrations().status())
}

async fn integration_health(State(state): State<AppState>) -> Json<Vec<ServiceHealth>> {
    Json(state.integrations().health())
}

/// Asks `service` whether it works. A failure is an answer too, kept with the rest: only a service
/// without credentials, which cannot be asked, is an error.
async fn check_integration(
    State(state): State<AppState>,
    Path(service): Path<Service>,
) -> Result<Json<Vec<ServiceHealth>>> {
    let integrations = state.integrations();
    if let Err(error @ Error::NotConfigured(_)) = integrations.check(service).await {
        return Err(error);
    }
    Ok(Json(integrations.health()))
}

#[derive(Deserialize)]
struct SearchParams {
    provider: Provider,
    q: String,
}

async fn search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Result<Json<Vec<SearchResult>>> {
    let query = params.q.trim();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }
    let results = state.integrations().search(params.provider, query).await?;
    Ok(Json(results))
}

#[derive(Deserialize)]
struct ArtworkGameParams {
    #[serde(default)]
    source: ArtworkSource,
    title: String,
}

async fn artwork_games(
    State(state): State<AppState>,
    Query(params): Query<ArtworkGameParams>,
) -> Result<Json<Vec<ArtworkGame>>> {
    let title = params.title.trim();
    if title.is_empty() {
        return Ok(Json(vec![]));
    }
    let games = state
        .integrations()
        .artwork_games(params.source, title)
        .await?;
    Ok(Json(games))
}

#[derive(Deserialize)]
struct ArtworkParams {
    #[serde(default)]
    source: ArtworkSource,
    kind: ArtworkKind,
    /// One of those `artwork/games` found.
    game: Option<i64>,
    title: String,
    steam_app_id: Option<i64>,
}

async fn artwork(
    State(state): State<AppState>,
    Query(params): Query<ArtworkParams>,
) -> Result<Json<Vec<Artwork>>> {
    let images = state
        .integrations()
        .artwork(
            params.source,
            params.kind,
            params.game,
            &params.title,
            params.steam_app_id,
        )
        .await?;
    Ok(Json(images))
}

/// A game as Steam or SteamGridDB finds it.
#[derive(Deserialize)]
struct PageArtParams {
    title: String,
    steam_app_id: Option<i64>,
}

impl PageArtParams {
    /// What is found for it is kept under this. Empty for a title of nothing but symbols.
    fn key(&self) -> String {
        match self.steam_app_id {
            Some(id) => format!("steam:{id}"),
            None => matching::normalize(&self.title),
        }
    }
}

/// How long the logo and the banner of a game are good for: the addresses of Steam change with its
/// art, and SteamGridDB gets more.
const PAGE_ART_FOR: TimeDelta = TimeDelta::days(30);

/// The logo and the banner for the page of a game the user gave none.
async fn page_art(
    State(state): State<AppState>,
    Query(params): Query<PageArtParams>,
) -> Result<Json<PageArt>> {
    let game = params.key();
    if game.is_empty() {
        return Ok(Json(PageArt::default()));
    }
    let known = state.db.page_art(&game).await?;
    if let Some((art, looked_at)) = &known
        && *looked_at > Utc::now() - PAGE_ART_FOR
    {
        return Ok(Json(art.clone()));
    }
    let found = (state.integrations())
        .page_art(&params.title, params.steam_app_id)
        .await;
    if !found.is_whole {
        // What was known before says more than half an answer, which is asked for again.
        return Ok(Json(known.map_or(found.art, |(art, _)| art)));
    }
    state.db.save_page_art(&game, &found.art).await?;
    Ok(Json(found.art))
}

/// The icon of a game, kept as long as its page art. Without the key of SteamGridDB there is none,
/// and nothing is kept, so that a key typed later counts at once.
async fn game_icon(
    State(state): State<AppState>,
    Query(params): Query<PageArtParams>,
) -> Result<Json<Option<String>>> {
    let game = params.key();
    if game.is_empty() {
        return Ok(Json(None));
    }
    if let Some((icon, looked_at)) = state.db.game_icon(&game).await?
        && looked_at > Utc::now() - PAGE_ART_FOR
    {
        return Ok(Json(icon));
    }
    match (state.integrations())
        .game_icon(&params.title, params.steam_app_id)
        .await
    {
        Ok(icon) => {
            state.db.save_game_icon(&game, icon.as_deref()).await?;
            Ok(Json(icon))
        }
        Err(Error::NotConfigured(_)) => Ok(Json(None)),
        Err(error) => Err(error),
    }
}

/// What LaunchBox has of each of these games, by its title, or else by another way to write it: only
/// one nobody has as the user wrote it is looked for as somebody else might.
async fn boxed_editions(
    state: &AppState,
    games: &[(i64, &str)],
) -> Result<HashMap<i64, Vec<BoxedGame>>> {
    let of = |id: i64, titles: Vec<String>| titles.into_iter().map(move |title| (id, title));
    let exact: Vec<_> = (games.iter())
        .flat_map(|(id, title)| of(*id, matching::titles(title)))
        .collect();
    let mut found = state.db.boxed_games(&exact).await?;
    let others: Vec<_> = (games.iter())
        .filter(|(id, _)| !found.contains_key(id))
        .flat_map(|(id, title)| of(*id, matching::spellings(title)))
        .collect();
    found.extend(state.db.boxed_games(&others).await?);
    Ok(found)
}

/// Resolve the cube for the whole catalogue locally, without downloading
/// pictures or contacting a provider. Other editions wait for the game page.
async fn box_previews(State(state): State<AppState>) -> Result<Json<HashMap<i64, BoxArt>>> {
    let mut previews = HashMap::new();
    let mut games = Vec::new();
    for game in state.db.box_candidates().await? {
        match game.cached {
            Some(cached) => {
                previews.insert(game.id, cached.0);
            }
            None => games.push(game),
        }
    }
    let titles: Vec<_> = (games.iter())
        .map(|game| (game.id, game.title.as_str()))
        .collect();
    let mut found = boxed_editions(&state, &titles).await?;
    for game in games {
        let Some(editions) = found.remove(&game.id) else {
            continue;
        };
        let data = GameInput {
            title: game.title,
            platform: game.platform,
            release_date: game.release_date,
            ..Default::default()
        };
        if let Some(first) = matching::boxes(&data, editions).into_iter().next() {
            previews.insert(game.id, first);
        }
    }
    Ok(Json(previews))
}

#[derive(Deserialize)]
struct BoxParams {
    /// The id on VNDB of the visual novel the game is.
    novel: Option<String>,
}

/// The boxes a game was sold in, the best first. Those of VNDB come before: they are of that very
/// novel, while LaunchBox goes by the title.
async fn game_boxes(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(params): Query<BoxParams>,
) -> Result<Json<Vec<BoxArt>>> {
    let game = state.db.game(id).await?.data;
    let mut editions = boxed_editions(&state, &[(id, &game.title)]).await?;
    let editions = editions.remove(&id).unwrap_or_default();
    let found = matching::boxes(&game, editions);
    let of_novel = match params.novel {
        Some(novel) => novel_boxes(&state, &novel).await,
        None => Ok(vec![]),
    };
    match of_novel {
        Ok(boxes) => Ok(Json(boxes.into_iter().chain(found).collect())),
        Err(error) if found.is_empty() => Err(error),
        Err(error) => {
            tracing::warn!(%error, "the boxes of a visual novel could not be read");
            Ok(Json(found))
        }
    }
}

async fn novel_boxes(state: &AppState, novel: &str) -> Result<Vec<BoxArt>> {
    let known = state.db.novel_boxes(novel).await?;
    if let Some((boxes, looked_at)) = &known
        && *looked_at > Utc::now() - PAGE_ART_FOR
    {
        return Ok(boxes.clone());
    }
    let boxes = match state.integrations().novel_boxes(novel).await {
        Ok(boxes) => boxes,
        // An old answer is better than none.
        Err(error) => return known.map(|(boxes, _)| boxes).ok_or(error),
    };
    state.db.save_novel_boxes(novel, &boxes).await?;
    Ok(boxes)
}

async fn steam_news(
    State(state): State<AppState>,
    Path(app_id): Path<i64>,
) -> Result<Json<Vec<NewsItem>>> {
    Ok(Json(state.integrations().steam_news(app_id).await?))
}

/// More than any catalogue holds, and still a few requests to the store.
const MAX_PRICED_APPS: usize = 2000;

async fn account_profiles(State(state): State<AppState>) -> Json<Vec<AccountProfile>> {
    Json(state.integrations().profiles().await)
}

async fn account_friends(State(state): State<AppState>) -> Json<Vec<AccountFriends>> {
    Json(state.integrations().friends().await)
}

/// The PlayStation friends who played a title. Nothing about them is kept but in memory.
async fn friends_playing(
    State(state): State<AppState>,
    Path(title_id): Path<String>,
) -> Result<Json<Vec<FriendOwner>>> {
    Ok(Json(state.integrations().friends_playing(&title_id).await?))
}

/// The Steam friends who own an app. Nothing about them is kept but in memory.
async fn friends_owning(
    State(state): State<AppState>,
    Path(app_id): Path<i64>,
) -> Result<Json<Vec<FriendOwner>>> {
    Ok(Json(state.integrations().friends_owning(app_id).await?))
}

/// Longer than any description, and well under what the translator takes at once.
const MAX_TRANSLATED: usize = 20_000;

/// Each text goes to the translator once. Asking again, or for a cached translation only, costs
/// nothing of its quota.
async fn translate(
    State(state): State<AppState>,
    Json(request): Json<TranslationRequest>,
) -> Result<Json<Option<Translation>>> {
    let text = request.text.trim();
    if text.is_empty() {
        return Err(Error::Invalid("there is no text to translate".into()));
    }
    if text.chars().count() > MAX_TRANSLATED {
        return Err(Error::Invalid(format!(
            "the text is longer than {MAX_TRANSLATED} characters"
        )));
    }
    if let Some(found) = state.db.translation(text).await? {
        return Ok(Json(Some(Translation { text: found })));
    }
    if request.cached_only {
        return Ok(Json(None));
    }
    let translated = state.integrations().translate(text).await?;
    state.db.save_translation(text, &translated).await?;
    Ok(Json(Some(Translation { text: translated })))
}

async fn steam_prices(
    State(state): State<AppState>,
    Json(app_ids): Json<Vec<i64>>,
) -> Result<Json<Vec<StorePrice>>> {
    if app_ids.len() > MAX_PRICED_APPS {
        return Err(Error::Invalid(format!(
            "at most {MAX_PRICED_APPS} apps per request"
        )));
    }
    let prices = state.integrations().steam_prices(&app_ids).await?;
    // The history is a bonus: the prices of today matter more than keeping them.
    if let Err(error) = state.db.record_prices(&prices).await {
        tracing::warn!(%error, "cannot keep the prices of today");
    }
    Ok(Json(prices))
}

/// As many as a wishlist of the PlayStation Store holds, and more.
const MAX_OFFERS: usize = 500;

async fn playstation_offers(
    State(state): State<AppState>,
    Json(product_ids): Json<Vec<String>>,
) -> Result<Json<Vec<PlayStationOffer>>> {
    if product_ids.len() > MAX_OFFERS {
        return Err(Error::Invalid(format!(
            "at most {MAX_OFFERS} products per request"
        )));
    }
    let offers = state
        .integrations()
        .playstation_offers(&product_ids)
        .await?;
    if let Err(error) = state.db.record_playstation_prices(&offers).await {
        tracing::warn!(%error, "cannot keep the PlayStation prices of today");
    }
    Ok(Json(offers))
}

/// Titles searched for on the store at once.
const MAX_SEARCHES: usize = 200;

async fn playstation_offers_by_title(
    State(state): State<AppState>,
    Json(titles): Json<Vec<String>>,
) -> Result<Json<Vec<FoundOffer>>> {
    if titles.len() > MAX_SEARCHES {
        return Err(Error::Invalid(format!(
            "at most {MAX_SEARCHES} titles per request"
        )));
    }
    let found = (state.integrations())
        .playstation_offers_by_title(&titles)
        .await?;
    let offers: Vec<PlayStationOffer> = found.iter().map(|found| found.offer.clone()).collect();
    if let Err(error) = state.db.record_playstation_prices(&offers).await {
        tracing::warn!(%error, "cannot keep the PlayStation prices of today");
    }
    Ok(Json(found))
}

async fn playstation_price_history(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
) -> Result<Json<Vec<PricePoint>>> {
    Ok(Json(state.db.playstation_price_history(&product_id).await?))
}

async fn steam_price_history(
    State(state): State<AppState>,
    Path(app_id): Path<i64>,
) -> Result<Json<Vec<PricePoint>>> {
    Ok(Json(state.db.price_history(app_id).await?))
}

async fn sync_platform(
    State(state): State<AppState>,
    Path(platform): Path<Platform>,
) -> Result<Json<SyncReport>> {
    Ok(Json(sync::account(&state, platform).await?))
}

async fn add_platform_game(
    State(state): State<AppState>,
    Json(request): Json<AddPlatformGame>,
) -> Result<Json<Game>> {
    let found = state
        .db
        .platform_game(request.platform, &request.external_id)
        .await?;
    let game = match request.game_id {
        Some(id) => state.db.game(id).await?,
        None => {
            // The cover the account shows, which is also the one "Redefinir" goes back to.
            let cover = found.cover().map(str::to_owned);
            let cover_explicit = found.cover_explicit();
            let mut input = GameInput {
                title: found.name,
                status: request.status,
                platform: found.system,
                started_on: found
                    .started_on
                    .filter(|_| request.status == Some(GameStatus::Playing)),
                ..Default::default()
            };
            match request.platform {
                Platform::Steam => {
                    let app_id = request.external_id.parse().ok();
                    input.steam_app_id = app_id;
                    // Metadata is a bonus: adding the game must work while the store is down.
                    if let Some(id) = app_id
                        && let Ok(Some(details)) = state.integrations().steam_app(id).await
                    {
                        details.apply_to(&mut input);
                    }
                }
                Platform::Playstation => input.cover_url = cover,
                Platform::Vndb => {
                    input.cover_url = cover;
                    input.cover_explicit = cover_explicit;
                    input.vndb_id = Some(request.external_id.clone());
                    if let Ok(Some(details)) = state
                        .integrations()
                        .visual_novel(&request.external_id)
                        .await
                    {
                        details.apply_to(&mut input);
                    }
                }
            }
            // The images the user gave it in the account come along.
            let chosen = found.artwork;
            if chosen.cover_url.is_some() {
                input.cover_url = chosen.cover_url;
                input.cover_explicit = chosen.cover_explicit;
            }
            input.hero_url = chosen.hero_url.or(input.hero_url);
            input.logo_url = chosen.logo_url;
            input.logo_place = chosen.logo_place;
            state.db.create_game(&clean_game(input)?).await?
        }
    };
    state
        .db
        .link_platform_game(&LinkPlatformGame {
            platform: request.platform,
            external_id: request.external_id,
            game_id: Some(game.id),
            finished_id: None,
        })
        .await?;
    Ok(Json(game))
}

async fn link_platform_game(
    State(state): State<AppState>,
    Json(link): Json<LinkPlatformGame>,
) -> Result<Json<PlatformGame>> {
    Ok(Json(state.db.link_platform_game(&link).await?))
}

async fn hide_platform_game(
    State(state): State<AppState>,
    Json(request): Json<HidePlatformGame>,
) -> Result<Json<PlatformGame>> {
    Ok(Json(state.db.hide_platform_game(&request).await?))
}

async fn set_account_artwork(
    State(state): State<AppState>,
    Json(request): Json<AccountArtwork>,
) -> Result<Json<PlatformGame>> {
    let artwork = &request.artwork;
    check_images([&artwork.cover_url, &artwork.hero_url, &artwork.logo_url].map(Option::as_ref))?;
    check_logo(artwork.logo_place)?;
    Ok(Json(state.db.set_account_artwork(&request).await?))
}

fn check_logo(place: Option<LogoPlace>) -> Result<()> {
    match place.is_none_or(|place| LogoPlace::SIZES.contains(&place.size)) {
        true => Ok(()),
        false => Err(Error::Invalid("the logo is too small or too large".into())),
    }
}

fn check_images<const N: usize>(urls: [Option<&String>; N]) -> Result<()> {
    match urls
        .into_iter()
        .flatten()
        .all(|url| url.starts_with("https://"))
    {
        true => Ok(()),
        false => Err(Error::Invalid("image URLs must use https".into())),
    }
}

fn clean_game(mut input: GameInput) -> Result<GameInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.hero_url, &input.logo_url].map(Option::as_ref))?;
    if let Some(art) = &input.box_art {
        let [spine, back, disc, cart_front, cart_back] = [
            &art.spine,
            &art.back,
            &art.disc,
            &art.cart_front,
            &art.cart_back,
        ]
        .map(|side| side.as_ref().map(|side| &side.url));
        check_images([
            Some(&art.front.url),
            spine,
            back,
            disc,
            cart_front,
            cart_back,
        ])?;
    }
    check_logo(input.logo_place)?;
    input.platform = clean_text(input.platform);
    input.developer = clean_text(input.developer);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_finished(mut input: FinishedInput) -> Result<FinishedInput> {
    if let (Some(start), Some(finish)) = (input.started_on, input.finished_on)
        && finish < start
    {
        return Err(Error::Invalid(
            "the finish date is before the start date".into(),
        ));
    }
    if input
        .rating
        .is_some_and(|rating| !(1..=10).contains(&rating))
    {
        return Err(Error::Invalid("rating must be between 1 and 10".into()));
    }
    input.platform = clean_text(input.platform);
    input.played_on = clean_text(input.played_on);
    Ok(input)
}

fn clean_anime(mut input: AnimeInput) -> Result<AnimeInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.banner_url].map(Option::as_ref))?;
    if input.episodes == Some(0) {
        return Err(Error::Invalid("an anime has at least one episode".into()));
    }
    if input
        .episodes
        .is_some_and(|episodes| input.progress > episodes)
    {
        return Err(Error::Invalid(
            "the episodes watched are more than there are".into(),
        ));
    }
    input.title_romaji = clean_text(input.title_romaji);
    input.title_native = clean_text(input.title_native);
    input.studio = clean_text(input.studio);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_manga(mut input: MangaInput) -> Result<MangaInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.banner_url].map(Option::as_ref))?;
    if input.chapters == Some(0) || input.volumes == Some(0) {
        return Err(Error::Invalid("a manga has at least one chapter".into()));
    }
    if input.total().is_some_and(|total| input.progress > total) {
        return Err(Error::Invalid(
            "the chapters read are more than there are".into(),
        ));
    }
    input.title_romaji = clean_text(input.title_romaji);
    input.title_native = clean_text(input.title_native);
    input.authors = clean_text(input.authors);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_read(input: ReadInput) -> Result<ReadInput> {
    check_record(input.started_on, input.finished_on, input.rating)?;
    Ok(input)
}

fn clean_comic(mut input: ComicInput) -> Result<ComicInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.banner_url].map(Option::as_ref))?;
    if input.issues == Some(0) {
        return Err(Error::Invalid("a comic has at least one issue".into()));
    }
    if input.total().is_some_and(|total| input.progress > total) {
        return Err(Error::Invalid(
            "the issues read are more than there are".into(),
        ));
    }
    input.publisher = clean_text(input.publisher);
    input.authors = clean_text(input.authors);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_comic_read(input: ComicReadInput) -> Result<ComicReadInput> {
    check_record(input.started_on, input.finished_on, input.rating)?;
    Ok(input)
}

fn clean_film(mut input: FilmInput) -> Result<FilmInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.banner_url].map(Option::as_ref))?;
    input.minutes = input.minutes.filter(|minutes| *minutes > 0);
    input.title_original = clean_text(input.title_original);
    input.directors = clean_text(input.directors);
    input.studio = clean_text(input.studio);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_film_watch(input: FilmWatchInput) -> Result<FilmWatchInput> {
    check_record(input.started_on, input.finished_on, input.rating)?;
    Ok(input)
}

fn clean_series(mut input: SeriesInput) -> Result<SeriesInput> {
    input.title = input.title.trim().to_owned();
    if input.title.is_empty() {
        return Err(Error::Invalid("title must not be empty".into()));
    }
    check_images([&input.cover_url, &input.banner_url].map(Option::as_ref))?;
    if input.episodes == Some(0) {
        return Err(Error::Invalid("a series has at least one episode".into()));
    }
    if input.total().is_some_and(|total| input.progress > total) {
        return Err(Error::Invalid(
            "the episodes watched are more than there are".into(),
        ));
    }
    input.minutes = input.minutes.filter(|minutes| *minutes > 0);
    input.title_original = clean_text(input.title_original);
    input.creators = clean_text(input.creators);
    input.network = clean_text(input.network);
    input.summary = clean_text(input.summary);
    Ok(input)
}

fn clean_series_watch(input: SeriesWatchInput) -> Result<SeriesWatchInput> {
    check_record(input.started_on, input.finished_on, input.rating)?;
    Ok(input)
}

fn clean_watch(input: WatchInput) -> Result<WatchInput> {
    check_record(input.started_on, input.finished_on, input.rating)?;
    Ok(input)
}

/// What a watch and a read share: the dates in order and a rating of 1 to 10.
fn check_record(
    started_on: Option<chrono::NaiveDate>,
    finished_on: Option<chrono::NaiveDate>,
    rating: Option<u8>,
) -> Result<()> {
    if let (Some(start), Some(finish)) = (started_on, finished_on)
        && finish < start
    {
        return Err(Error::Invalid(
            "the finish date is before the start date".into(),
        ));
    }
    if rating.is_some_and(|rating| !(1..=10).contains(&rating)) {
        return Err(Error::Invalid("rating must be between 1 and 10".into()));
    }
    Ok(())
}

fn clean_text(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

async fn backup(State(state): State<AppState>) -> Result<Json<Backup>> {
    Ok(Json(state.db.backup().await?))
}

/// Replaces the whole catalogue. Only the user asks for it, so it may write the finished
/// games like any other edit of theirs.
async fn restore(State(state): State<AppState>, Json(backup): Json<Backup>) -> Result<StatusCode> {
    check_backup(&backup)?;
    state.db.restore(&backup).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Rejects a backup the database would refuse, with a reason instead of a database error.
fn check_backup(backup: &Backup) -> Result<()> {
    let invalid = |message: String| Err(Error::Invalid(message));
    if backup.version > BACKUP_VERSION {
        return invalid(format!(
            "the backup is version {}, this app reads up to {BACKUP_VERSION}",
            backup.version
        ));
    }
    let valid_rating = |rating: Option<u8>| rating.is_none_or(|r| (1..=10).contains(&r));

    let mut games = HashSet::new();
    for game in &backup.games {
        if !games.insert(game.id) {
            return invalid(format!("game {} appears twice", game.id));
        }
        if game.data.title.trim().is_empty() {
            return invalid(format!("game {} has no title", game.id));
        }
    }
    let mut finished = HashMap::new();
    for entry in &backup.finished {
        if finished.insert(entry.id, entry.data.game_id).is_some() {
            return invalid(format!("finished entry {} appears twice", entry.id));
        }
        if !games.contains(&entry.data.game_id) {
            return invalid(format!("finished entry {} has no game", entry.id));
        }
        if !valid_rating(entry.data.rating) {
            return invalid(format!("finished entry {} has an invalid rating", entry.id));
        }
    }
    let mut accounts = HashSet::new();
    for game in &backup.platform_games {
        let key = (game.platform, game.external_id.as_str());
        let name = format!("{} game {}", game.platform.as_str(), game.external_id);
        if !accounts.insert(key) {
            return invalid(format!("{name} appears twice"));
        }
        if game.game_id.is_some_and(|id| !games.contains(&id)) {
            return invalid(format!("{name} is linked to a missing game"));
        }
        if game
            .finished_id
            .is_some_and(|id| finished.get(&id) != game.game_id.as_ref())
        {
            return invalid(format!("{name} is linked to a playthrough of another game"));
        }
        if !valid_rating(game.rating) {
            return invalid(format!("{name} has an invalid rating"));
        }
    }
    let mut hidden = HashSet::new();
    for game in &backup.hidden_platform_games {
        if !hidden.insert((game.platform, game.external_id.as_str())) {
            return invalid(format!(
                "hidden {} game {} appears twice",
                game.platform.as_str(),
                game.external_id
            ));
        }
    }
    let mut artwork = HashSet::new();
    for given in &backup.account_artwork {
        if !artwork.insert((given.platform, given.external_id.as_str())) {
            return invalid(format!(
                "the images of {} game {} appear twice",
                given.platform.as_str(),
                given.external_id
            ));
        }
    }
    let (mut collections, mut names) = (HashSet::new(), HashSet::new());
    for collection in &backup.collections {
        if !collections.insert(collection.id) {
            return invalid(format!("collection {} appears twice", collection.id));
        }
        if collection.name.trim().is_empty() {
            return invalid(format!("collection {} has no name", collection.id));
        }
        // As the database tells names apart: without regard to the case of ASCII letters.
        if !names.insert(collection.name.to_ascii_lowercase()) {
            return invalid(format!("two collections are named {}", collection.name));
        }
        let mut members = HashSet::new();
        for game in &collection.game_ids {
            if !games.contains(game) || !members.insert(*game) {
                return invalid(format!(
                    "collection {} names game {game} twice or a missing one",
                    collection.id
                ));
            }
        }
        if let Some(game) = (collection.tiers.keys()).find(|game| !members.contains(game)) {
            return invalid(format!(
                "collection {} ranks game {game}, which it does not have",
                collection.id
            ));
        }
    }
    if let Some(game) = repeated(&backup.up_next) {
        return invalid(format!("game {game} is in the queue twice"));
    }
    if let Some(game) = backup.up_next.iter().find(|game| !games.contains(game)) {
        return invalid(format!("the queue names game {game}, which is missing"));
    }
    let (mut anime, mut on_anilist, mut on_mal) = (HashSet::new(), HashSet::new(), HashSet::new());
    for one in &backup.anime {
        if !anime.insert(one.id) {
            return invalid(format!("anime {} appears twice", one.id));
        }
        if one.data.title.trim().is_empty() {
            return invalid(format!("anime {} has no title", one.id));
        }
        if one.data.anilist_id.is_some_and(|id| !on_anilist.insert(id))
            || one.data.mal_id.is_some_and(|id| !on_mal.insert(id))
        {
            return invalid(format!("anime {} is in the catalogue twice", one.id));
        }
        if one.data.episodes == Some(0) {
            return invalid(format!("anime {} has no episodes", one.id));
        }
    }
    let mut watches = HashSet::new();
    for watch in &backup.watched {
        if !watches.insert(watch.id) {
            return invalid(format!("watch {} appears twice", watch.id));
        }
        if !anime.contains(&watch.data.anime_id) {
            return invalid(format!("watch {} has no anime", watch.id));
        }
        if !valid_rating(watch.data.rating) {
            return invalid(format!("watch {} has an invalid rating", watch.id));
        }
    }
    let (mut manga, mut on_anilist, mut on_mal) = (HashSet::new(), HashSet::new(), HashSet::new());
    for one in &backup.manga {
        if !manga.insert(one.id) {
            return invalid(format!("manga {} appears twice", one.id));
        }
        if one.data.title.trim().is_empty() {
            return invalid(format!("manga {} has no title", one.id));
        }
        if one.data.anilist_id.is_some_and(|id| !on_anilist.insert(id))
            || one.data.mal_id.is_some_and(|id| !on_mal.insert(id))
        {
            return invalid(format!("manga {} is in the catalogue twice", one.id));
        }
        if one.data.chapters == Some(0) || one.data.volumes == Some(0) {
            return invalid(format!("manga {} has no chapters", one.id));
        }
    }
    let mut reads = HashSet::new();
    for read in &backup.read {
        if !reads.insert(read.id) {
            return invalid(format!("read {} appears twice", read.id));
        }
        if !manga.contains(&read.data.manga_id) {
            return invalid(format!("read {} has no manga", read.id));
        }
        if !valid_rating(read.data.rating) {
            return invalid(format!("read {} has an invalid rating", read.id));
        }
    }
    let (mut comics, mut on_comicvine) = (HashSet::new(), HashSet::new());
    for one in &backup.comics {
        if !comics.insert(one.id) {
            return invalid(format!("comic {} appears twice", one.id));
        }
        if one.data.title.trim().is_empty() {
            return invalid(format!("comic {} has no title", one.id));
        }
        if (one.data.comicvine_id).is_some_and(|id| !on_comicvine.insert(id)) {
            return invalid(format!("comic {} is in the catalogue twice", one.id));
        }
        if one.data.issues == Some(0) {
            return invalid(format!("comic {} has no issues", one.id));
        }
    }
    let mut comic_reads = HashSet::new();
    for read in &backup.comic_reads {
        if !comic_reads.insert(read.id) {
            return invalid(format!("read {} of a comic appears twice", read.id));
        }
        if !comics.contains(&read.data.comic_id) {
            return invalid(format!("read {} has no comic", read.id));
        }
        if !valid_rating(read.data.rating) {
            return invalid(format!("read {} of a comic has an invalid rating", read.id));
        }
    }
    let (mut films, mut film_on_tmdb) = (HashSet::new(), HashSet::new());
    for one in &backup.films {
        if !films.insert(one.id) {
            return invalid(format!("film {} appears twice", one.id));
        }
        if one.data.title.trim().is_empty() {
            return invalid(format!("film {} has no title", one.id));
        }
        if (one.data.tmdb_id).is_some_and(|id| !film_on_tmdb.insert(id)) {
            return invalid(format!("film {} is in the catalogue twice", one.id));
        }
        if one.data.minutes == Some(0) {
            return invalid(format!("film {} has no length", one.id));
        }
    }
    let mut film_watches = HashSet::new();
    for watch in &backup.film_watches {
        if !film_watches.insert(watch.id) {
            return invalid(format!("watch {} of a film appears twice", watch.id));
        }
        if !films.contains(&watch.data.film_id) {
            return invalid(format!("watch {} has no film", watch.id));
        }
        if !valid_rating(watch.data.rating) {
            return invalid(format!(
                "watch {} of a film has an invalid rating",
                watch.id
            ));
        }
    }
    let (mut series, mut series_on_tmdb) = (HashSet::new(), HashSet::new());
    for one in &backup.series {
        if !series.insert(one.id) {
            return invalid(format!("series {} appears twice", one.id));
        }
        if one.data.title.trim().is_empty() {
            return invalid(format!("series {} has no title", one.id));
        }
        if (one.data.tmdb_id).is_some_and(|id| !series_on_tmdb.insert(id)) {
            return invalid(format!("series {} is in the catalogue twice", one.id));
        }
        if one.data.episodes == Some(0) || one.data.minutes == Some(0) {
            return invalid(format!("series {} has no episodes", one.id));
        }
    }
    let mut series_watches = HashSet::new();
    for watch in &backup.series_watches {
        if !series_watches.insert(watch.id) {
            return invalid(format!("watch {} of a series appears twice", watch.id));
        }
        if !series.contains(&watch.data.series_id) {
            return invalid(format!("watch {} has no series", watch.id));
        }
        if !valid_rating(watch.data.rating) {
            return invalid(format!(
                "watch {} of a series has an invalid rating",
                watch.id
            ));
        }
    }
    let mut images = HashSet::new();
    for image in &backup.gallery {
        if !images.insert(image.id) {
            return invalid(format!("gallery image {} appears twice", image.id));
        }
        let (kind, is_there) = match image.owner {
            GalleryOwner::Game(id) => ("game", games.contains(&id)),
            GalleryOwner::Anime(id) => ("anime", anime.contains(&id)),
            GalleryOwner::Manga(id) => ("manga", manga.contains(&id)),
            GalleryOwner::Comic(id) => ("comic", comics.contains(&id)),
            GalleryOwner::Film(id) => ("film", films.contains(&id)),
            GalleryOwner::Series(id) => ("series", series.contains(&id)),
        };
        if !is_there {
            return invalid(format!("gallery image {} has no {kind}", image.id));
        }
        let named = GalleryInput {
            hash: image.hash.clone(),
            format: image.format.clone(),
        };
        if !named.is_valid() {
            return invalid(format!("gallery image {} names no file", image.id));
        }
    }
    Ok(())
}
