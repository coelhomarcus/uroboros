//! The series, and what was watched of them.

use super::*;

impl Db {
    pub async fn series(&self, id: i64) -> Result<Series> {
        let mut connection = self.pool.acquire().await?;
        fetch_series(&mut connection, id).await
    }

    pub async fn create_series(&self, input: &SeriesInput) -> Result<Series> {
        let mut transaction = self.write().await?;
        refuse_added_series(&mut transaction, input, None).await?;
        let insert = sqlx::query(
            "INSERT INTO series (title, title_original, status, episodes, seasons, is_ongoing,
                 progress, started_on, notes, cover_url, cover_explicit, banner_url, summary,
                 released_on, minutes, creators, network, genres, tmdb_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $20)",
        );
        let id = bind_series(insert, input)
            .bind(Utc::now())
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        let series = fetch_series(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(series)
    }

    pub async fn update_series(&self, id: i64, input: &SeriesInput) -> Result<Series> {
        let mut transaction = self.write().await?;
        refuse_added_series(&mut transaction, input, Some(id)).await?;
        let update = sqlx::query(
            "UPDATE series SET title = $1, title_original = $2, status = $3, episodes = $4,
                 seasons = $5, is_ongoing = $6, progress = $7, started_on = $8, notes = $9,
                 cover_url = $10, cover_explicit = $11, banner_url = $12, summary = $13,
                 released_on = $14, minutes = $15, creators = $16, network = $17, genres = $18,
                 tmdb_id = $19, updated_at = $20
             WHERE id = $21",
        );
        let result = bind_series(update, input)
            .bind(Utc::now())
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "series")?;
        let series = fetch_series(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(series)
    }

