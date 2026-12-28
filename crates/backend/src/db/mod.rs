//! All SQL lives here: this module and its files, one per part of the catalogue.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    str::FromStr,
    time::Duration,
};

use anyhow::Context as _;
use chrono::{DateTime, NaiveDate, Utc};
use futures_util::TryStreamExt as _;
use sqlx::{
    FromRow, QueryBuilder, Sqlite, SqliteConnection, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    types::Json,
};
use uroboros_shared::{
    AccountArtwork, AccountList, Anime, AnimeFormat, AnimeInput, AnimeSeason, AnimeStatus,
    ArtworkKind, BACKUP_VERSION, Backup, BoxArt, ChosenArtwork, Collection, Comic, ComicInput,
    ComicReadEntry, ComicReadInput, ComicStatus, Completion, Film, FilmInput, FilmStatus,
    FilmWatchEntry, FilmWatchInput, FinishedEntry, FinishedInput, GalleryImage, GalleryInput,
    GalleryOwner, Game, GameInput, GameStatus, HiddenPlatformGame, HidePlatformGame, Library,
    LinkPlatformGame, LogoPlace, Manga, MangaFormat, MangaInput, MangaStatus, MediaKind, Medium,
    OfferPrice, PageArt, Platform, PlatformGame, PlayStationOffer, PricePoint, ReadEntry,
    ReadInput, Release, RemovedAnime, RemovedComic, RemovedFilm, RemovedGame, RemovedManga,
    RemovedSeries, SearchResult, Series, SeriesInput, SeriesStatus, SeriesWatchEntry,
    SeriesWatchInput, StorePrice, Tier, TimeToBeat, WatchEntry, WatchInput,
};

use crate::{
    error::{Error, Result},
    integrations::{BoxedGame, Sides},
};

/// What a sync needs to know of an account game it is about to replace.
#[derive(FromRow)]
struct LinkRow {
    external_id: String,
    list: String,
    game_id: Option<i64>,
    finished_id: Option<i64>,
    unlinked: bool,
}

#[derive(FromRow)]
pub(crate) struct BoxCandidate {
    pub id: i64,
    pub title: String,
    pub platform: Option<String>,
    pub release_date: Option<NaiveDate>,
    pub cached: Option<Json<BoxArt>>,
}

#[derive(FromRow)]
struct BoxedRow {
    requested: i64,
    system: String,
    year: Option<i32>,
    explicit: bool,
    boxes: Json<Vec<Sides>>,
}

/// Rows per INSERT, well under the limit of 32766 parameters.
const INSERT_CHUNK: usize = 500;

/// `platform_games` with what the user said of each one: the images, and whether to hide it. A macro, so that `concat!` can build
/// static queries with it.
macro_rules! platform_games {
    () => {
        "(SELECT p.*, a.cover_url AS chosen_cover_url, a.hero_url AS chosen_hero_url,
        a.logo_url AS chosen_logo_url, a.logo_place AS chosen_logo_place,
        COALESCE(a.cover_explicit, FALSE) AS chosen_cover_explicit,
        EXISTS (
            SELECT 1 FROM hidden_platform_games h
            WHERE h.platform = p.platform AND h.external_id = p.external_id
        ) AS hidden
    FROM platform_games p
    LEFT JOIN account_artwork a ON a.platform = p.platform AND a.external_id = p.external_id
    ) AS platform_games"
    };
}

// After the macro, which they use.
mod accounts;
mod backup;
mod cache;
mod collections;
mod comics;
mod films;
mod games;
mod media;
mod series;

// What each part shares with the others.
use backup::*;
use collections::*;
use comics::*;
use films::*;
use games::*;
use media::*;
use series::*;

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

