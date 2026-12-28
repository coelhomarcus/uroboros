//! The whole catalogue as one backup, and putting one back in a single transaction.

use super::*;

impl Db {
    /// Every table, ordered by key so that two backups of the same data are equal.
    pub async fn backup(&self) -> Result<Backup> {
        // One snapshot for every table, so that a sync running meanwhile cannot leave a link to
        // a row the backup does not have: a read transaction sees the database as it was at its
        // first read.
        let mut transaction = self.pool.begin().await?;
        let games: Vec<GameRow> = sqlx::query_as("SELECT * FROM games ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let finished: Vec<FinishedRow> =
            sqlx::query_as("SELECT * FROM finished_entries ORDER BY id")
                .fetch_all(&mut *transaction)
                .await?;
        let platform_games: Vec<PlatformGameRow> = sqlx::query_as(concat!(
            "SELECT * FROM ",
            platform_games!(),
            " ORDER BY platform, external_id"
        ))
        .fetch_all(&mut *transaction)
        .await?;
        let hidden: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT platform, external_id, hidden_at FROM hidden_platform_games
             ORDER BY platform, external_id",
        )
        .fetch_all(&mut *transaction)
        .await?;
        let artwork: Vec<ArtworkRow> = sqlx::query_as(
            "SELECT platform, external_id, cover_url, cover_explicit, hero_url, logo_url, logo_place
             FROM account_artwork ORDER BY platform, external_id",
        )
        .fetch_all(&mut *transaction)
        .await?;
        let collections = fetch_collections(&mut transaction).await?;
        let up_next = fetch_up_next(&mut transaction).await?;
        let gallery = fetch_gallery(&mut transaction).await?;
        let anime: Vec<AnimeRow> = sqlx::query_as("SELECT * FROM anime ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let watched: Vec<WatchRow> = sqlx::query_as("SELECT * FROM anime_watches ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let manga: Vec<MangaRow> = sqlx::query_as("SELECT * FROM manga ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let read: Vec<ReadRow> = sqlx::query_as("SELECT * FROM manga_reads ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let comics: Vec<ComicRow> = sqlx::query_as("SELECT * FROM comics ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let comic_reads: Vec<ComicReadRow> =
            sqlx::query_as("SELECT * FROM comic_reads ORDER BY id")
                .fetch_all(&mut *transaction)
                .await?;
        let films: Vec<FilmRow> = sqlx::query_as("SELECT * FROM films ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let film_watches: Vec<FilmWatchRow> =
            sqlx::query_as("SELECT * FROM film_watches ORDER BY id")
                .fetch_all(&mut *transaction)
                .await?;
        let series: Vec<SeriesRow> = sqlx::query_as("SELECT * FROM series ORDER BY id")
            .fetch_all(&mut *transaction)
            .await?;
        let series_watches: Vec<SeriesWatchRow> =
            sqlx::query_as("SELECT * FROM series_watches ORDER BY id")
                .fetch_all(&mut *transaction)
                .await?;
        transaction.commit().await?;
        Ok(Backup {
            desktop: None,
            version: BACKUP_VERSION,
            created_at: Utc::now(),
            games: games.into_iter().map(Game::from).collect(),
            finished: finished.into_iter().map(FinishedEntry::from).collect(),
            platform_games: platform_games
                .into_iter()
                .filter_map(PlatformGameRow::into_domain)
                .collect(),
            hidden_platform_games: hidden
                .into_iter()
                .filter_map(|(platform, external_id, hidden_at)| {
                    Some(HiddenPlatformGame {
                        platform: Platform::parse(&platform)?,
                        external_id,
                        hidden_at,
                    })
                })
                .collect(),
            account_artwork: artwork
                .into_iter()
                .filter_map(ArtworkRow::into_domain)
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

    /// Replaces everything with `backup`, ids included, in one transaction: a failure leaves
    /// the catalogue as it was. The caller checks that the links of the backup hold.
    pub async fn restore(&self, backup: &Backup) -> Result<()> {
        let mut transaction = self.write().await?;
        for delete in [
            "DELETE FROM gallery_images",
            "DELETE FROM comic_reads",
            "DELETE FROM comics",
            "DELETE FROM film_watches",
            "DELETE FROM films",
            "DELETE FROM series_watches",
            "DELETE FROM series",
            "DELETE FROM manga_reads",
            "DELETE FROM manga",
            "DELETE FROM anime_watches",
            "DELETE FROM anime",
            "DELETE FROM up_next",
            "DELETE FROM collection_games",
            "DELETE FROM collections",
            "DELETE FROM hidden_platform_games",
            "DELETE FROM account_artwork",
            "DELETE FROM platform_games",
            "DELETE FROM finished_entries",
            "DELETE FROM games",
        ] {
            sqlx::query(delete).execute(&mut *transaction).await?;
        }

        insert_games(&mut transaction, &backup.games).await?;

        insert_finished_entries(&mut transaction, &backup.finished).await?;

        for chunk in backup.platform_games.chunks(INSERT_CHUNK) {
            let mut insert = QueryBuilder::new(
                "INSERT INTO platform_games (platform, external_id, name, list, image_url,
                     cover_url, image_explicit, playtime_minutes, last_played_at,
                     trophy_progress, system, added_at, started_on, finished_on, rating, alternative_titles, game_id,
                     finished_id, unlinked, shared, trophy_id, release) ",
            );
            insert.push_values(chunk, |mut row, game| {
                row.push_bind(game.platform.as_str())
                    .push_bind(&game.external_id)
                    .push_bind(&game.name)
                    .push_bind(game.list.as_str())
                    .push_bind(&game.image_url)
                    .push_bind(&game.cover_url)
                    .push_bind(game.image_explicit)
                    .push_bind(game.playtime_minutes)
                    .push_bind(game.last_played_at)
                    .push_bind(game.trophy_progress.map(i16::from))
                    .push_bind(&game.system)
                    .push_bind(game.added_at)
                    .push_bind(game.started_on)
                    .push_bind(game.finished_on)
                    .push_bind(game.rating.map(i16::from))
                    .push_bind(Json(&game.alternative_titles))
                    .push_bind(game.game_id)
                    .push_bind(game.finished_id)
                    .push_bind(game.unlinked)
                    .push_bind(game.shared)
                    .push_bind(&game.trophy_id)
                    .push_bind(game.release.map(Json));
            });
            insert.build().execute(&mut *transaction).await?;
        }

        for chunk in backup.hidden_platform_games.chunks(INSERT_CHUNK) {
            let mut insert = QueryBuilder::new(
                "INSERT INTO hidden_platform_games (platform, external_id, hidden_at) ",
            );
            insert.push_values(chunk, |mut row, hidden| {
                row.push_bind(hidden.platform.as_str())
                    .push_bind(&hidden.external_id)
                    .push_bind(hidden.hidden_at);
            });
            insert.build().execute(&mut *transaction).await?;
        }

        for chunk in backup.account_artwork.chunks(INSERT_CHUNK) {
            let mut insert = QueryBuilder::new(
                "INSERT INTO account_artwork (platform, external_id, cover_url, cover_explicit,
                     hero_url, logo_url, logo_place) ",
            );
            insert.push_values(chunk, |mut row, given| {
                row.push_bind(given.platform.as_str())
                    .push_bind(&given.external_id)
                    .push_bind(&given.artwork.cover_url)
                    .push_bind(given.artwork.cover_explicit)
                    .push_bind(&given.artwork.hero_url)
                    .push_bind(&given.artwork.logo_url)
                    .push_bind(given.artwork.logo_place.map(Json));
            });
            insert.build().execute(&mut *transaction).await?;
        }

        for collection in &backup.collections {
            sqlx::query("INSERT INTO collections (id, name, created_at) VALUES ($1, $2, $3)")
                .bind(collection.id)
                .bind(&collection.name)
                .bind(collection.created_at)
                .execute(&mut *transaction)
                .await?;
            let members: Vec<(usize, &i64)> = collection.game_ids.iter().enumerate().collect();
            for chunk in members.chunks(INSERT_CHUNK) {
                let mut insert = QueryBuilder::new(
                    "INSERT INTO collection_games (collection_id, game_id, position, tier) ",
                );
                insert.push_values(chunk, |mut row, (position, game_id)| {
                    row.push_bind(collection.id)
                        .push_bind(**game_id)
                        .push_bind(*position as i64 + 1)
                        .push_bind(collection.tiers.get(game_id).map(|tier| tier.as_str()));
                });
                insert.build().execute(&mut *transaction).await?;
            }
        }

        insert_up_next(&mut transaction, &backup.up_next).await?;

        insert_anime(&mut transaction, &backup.anime).await?;
        insert_watches(&mut transaction, &backup.watched).await?;
        insert_manga(&mut transaction, &backup.manga).await?;
        insert_reads(&mut transaction, &backup.read).await?;
        insert_comics(&mut transaction, &backup.comics).await?;
        insert_comic_reads(&mut transaction, &backup.comic_reads).await?;
        insert_films(&mut transaction, &backup.films).await?;
        insert_film_watches(&mut transaction, &backup.film_watches).await?;
        insert_series(&mut transaction, &backup.series).await?;
        insert_series_watches(&mut transaction, &backup.series_watches).await?;

        // After all it may be of, and in the order of the backup, which is that of each gallery.
        insert_gallery(&mut transaction, &backup.gallery).await?;

        transaction.commit().await?;
        Ok(())
    }
}

/// Games with the ids they had, as a restore puts them back.
pub(super) async fn insert_games(connection: &mut SqliteConnection, games: &[Game]) -> Result<()> {
    for chunk in games.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO games (id, title, status, platform, started_on, notes, cover_url,
                     cover_explicit, hero_url, summary, release_date, developer, genres, igdb_id,
                     vndb_id, steam_app_id, time_to_beat, created_at, updated_at, logo_url,
                     logo_place, box_art, medium) ",
        );
        insert.push_values(chunk, |mut row, game| {
            let data = &game.data;
            row.push_bind(game.id)
                .push_bind(&data.title)
                .push_bind(data.status.map(GameStatus::as_str))
                .push_bind(&data.platform)
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.hero_url)
                .push_bind(&data.summary)
                .push_bind(data.release_date)
                .push_bind(&data.developer)
                .push_bind(Json(&data.genres))
                .push_bind(data.igdb_id)
                .push_bind(&data.vndb_id)
                .push_bind(data.steam_app_id)
                .push_bind(game.time_to_beat.as_ref().map(Json))
                .push_bind(game.created_at)
                .push_bind(game.updated_at)
                .push_bind(&data.logo_url)
                .push_bind(data.logo_place.map(Json))
                .push_bind(data.box_art.as_ref().map(Json))
                .push_bind(data.medium.map(Medium::as_str));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Playthroughs with the ids they had.
pub(super) async fn insert_finished_entries(
    connection: &mut SqliteConnection,
    entries: &[FinishedEntry],
) -> Result<()> {
    for chunk in entries.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO finished_entries (id, game_id, started_on, finished_on, platform,
                     notes, rating, played_on, completion) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.game_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.platform)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from))
                .push_bind(&data.played_on)
                .push_bind(data.completion.map(Completion::as_str));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Images of galleries with the ids they had, each gallery in the order given.
pub(super) async fn insert_gallery(
    connection: &mut SqliteConnection,
    images: &[GalleryImage],
) -> Result<()> {
    let images: Vec<(usize, &GalleryImage)> = images.iter().enumerate().collect();
    for chunk in images.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO gallery_images (id, game_id, anime_id, manga_id, comic_id, film_id,
                 series_id, hash, format, position, added_at, note) ",
        );
        insert.push_values(chunk, |mut row, (position, image)| {
            row.push_bind(image.id)
                .push_bind(image.owner.game())
                .push_bind(image.owner.anime())
                .push_bind(image.owner.manga())
                .push_bind(image.owner.comic())
                .push_bind(image.owner.film())
                .push_bind(image.owner.series())
                .push_bind(&image.hash)
                .push_bind(&image.format)
                .push_bind(*position as i64 + 1)
                .push_bind(image.added_at)
                .push_bind(&image.note);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// The queue, in its order. A game that is not in the catalogue is refused by its foreign key.
pub(super) async fn insert_up_next(connection: &mut SqliteConnection, games: &[i64]) -> Result<()> {
    let order: Vec<(usize, &i64)> = games.iter().enumerate().collect();
    for chunk in order.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new("INSERT INTO up_next (game_id, position) ");
        insert.push_values(chunk, |mut row, (position, game)| {
            row.push_bind(**game).push_bind(*position as i64 + 1);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Anime with the ids they had, as a restore puts them back.
pub(super) async fn insert_anime(connection: &mut SqliteConnection, anime: &[Anime]) -> Result<()> {
    for chunk in anime.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO anime (id, title, title_romaji, title_native, status, format, episodes,
                 progress, started_on, notes, cover_url, cover_explicit, banner_url, summary,
                 season, season_year, aired_on, studio, genres, anilist_id, mal_id, created_at,
                 updated_at) ",
        );
        insert.push_values(chunk, |mut row, anime| {
            let data = &anime.data;
            row.push_bind(anime.id)
                .push_bind(&data.title)
                .push_bind(&data.title_romaji)
                .push_bind(&data.title_native)
                .push_bind(data.status.map(AnimeStatus::as_str))
                .push_bind(data.format.map(AnimeFormat::as_str))
                .push_bind(data.episodes.map(i64::from))
                .push_bind(i64::from(data.progress))
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.banner_url)
                .push_bind(&data.summary)
                .push_bind(data.season.map(AnimeSeason::as_str))
                .push_bind(data.season_year)
                .push_bind(data.aired_on)
                .push_bind(&data.studio)
                .push_bind(Json(&data.genres))
                .push_bind(data.anilist_id)
                .push_bind(data.mal_id)
                .push_bind(anime.created_at)
                .push_bind(anime.updated_at);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Watches with the ids they had.
pub(super) async fn insert_watches(
    connection: &mut SqliteConnection,
    watches: &[WatchEntry],
) -> Result<()> {
    for chunk in watches.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO anime_watches (id, anime_id, started_on, finished_on, notes, rating) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.anime_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Manga with the ids they had, as a restore puts them back.
pub(super) async fn insert_manga(connection: &mut SqliteConnection, manga: &[Manga]) -> Result<()> {
    for chunk in manga.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO manga (id, title, title_romaji, title_native, status, format, country,
                 chapters, volumes, progress, started_on, notes, cover_url, cover_explicit,
                 banner_url, summary, published_on, authors, genres, anilist_id, mal_id,
                 created_at, updated_at) ",
        );
        insert.push_values(chunk, |mut row, manga| {
            let data = &manga.data;
            row.push_bind(manga.id)
                .push_bind(&data.title)
                .push_bind(&data.title_romaji)
                .push_bind(&data.title_native)
                .push_bind(data.status.map(MangaStatus::as_str))
                .push_bind(data.format.map(MangaFormat::as_str))
                .push_bind(&data.country)
                .push_bind(data.chapters.map(i64::from))
                .push_bind(data.volumes.map(i64::from))
                .push_bind(i64::from(data.progress))
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.banner_url)
                .push_bind(&data.summary)
                .push_bind(data.published_on)
                .push_bind(&data.authors)
                .push_bind(Json(&data.genres))
                .push_bind(data.anilist_id)
                .push_bind(data.mal_id)
                .push_bind(manga.created_at)
                .push_bind(manga.updated_at);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Reads with the ids they had.
pub(super) async fn insert_reads(
    connection: &mut SqliteConnection,
    reads: &[ReadEntry],
) -> Result<()> {
    for chunk in reads.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO manga_reads (id, manga_id, started_on, finished_on, notes, rating) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.manga_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}