    /// Its watches go with it.
    pub async fn delete_series(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM series WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "series")
    }

    /// Puts back a series the user has just removed, with its watches and images, as
    /// [`Self::restore_anime`] does.
    pub async fn restore_series(&self, removed: &RemovedSeries) -> Result<()> {
        let id = removed.series.id;
        let mut transaction = self.write().await?;
        refuse_added_series(&mut transaction, &removed.series.data, None).await?;
        insert_series(&mut transaction, std::slice::from_ref(&removed.series)).await?;
        let watched: Vec<SeriesWatchEntry> = (removed.watched.iter())
            .filter(|entry| entry.data.series_id == id)
            .cloned()
            .collect();
        insert_series_watches(&mut transaction, &watched).await?;
        let gallery = media::images_of(&removed.gallery, GalleryOwner::Series(id));
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Records that the user watched a series to its end. It leaves where it stood and its count
    /// starts over, because the user has just said they are done with it.
    pub async fn create_series_watch(&self, input: &SeriesWatchInput) -> Result<SeriesWatchEntry> {
        let mut transaction = self.write().await?;
        let cleared = sqlx::query(
            "UPDATE series SET status = NULL, started_on = NULL, progress = 0 WHERE id = $1",
        )
        .bind(input.series_id)
        .execute(&mut *transaction)
        .await?;
        found(cleared.rows_affected(), "series")?;
        let id = sqlx::query_scalar(
            "INSERT INTO series_watches (series_id, started_on, finished_on, notes, rating)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id",
        )
        .bind(input.series_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(SeriesWatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_series_watch(
        &self,
        id: i64,
        input: &SeriesWatchInput,
    ) -> Result<SeriesWatchEntry> {
        self.series(input.series_id).await?;
        let result = sqlx::query(
            "UPDATE series_watches
             SET series_id = $1, started_on = $2, finished_on = $3, notes = $4, rating = $5
             WHERE id = $6",
        )
        .bind(input.series_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "watch")?;
        Ok(SeriesWatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn delete_series_watch(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM series_watches WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "watch")
    }
}

#[derive(FromRow)]
pub(super) struct SeriesRow {
    id: i64,
    title: String,
    title_original: Option<String>,
    status: Option<String>,
    episodes: Option<i64>,
    seasons: Json<Vec<u32>>,
    is_ongoing: bool,
    progress: i64,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    banner_url: Option<String>,
    summary: Option<String>,
    released_on: Option<NaiveDate>,
    minutes: Option<i64>,
    creators: Option<String>,
    network: Option<String>,
    genres: Json<Vec<String>>,
    tmdb_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<SeriesRow> for Series {
    fn from(row: SeriesRow) -> Self {
        Self {
            id: row.id,
            data: SeriesInput {
                title: row.title,
                title_original: row.title_original,
                status: row.status.as_deref().and_then(SeriesStatus::parse),
                episodes: row.episodes.and_then(|count| count.try_into().ok()),
                seasons: row.seasons.0,
                is_ongoing: row.is_ongoing,
                progress: row.progress.try_into().unwrap_or(0),
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                banner_url: row.banner_url,
                summary: row.summary,
                released_on: row.released_on,
                minutes: row.minutes.and_then(|minutes| minutes.try_into().ok()),
                creators: row.creators,
                network: row.network,
                genres: row.genres.0,
                tmdb_id: row.tmdb_id,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
pub(super) struct SeriesWatchRow {
    id: i64,
    series_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    notes: String,
    rating: Option<i16>,
}

impl From<SeriesWatchRow> for SeriesWatchEntry {
    fn from(row: SeriesWatchRow) -> Self {
        Self {
            id: row.id,
            data: SeriesWatchInput {
                series_id: row.series_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
            },
        }
    }
}

pub(super) async fn fetch_series(connection: &mut SqliteConnection, id: i64) -> Result<Series> {
    let row: Option<SeriesRow> = sqlx::query_as("SELECT * FROM series WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Series::from).ok_or(Error::NotFound("series"))
}

/// One of TMDB is in the catalogue once: adding it again would split its watches in two.
async fn refuse_added_series(
    connection: &mut SqliteConnection,
    input: &SeriesInput,
    except: Option<i64>,
) -> Result<()> {
    let Some(tmdb_id) = input.tmdb_id else {
        return Ok(());
    };
    let added: Option<String> =
        sqlx::query_scalar("SELECT title FROM series WHERE tmdb_id = $1 AND id IS NOT $2")
            .bind(tmdb_id)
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

/// The fields of a series, as `$1` to `$19` of an insert or an update.
fn bind_series<'q>(
    query: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments>,
    input: &'q SeriesInput,
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments> {
    query
        .bind(&input.title)
        .bind(&input.title_original)
        .bind(input.status.map(SeriesStatus::as_str))
        .bind(input.episodes.map(i64::from))
        .bind(Json(&input.seasons))
        .bind(input.is_ongoing)
        .bind(i64::from(input.progress))
        .bind(input.started_on)
        .bind(&input.notes)
        .bind(&input.cover_url)
        .bind(input.cover_explicit)
        .bind(&input.banner_url)
        .bind(&input.summary)
        .bind(input.released_on)
        .bind(input.minutes.map(i64::from))
        .bind(&input.creators)
        .bind(&input.network)
        .bind(Json(&input.genres))
        .bind(input.tmdb_id)
}

/// Series with the ids they had, as a restore puts them back.
pub(super) async fn insert_series(connection: &mut SqliteConnection, all: &[Series]) -> Result<()> {
    for chunk in all.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO series (id, title, title_original, status, episodes, seasons, is_ongoing,
                 progress, started_on, notes, cover_url, cover_explicit, banner_url, summary,
                 released_on, minutes, creators, network, genres, tmdb_id, created_at,
                 updated_at) ",
        );
        insert.push_values(chunk, |mut row, series| {
            let data = &series.data;
            row.push_bind(series.id)
                .push_bind(&data.title)
                .push_bind(&data.title_original)
                .push_bind(data.status.map(SeriesStatus::as_str))
                .push_bind(data.episodes.map(i64::from))
                .push_bind(Json(&data.seasons))
                .push_bind(data.is_ongoing)
                .push_bind(i64::from(data.progress))
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.banner_url)
                .push_bind(&data.summary)
                .push_bind(data.released_on)
                .push_bind(data.minutes.map(i64::from))
                .push_bind(&data.creators)
                .push_bind(&data.network)
                .push_bind(Json(&data.genres))
                .push_bind(data.tmdb_id)
                .push_bind(series.created_at)
                .push_bind(series.updated_at);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Watches of series with the ids they had.
pub(super) async fn insert_series_watches(
    connection: &mut SqliteConnection,
    watches: &[SeriesWatchEntry],
) -> Result<()> {
    for chunk in watches.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO series_watches (id, series_id, started_on, finished_on, notes, rating) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.series_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}