#[derive(FromRow)]
struct GameRow {
    id: i64,
    title: String,
    status: Option<String>,
    platform: Option<String>,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    hero_url: Option<String>,
    logo_url: Option<String>,
    logo_place: Option<Json<LogoPlace>>,
    box_art: Option<Json<BoxArt>>,
    medium: Option<String>,
    summary: Option<String>,
    release_date: Option<NaiveDate>,
    developer: Option<String>,
    genres: Json<Vec<String>>,
    igdb_id: Option<i64>,
    vndb_id: Option<String>,
    steam_app_id: Option<i64>,
    time_to_beat: Option<Json<TimeToBeat>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<GameRow> for Game {
    fn from(row: GameRow) -> Self {
        Self {
            id: row.id,
            data: GameInput {
                title: row.title,
                status: row.status.as_deref().and_then(GameStatus::parse),
                platform: row.platform,
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                hero_url: row.hero_url,
                logo_url: row.logo_url,
                logo_place: row.logo_place.map(|place| place.0),
                box_art: row.box_art.map(|art| art.0),
                medium: row.medium.as_deref().and_then(Medium::parse),
                summary: row.summary,
                release_date: row.release_date,
                developer: row.developer,
                genres: row.genres.0,
                igdb_id: row.igdb_id,
                vndb_id: row.vndb_id,
                steam_app_id: row.steam_app_id,
            },
            time_to_beat: row.time_to_beat.map(|times| times.0),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
struct FinishedRow {
    id: i64,
    game_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    platform: Option<String>,
    played_on: Option<String>,
    notes: String,
    rating: Option<i16>,
    completion: Option<String>,
}

impl From<FinishedRow> for FinishedEntry {
    fn from(row: FinishedRow) -> Self {
        Self {
            id: row.id,
            data: FinishedInput {
                game_id: row.game_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                platform: row.platform,
                played_on: row.played_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
                completion: row.completion.as_deref().and_then(Completion::parse),
            },
        }
    }
}

#[derive(FromRow)]
struct AnimeRow {
    id: i64,
    title: String,
    title_romaji: Option<String>,
    title_native: Option<String>,
    status: Option<String>,
    format: Option<String>,
    episodes: Option<i64>,
    progress: i64,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    banner_url: Option<String>,
    summary: Option<String>,
    season: Option<String>,
    season_year: Option<i32>,
    aired_on: Option<NaiveDate>,
    studio: Option<String>,
    genres: Json<Vec<String>>,
    anilist_id: Option<i64>,
    mal_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<AnimeRow> for Anime {
    fn from(row: AnimeRow) -> Self {
        Self {
            id: row.id,
            data: AnimeInput {
                title: row.title,
                title_romaji: row.title_romaji,
                title_native: row.title_native,
                status: row.status.as_deref().and_then(AnimeStatus::parse),
                format: row.format.as_deref().and_then(AnimeFormat::parse),
                episodes: row.episodes.and_then(|count| count.try_into().ok()),
                progress: row.progress.try_into().unwrap_or(0),
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                banner_url: row.banner_url,
                summary: row.summary,
                season: row.season.as_deref().and_then(AnimeSeason::parse),
                season_year: row.season_year,
                aired_on: row.aired_on,
                studio: row.studio,
                genres: row.genres.0,
                anilist_id: row.anilist_id,
                mal_id: row.mal_id,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
struct WatchRow {
    id: i64,
    anime_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    notes: String,
    rating: Option<i16>,
}

impl From<WatchRow> for WatchEntry {
    fn from(row: WatchRow) -> Self {
        Self {
            id: row.id,
            data: WatchInput {
                anime_id: row.anime_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
            },
        }
    }
}

#[derive(FromRow)]
struct MangaRow {
    id: i64,
    title: String,
    title_romaji: Option<String>,
    title_native: Option<String>,
    status: Option<String>,
    format: Option<String>,
    country: Option<String>,
    chapters: Option<i64>,
    volumes: Option<i64>,
    progress: i64,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    banner_url: Option<String>,
    summary: Option<String>,
    published_on: Option<NaiveDate>,
    authors: Option<String>,
    genres: Json<Vec<String>>,
    anilist_id: Option<i64>,
    mal_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<MangaRow> for Manga {
    fn from(row: MangaRow) -> Self {
        Self {
            id: row.id,
            data: MangaInput {
                title: row.title,
                title_romaji: row.title_romaji,
                title_native: row.title_native,
                status: row.status.as_deref().and_then(MangaStatus::parse),
                format: row.format.as_deref().and_then(MangaFormat::parse),
                country: row.country,
                chapters: row.chapters.and_then(|count| count.try_into().ok()),
                volumes: row.volumes.and_then(|count| count.try_into().ok()),
                progress: row.progress.try_into().unwrap_or(0),
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                banner_url: row.banner_url,
                summary: row.summary,
                published_on: row.published_on,
                authors: row.authors,
                genres: row.genres.0,
                anilist_id: row.anilist_id,
                mal_id: row.mal_id,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
struct ReadRow {
    id: i64,
    manga_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    notes: String,
    rating: Option<i16>,
}

impl From<ReadRow> for ReadEntry {
    fn from(row: ReadRow) -> Self {
        Self {
            id: row.id,
            data: ReadInput {
                manga_id: row.manga_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
            },
        }
    }
}

#[derive(FromRow)]
struct ArtworkRow {
    platform: String,
    external_id: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    hero_url: Option<String>,
    logo_url: Option<String>,
    logo_place: Option<Json<LogoPlace>>,
}

impl ArtworkRow {
    fn into_domain(self) -> Option<AccountArtwork> {
        Some(AccountArtwork {
            platform: Platform::parse(&self.platform)?,
            external_id: self.external_id,
            artwork: ChosenArtwork {
                cover_url: self.cover_url,
                cover_explicit: self.cover_explicit,
                hero_url: self.hero_url,
                logo_url: self.logo_url,
                logo_place: self.logo_place.map(|place| place.0),
            },
        })
    }
}

#[derive(FromRow)]
struct PlatformGameRow {
    platform: String,
    external_id: String,
    name: String,
    list: String,
    image_url: Option<String>,
    cover_url: Option<String>,
    image_explicit: bool,
    playtime_minutes: i64,
    last_played_at: Option<DateTime<Utc>>,
    trophy_progress: Option<i16>,
    system: Option<String>,
    added_at: Option<DateTime<Utc>>,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    rating: Option<i16>,
    alternative_titles: Json<Vec<String>>,
    game_id: Option<i64>,
    finished_id: Option<i64>,
    unlinked: bool,
    hidden: bool,
    shared: bool,
    trophy_id: Option<String>,
    release: Option<Json<Release>>,
    chosen_cover_url: Option<String>,
    chosen_cover_explicit: bool,
    chosen_hero_url: Option<String>,
    chosen_logo_url: Option<String>,
    chosen_logo_place: Option<Json<LogoPlace>>,
}

impl PlatformGameRow {
    fn into_domain(self) -> Option<PlatformGame> {
        Some(PlatformGame {
            platform: Platform::parse(&self.platform)?,
            external_id: self.external_id,
            name: self.name,
            list: AccountList::parse(&self.list)?,
            image_url: self.image_url,
            cover_url: self.cover_url,
            image_explicit: self.image_explicit,
            playtime_minutes: self.playtime_minutes,
            last_played_at: self.last_played_at,
            trophy_progress: self.trophy_progress.and_then(|p| p.try_into().ok()),
            system: self.system,
            added_at: self.added_at,
            started_on: self.started_on,
            finished_on: self.finished_on,
            rating: self.rating.and_then(|rating| rating.try_into().ok()),
            alternative_titles: self.alternative_titles.0,
            game_id: self.game_id,
            finished_id: self.finished_id,
            unlinked: self.unlinked,
            hidden: self.hidden,
            shared: self.shared,
            trophy_id: self.trophy_id,
            release: self.release.map(|release| release.0),
            artwork: ChosenArtwork {
                cover_url: self.chosen_cover_url,
                cover_explicit: self.chosen_cover_explicit,
                hero_url: self.chosen_hero_url,
                logo_url: self.chosen_logo_url,
                logo_place: self.chosen_logo_place.map(|place| place.0),
            },
        })
    }
}

impl Db {
    /// Opens the file at `path`, creating it when missing, and applies the pending migrations.
    pub async fn open(path: &Path) -> anyhow::Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            // Readers go on while a sync writes.
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            // Writes take turns: one waits for the other instead of failing.
            .busy_timeout(Duration::from_secs(30));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .with_context(|| format!("cannot open the database at {}", path.display()))?;
        Self::migrated(pool).await
    }

    /// A private database in memory, for tests. One connection, kept for as long as the pool,
    /// because each connection to `:memory:` is a database of its own.
    pub async fn temporary() -> anyhow::Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        Self::migrated(pool).await
    }

    /// A transaction that holds the write lock from its start. One that read first and wrote
    /// later would fail, instead of waiting, when another wrote in between.
    async fn write(&self) -> Result<Transaction<'static, Sqlite>> {
        Ok(self.pool.begin_with("BEGIN IMMEDIATE").await?)
    }

    async fn migrated(pool: SqlitePool) -> anyhow::Result<Self> {
        sqlx::migrate!()
            .run(&pool)
            .await
            .context("cannot apply the database migrations")?;
        Ok(Self { pool })
    }

    pub async fn library(&self) -> Result<Library> {
        // One snapshot, as a backup takes: a sync that ends between two reads would leave a link to
        // a game this does not have.
        let mut connection = self.pool.begin().await?;
        let games: Vec<GameRow> = sqlx::query_as("SELECT * FROM games ORDER BY lower(title), id")
            .fetch_all(&mut *connection)
            .await?;
        let finished: Vec<FinishedRow> = sqlx::query_as(
            "SELECT * FROM finished_entries ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let platform_games: Vec<PlatformGameRow> = sqlx::query_as(concat!(
            "SELECT * FROM ",
            platform_games!(),
            " ORDER BY last_played_at DESC NULLS LAST, finished_on DESC NULLS LAST,
                 added_at DESC NULLS LAST, name"
        ))
        .fetch_all(&mut *connection)
        .await?;
        let collections = fetch_collections(&mut connection).await?;
        let up_next = fetch_up_next(&mut connection).await?;
        let gallery = fetch_gallery(&mut connection).await?;
        let anime: Vec<AnimeRow> = sqlx::query_as("SELECT * FROM anime ORDER BY lower(title), id")
            .fetch_all(&mut *connection)
            .await?;
        // The latest first, as the playthroughs.
        let watched: Vec<WatchRow> = sqlx::query_as(
            "SELECT * FROM anime_watches
             ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let manga: Vec<MangaRow> = sqlx::query_as("SELECT * FROM manga ORDER BY lower(title), id")
            .fetch_all(&mut *connection)
            .await?;
        let read: Vec<ReadRow> = sqlx::query_as(
            "SELECT * FROM manga_reads
             ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let comics: Vec<ComicRow> =
            sqlx::query_as("SELECT * FROM comics ORDER BY lower(title), id")
                .fetch_all(&mut *connection)
                .await?;
        let comic_reads: Vec<ComicReadRow> = sqlx::query_as(
            "SELECT * FROM comic_reads
             ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let films: Vec<FilmRow> = sqlx::query_as("SELECT * FROM films ORDER BY lower(title), id")
            .fetch_all(&mut *connection)
            .await?;
        let film_watches: Vec<FilmWatchRow> = sqlx::query_as(
            "SELECT * FROM film_watches
             ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let series: Vec<SeriesRow> =
            sqlx::query_as("SELECT * FROM series ORDER BY lower(title), id")
                .fetch_all(&mut *connection)
                .await?;
        let series_watches: Vec<SeriesWatchRow> = sqlx::query_as(
            "SELECT * FROM series_watches
             ORDER BY finished_on DESC NULLS LAST, started_on DESC NULLS LAST, id DESC",
        )
        .fetch_all(&mut *connection)
        .await?;
        connection.commit().await?;
        Ok(Library {
            games: games.into_iter().map(Game::from).collect(),
            finished: finished.into_iter().map(FinishedEntry::from).collect(),
            platform_games: platform_games
                .into_iter()
                .filter_map(PlatformGameRow::into_domain)
                .collect(),
            collections,
            up_next,
            gallery,
            anime: anime.into_iter().map(Anime::from).collect(),
            watched: watched.into_iter().map(WatchEntry::from).collect(),
            manga: manga.into_iter().map(Manga::from).collect(),
            read: read.into_iter().map(ReadEntry::from).collect(),
            comics: comics.into_iter().map(Comic::from).collect(),
            comic_reads: comic_reads.into_iter().map(ComicReadEntry::from).collect(),
            films: films.into_iter().map(Film::from).collect(),
            film_watches: film_watches.into_iter().map(FilmWatchEntry::from).collect(),
            series: series.into_iter().map(Series::from).collect(),
            series_watches: (series_watches.into_iter())
                .map(SeriesWatchEntry::from)
                .collect(),
        })
    }
}

fn found(rows: u64, what: &'static str) -> Result<()> {
    if rows == 0 {
        Err(Error::NotFound(what))
    } else {
        Ok(())
    }
}

#[derive(FromRow)]
struct GalleryRow {
    id: i64,
    game_id: Option<i64>,
    anime_id: Option<i64>,
    manga_id: Option<i64>,
    comic_id: Option<i64>,
    film_id: Option<i64>,
    series_id: Option<i64>,
    hash: String,
    format: String,
    added_at: DateTime<Utc>,
    note: String,
}

impl From<GalleryRow> for GalleryImage {
    fn from(row: GalleryRow) -> Self {
        // The table checks that one of the six is there.
        let owner = (row.anime_id.map(GalleryOwner::Anime))
            .or(row.manga_id.map(GalleryOwner::Manga))
            .or(row.comic_id.map(GalleryOwner::Comic))
            .or(row.film_id.map(GalleryOwner::Film))
            .or(row.series_id.map(GalleryOwner::Series))
            .unwrap_or_else(|| GalleryOwner::Game(row.game_id.unwrap_or_default()));
        Self {
            id: row.id,
            owner,
            hash: row.hash,
            format: row.format,
            added_at: row.added_at,
            note: row.note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database in memory with the migrations up to `last` applied, for what is written before a
    /// later one, and the way to apply the rest.
    async fn migrated_to(last: i64) -> SqlitePool {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .unwrap();
        run(&pool, 1..=last).await;
        pool
    }

    async fn run(pool: &SqlitePool, range: std::ops::RangeInclusive<i64>) {
        for migration in sqlx::migrate!().iter() {
            if range.contains(&migration.version) {
                sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
                    .execute(pool)
                    .await
                    .unwrap();
            }
        }
    }

    /// The images there were stay with their games, in their order and with their notes, once the
    /// gallery takes those of anime and manga; and an image is of one thing alone.
    #[tokio::test]
    async fn the_gallery_of_media_keeps_the_images_of_the_games() {
        let pool = migrated_to(25).await;
        sqlx::raw_sql(
            "INSERT INTO games (id, title, created_at, updated_at)
                 VALUES (7, 'Celeste', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO gallery_images (id, game_id, hash, format, position, added_at, note)
                 VALUES (3, 7, printf('%064d', 1), 'png', 2, '2026-01-02T00:00:00Z', 'segunda'),
                        (4, 7, printf('%064d', 2), 'gif', 1, '2026-01-03T00:00:00Z', 'primeira');",
        )
        .execute(&pool)
        .await
        .unwrap();
        run(&pool, 26..=i64::MAX).await;

        let db = Db { pool: pool.clone() };
        let gallery = db.library().await.unwrap().gallery;
        let kept: Vec<(i64, GalleryOwner, &str)> = (gallery.iter())
            .map(|image| (image.id, image.owner, image.note.as_str()))
            .collect();
        let game = GalleryOwner::Game(7);
        assert_eq!(kept, [(4, game, "primeira"), (3, game, "segunda")]);

        for wrong in [
            "UPDATE gallery_images SET game_id = NULL",
            "INSERT INTO anime (id, title, created_at, updated_at)
                 VALUES (1, 'Frieren', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             UPDATE gallery_images SET anime_id = 1",
        ] {
            assert!(sqlx::raw_sql(wrong).execute(&pool).await.is_err());
        }
        db.delete_game(7).await.unwrap();
        assert!(db.library().await.unwrap().gallery.is_empty());
    }

    /// Those of games, anime and manga stay as they were once the gallery takes those of comics.
    #[tokio::test]
    async fn the_gallery_of_comics_keeps_the_images_there_were() {
        let pool = migrated_to(27).await;
        sqlx::raw_sql(
            "INSERT INTO games (id, title, created_at, updated_at)
                 VALUES (7, 'Celeste', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO anime (id, title, created_at, updated_at)
                 VALUES (7, 'Frieren', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO manga (id, title, created_at, updated_at)
                 VALUES (7, 'Vagabond', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO gallery_images (id, game_id, anime_id, manga_id, hash, format, position,
                                         added_at, note)
                 VALUES (1, 7, NULL, NULL, printf('%064d', 1), 'png', 1,
                         '2026-01-02T00:00:00Z', 'jogo'),
                        (2, NULL, 7, NULL, printf('%064d', 2), 'png', 1,
                         '2026-01-02T00:00:00Z', 'anime'),
                        (3, NULL, NULL, 7, printf('%064d', 3), 'png', 1,
                         '2026-01-02T00:00:00Z', 'mangá');",
        )
        .execute(&pool)
        .await
        .unwrap();
        run(&pool, 28..=i64::MAX).await;

        let gallery = Db { pool }.library().await.unwrap().gallery;
        let kept: Vec<(i64, GalleryOwner, &str)> = (gallery.iter())
            .map(|image| (image.id, image.owner, image.note.as_str()))
            .collect();
        assert_eq!(
            kept,
            [
                (1, GalleryOwner::Game(7), "jogo"),
                (2, GalleryOwner::Anime(7), "anime"),
                (3, GalleryOwner::Manga(7), "mangá"),
            ]
        );
    }

    /// Those there were stay as they were once the gallery takes those of films and series.
    #[tokio::test]
    async fn the_gallery_of_films_and_series_keeps_the_images_there_were() {
        let pool = migrated_to(28).await;
        sqlx::raw_sql(
            "INSERT INTO games (id, title, created_at, updated_at)
                 VALUES (7, 'Celeste', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO comics (id, title, created_at, updated_at)
                 VALUES (7, 'Saga', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO gallery_images (id, game_id, comic_id, hash, format, position, added_at,
                                         note)
                 VALUES (1, 7, NULL, printf('%064d', 1), 'png', 1, '2026-01-02T00:00:00Z', 'jogo'),
                        (2, NULL, 7, printf('%064d', 2), 'png', 1, '2026-01-02T00:00:00Z',
                         'quadrinho');",
        )
        .execute(&pool)
        .await
        .unwrap();
        run(&pool, 29..=i64::MAX).await;

        let gallery = Db { pool }.library().await.unwrap().gallery;
        let kept: Vec<(i64, GalleryOwner, &str)> = (gallery.iter())
            .map(|image| (image.id, image.owner, image.note.as_str()))
            .collect();
        assert_eq!(
            kept,
            [
                (1, GalleryOwner::Game(7), "jogo"),
                (2, GalleryOwner::Comic(7), "quadrinho"),
            ]
        );
    }

    /// Making the table of the games again must keep every game and what refers to it, and its
    /// foreign keys must still cascade afterwards.
    #[tokio::test]
    async fn the_status_ongoing_keeps_the_games_and_what_refers_to_them() {
        let pool = migrated_to(15).await;
        sqlx::raw_sql(
            "INSERT INTO games (id, title, status, created_at, updated_at, logo_url)
                 VALUES (7, 'Minecraft', 'playing', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z',
                         'logo.png');
             INSERT INTO finished_entries (game_id, notes) VALUES (7, 'ender dragon');
             INSERT INTO up_next (game_id, position) VALUES (7, 1);",
        )
        .execute(&pool)
        .await
        .unwrap();
        run(&pool, 16..=i64::MAX).await;

        let db = Db { pool: pool.clone() };
        let library = db.library().await.unwrap();
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].data.logo_url.as_deref(), Some("logo.png"));
        assert_eq!(library.finished.len(), 1);
        assert_eq!(library.up_next, [7]);

        sqlx::query("UPDATE games SET status = 'ongoing' WHERE id = 7")
            .execute(&pool)
            .await
            .unwrap();
        let wrong = sqlx::query("UPDATE games SET status = 'finished' WHERE id = 7")
            .execute(&pool)
            .await;
        assert!(wrong.is_err());
        let violations: Vec<(String,)> =
            sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(violations.is_empty());

        sqlx::query("DELETE FROM games WHERE id = 7")
            .execute(&pool)
            .await
            .unwrap();
        let library = db.library().await.unwrap();
        assert!(library.finished.is_empty() && library.up_next.is_empty());
    }
}
