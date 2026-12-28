//! The anime and the manga, and what was watched and read of them.

use super::*;
use crate::integrations::AnimeIds;

impl Db {
    /// The anime and manga whose cover came from AniList and that MyAnimeList knows, by kind, id and
    /// id on MyAnimeList: what a switch to the covers of MyAnimeList looks at.
    pub async fn anilist_covers(&self) -> Result<Vec<(MediaKind, i64, i64)>> {
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT 'anime', id, mal_id FROM anime
                 WHERE mal_id IS NOT NULL AND cover_url LIKE '%anilist.co/%'
             UNION ALL
             SELECT 'manga', id, mal_id FROM manga
                 WHERE mal_id IS NOT NULL AND cover_url LIKE '%anilist.co/%'",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok((rows.into_iter())
            .map(|(kind, id, mal_id)| {
                let kind = match kind.as_str() {
                    "anime" => MediaKind::Anime,
                    _ => MediaKind::Manga,
                };
                (kind, id, mal_id)
            })
            .collect())
    }

    /// Changes the cover of an anime or a manga alone, as a switch of all of them does.
    pub async fn set_media_cover(&self, kind: MediaKind, id: i64, url: &str) -> Result<()> {
        let query = match kind {
            MediaKind::Anime => "UPDATE anime SET cover_url = $1, updated_at = $2 WHERE id = $3",
            MediaKind::Manga => "UPDATE manga SET cover_url = $1, updated_at = $2 WHERE id = $3",
            MediaKind::Comic => "UPDATE comics SET cover_url = $1, updated_at = $2 WHERE id = $3",
            MediaKind::Film => "UPDATE films SET cover_url = $1, updated_at = $2 WHERE id = $3",
            MediaKind::Series => "UPDATE series SET cover_url = $1, updated_at = $2 WHERE id = $3",
        };
        let result = sqlx::query(query)
            .bind(url)
            .bind(Utc::now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), kind.as_str())
    }

    pub async fn manga(&self, id: i64) -> Result<Manga> {
        let mut connection = self.pool.acquire().await?;
        fetch_manga(&mut connection, id).await
    }

    pub async fn create_manga(&self, input: &MangaInput) -> Result<Manga> {
        let mut transaction = self.write().await?;
        refuse_added_manga(&mut transaction, input, None).await?;
        let insert = sqlx::query(
            "INSERT INTO manga (title, title_romaji, title_native, status, format, country,
                 chapters, volumes, progress, started_on, notes, cover_url, cover_explicit,
                 banner_url, summary, published_on, authors, genres, anilist_id, mal_id,
                 created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $21)",
        );
        let id = bind_manga(insert, input)
            .bind(Utc::now())
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        let manga = fetch_manga(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(manga)
    }

    pub async fn update_manga(&self, id: i64, input: &MangaInput) -> Result<Manga> {
        let mut transaction = self.write().await?;
        refuse_added_manga(&mut transaction, input, Some(id)).await?;
        let update = sqlx::query(
            "UPDATE manga SET title = $1, title_romaji = $2, title_native = $3, status = $4,
                 format = $5, country = $6, chapters = $7, volumes = $8, progress = $9,
                 started_on = $10, notes = $11, cover_url = $12, cover_explicit = $13,
                 banner_url = $14, summary = $15, published_on = $16, authors = $17, genres = $18,
                 anilist_id = $19, mal_id = $20, updated_at = $21
             WHERE id = $22",
        );
        let result = bind_manga(update, input)
            .bind(Utc::now())
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "manga")?;
        let manga = fetch_manga(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(manga)
    }

    /// Its reads go with it.
    pub async fn delete_manga(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM manga WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "manga")
    }

    /// Puts back a manga the user has just removed, with its reads and images, as it was: the undo of a removal,
    /// an explicit action of the user like any other that writes reads. One added again since is not
    /// put beside itself.
    pub async fn restore_manga(&self, removed: &RemovedManga) -> Result<()> {
        let id = removed.manga.id;
        let mut transaction = self.write().await?;
        refuse_added_manga(&mut transaction, &removed.manga.data, None).await?;
        insert_manga(&mut transaction, std::slice::from_ref(&removed.manga)).await?;
        let read: Vec<ReadEntry> = (removed.read.iter())
            .filter(|entry| entry.data.manga_id == id)
            .cloned()
            .collect();
        insert_reads(&mut transaction, &read).await?;
        let gallery = images_of(&removed.gallery, GalleryOwner::Manga(id));
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Records that the user read a manga to its end. It leaves where it stood and its count starts
    /// over, because the user has just said they are done with it.
    pub async fn create_read(&self, input: &ReadInput) -> Result<ReadEntry> {
        let mut transaction = self.write().await?;
        let cleared = sqlx::query(
            "UPDATE manga SET status = NULL, started_on = NULL, progress = 0 WHERE id = $1",
        )
        .bind(input.manga_id)
        .execute(&mut *transaction)
        .await?;
        found(cleared.rows_affected(), "manga")?;
        let id = sqlx::query_scalar(
            "INSERT INTO manga_reads (manga_id, started_on, finished_on, notes, rating)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id",
        )
        .bind(input.manga_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(ReadEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_read(&self, id: i64, input: &ReadInput) -> Result<ReadEntry> {
        self.manga(input.manga_id).await?;
        let result = sqlx::query(
            "UPDATE manga_reads
             SET manga_id = $1, started_on = $2, finished_on = $3, notes = $4, rating = $5
             WHERE id = $6",
        )
        .bind(input.manga_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "read")?;
        Ok(ReadEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn delete_read(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM manga_reads WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "read")
    }

    /// Every anime one of the sites has, by its ids there.
    pub async fn anime_ids(&self) -> Result<Vec<AnimeIds>> {
        let rows: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT id, anilist_id, mal_id FROM anime
                 WHERE anilist_id IS NOT NULL OR mal_id IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok((rows.into_iter())
            .map(|(id, anilist_id, mal_id)| AnimeIds {
                id,
                anilist_id,
                mal_id,
            })
            .collect())
    }

    pub async fn anime(&self, id: i64) -> Result<Anime> {
        let mut connection = self.pool.acquire().await?;
        fetch_anime(&mut connection, id).await
    }

    pub async fn create_anime(&self, input: &AnimeInput) -> Result<Anime> {
        let mut transaction = self.write().await?;
        refuse_added_anime(&mut transaction, input, None).await?;
        let insert = sqlx::query(
            "INSERT INTO anime (title, title_romaji, title_native, status, format, episodes,
                 progress, started_on, notes, cover_url, cover_explicit, banner_url, summary, season,
                 season_year, aired_on, studio, genres, anilist_id, mal_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $21)",
        );
        let id = bind_anime(insert, input)
            .bind(Utc::now())
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        let anime = fetch_anime(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(anime)
    }

    pub async fn update_anime(&self, id: i64, input: &AnimeInput) -> Result<Anime> {
        let mut transaction = self.write().await?;
        refuse_added_anime(&mut transaction, input, Some(id)).await?;
        let update = sqlx::query(
            "UPDATE anime SET title = $1, title_romaji = $2, title_native = $3, status = $4,
                 format = $5, episodes = $6, progress = $7, started_on = $8, notes = $9,
                 cover_url = $10, cover_explicit = $11, banner_url = $12, summary = $13,
                 season = $14, season_year = $15, aired_on = $16, studio = $17, genres = $18,
                 anilist_id = $19, mal_id = $20, updated_at = $21
             WHERE id = $22",
        );
        let result = bind_anime(update, input)
            .bind(Utc::now())
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "anime")?;
        let anime = fetch_anime(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(anime)
    }

    /// Its watches go with it.
    pub async fn delete_anime(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM anime WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "anime")
    }

    /// Puts back an anime the user has just removed, with its watches and images, as [`Self::restore_manga`]
    /// does.
    pub async fn restore_anime(&self, removed: &RemovedAnime) -> Result<()> {
        let id = removed.anime.id;
        let mut transaction = self.write().await?;
        refuse_added_anime(&mut transaction, &removed.anime.data, None).await?;
        insert_anime(&mut transaction, std::slice::from_ref(&removed.anime)).await?;
        let watched: Vec<WatchEntry> = (removed.watched.iter())
            .filter(|entry| entry.data.anime_id == id)
            .cloned()
            .collect();
        insert_watches(&mut transaction, &watched).await?;
        let gallery = images_of(&removed.gallery, GalleryOwner::Anime(id));
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Records that the user watched an anime to its end. It leaves where it stood and its count
    /// starts over, because the user has just said they are done with it.
    pub async fn create_watch(&self, input: &WatchInput) -> Result<WatchEntry> {
        let mut transaction = self.write().await?;
        let cleared = sqlx::query(
            "UPDATE anime SET status = NULL, started_on = NULL, progress = 0 WHERE id = $1",
        )
        .bind(input.anime_id)
        .execute(&mut *transaction)
        .await?;
        found(cleared.rows_affected(), "anime")?;
        let id = insert_watch(&mut transaction, input).await?;
        transaction.commit().await?;
        Ok(WatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_watch(&self, id: i64, input: &WatchInput) -> Result<WatchEntry> {
        self.anime(input.anime_id).await?;
        let result = sqlx::query(
            "UPDATE anime_watches
             SET anime_id = $1, started_on = $2, finished_on = $3, notes = $4, rating = $5
             WHERE id = $6",
        )
        .bind(input.anime_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "watch")?;
        Ok(WatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn delete_watch(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM anime_watches WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "watch")
    }
}

pub(super) fn images_of(gallery: &[GalleryImage], owner: GalleryOwner) -> Vec<GalleryImage> {
    (gallery.iter())
        .filter(|image| image.owner == owner)
        .cloned()
        .collect()
}

pub(super) async fn fetch_anime(connection: &mut SqliteConnection, id: i64) -> Result<Anime> {
    let row: Option<AnimeRow> = sqlx::query_as("SELECT * FROM anime WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Anime::from).ok_or(Error::NotFound("anime"))
}

/// An anime of AniList or of MyAnimeList is in the catalogue once: adding it again would split its
/// watches in two.
pub(super) async fn refuse_added_anime(
    connection: &mut SqliteConnection,
    input: &AnimeInput,
    except: Option<i64>,
) -> Result<()> {
    // Only an id that changes can make it a copy: one it had already is how it was saved, and
    // refusing it would lock what was there before this rule, such as a restored catalogue.
    let had: Option<(Option<i64>, Option<i64>)> = match except {
        Some(id) => {
            sqlx::query_as("SELECT anilist_id, mal_id FROM anime WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?
        }
        None => None,
    };
    let (old_anilist, old_mal) = had.unwrap_or_default();
    let anilist_id = input.anilist_id.filter(|id| Some(*id) != old_anilist);
    let mal_id = input.mal_id.filter(|id| Some(*id) != old_mal);
    if anilist_id.is_none() && mal_id.is_none() {
        return Ok(());
    }
    let added: Option<String> = sqlx::query_scalar(
        "SELECT title FROM anime WHERE (anilist_id = $1 OR mal_id = $2) AND id IS NOT $3",
    )
    .bind(anilist_id)
    .bind(mal_id)
    .bind(except)
    .fetch_optional(&mut *connection)
    .await?;
    match added {
        Some(title) => Err(Error::Invalid(format!(
            "{title} is already in the catalogue"
        ))),
        None => Ok(()),
    }
}

/// The fields of an anime, as `$1` to `$20` of an insert or an update.
pub(super) fn bind_anime<'q>(
    query: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments>,
    input: &'q AnimeInput,
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments> {
    query
        .bind(&input.title)
        .bind(&input.title_romaji)
        .bind(&input.title_native)
        .bind(input.status.map(AnimeStatus::as_str))
        .bind(input.format.map(AnimeFormat::as_str))
        .bind(input.episodes.map(i64::from))
        .bind(i64::from(input.progress))
        .bind(input.started_on)
        .bind(&input.notes)
        .bind(&input.cover_url)
        .bind(input.cover_explicit)
        .bind(&input.banner_url)
        .bind(&input.summary)
        .bind(input.season.map(AnimeSeason::as_str))
        .bind(input.season_year)
        .bind(input.aired_on)
        .bind(&input.studio)
        .bind(Json(&input.genres))
        .bind(input.anilist_id)
        .bind(input.mal_id)
}

pub(super) async fn insert_watch(
    connection: &mut SqliteConnection,
    input: &WatchInput,
) -> Result<i64> {
    let id = sqlx::query_scalar(
        "INSERT INTO anime_watches (anime_id, started_on, finished_on, notes, rating)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(input.anime_id)
    .bind(input.started_on)
    .bind(input.finished_on)
    .bind(&input.notes)
    .bind(input.rating.map(i16::from))
    .fetch_one(connection)
    .await?;
    Ok(id)
}

pub(super) async fn fetch_manga(connection: &mut SqliteConnection, id: i64) -> Result<Manga> {
    let row: Option<MangaRow> = sqlx::query_as("SELECT * FROM manga WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Manga::from).ok_or(Error::NotFound("manga"))
}

/// A manga of AniList or of MyAnimeList is in the catalogue once: adding it again would split its
/// reads in two.
pub(super) async fn refuse_added_manga(
    connection: &mut SqliteConnection,
    input: &MangaInput,
    except: Option<i64>,
) -> Result<()> {
    // Only an id that changes can make it a copy: one it had already is how it was saved, and
    // refusing it would lock what was there before this rule, such as a restored catalogue.
    let had: Option<(Option<i64>, Option<i64>)> = match except {
        Some(id) => {
            sqlx::query_as("SELECT anilist_id, mal_id FROM manga WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?
        }
        None => None,
    };
    let (old_anilist, old_mal) = had.unwrap_or_default();
    let anilist_id = input.anilist_id.filter(|id| Some(*id) != old_anilist);
    let mal_id = input.mal_id.filter(|id| Some(*id) != old_mal);
    if anilist_id.is_none() && mal_id.is_none() {
        return Ok(());
    }
    let added: Option<String> = sqlx::query_scalar(
        "SELECT title FROM manga WHERE (anilist_id = $1 OR mal_id = $2) AND id IS NOT $3",
    )
    .bind(anilist_id)
    .bind(mal_id)
    .bind(except)
    .fetch_optional(&mut *connection)
    .await?;
    match added {
        Some(title) => Err(Error::Invalid(format!(
            "{title} is already in the catalogue"
        ))),
        None => Ok(()),
    }
}

/// The fields of a manga, as `$1` to `$20` of an insert or an update.
pub(super) fn bind_manga<'q>(
    query: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments>,
    input: &'q MangaInput,
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments> {
    query
        .bind(&input.title)
        .bind(&input.title_romaji)
        .bind(&input.title_native)
        .bind(input.status.map(MangaStatus::as_str))
        .bind(input.format.map(MangaFormat::as_str))
        .bind(&input.country)
        .bind(input.chapters.map(i64::from))
        .bind(input.volumes.map(i64::from))
        .bind(i64::from(input.progress))
        .bind(input.started_on)
        .bind(&input.notes)
        .bind(&input.cover_url)
        .bind(input.cover_explicit)
        .bind(&input.banner_url)
        .bind(&input.summary)
        .bind(input.published_on)
        .bind(&input.authors)
        .bind(Json(&input.genres))
        .bind(input.anilist_id)
        .bind(input.mal_id)
}
