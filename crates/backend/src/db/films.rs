//! The films, and what was watched of them.

use super::*;

impl Db {
    pub async fn film(&self, id: i64) -> Result<Film> {
        let mut connection = self.pool.acquire().await?;
        fetch_film(&mut connection, id).await
    }

    pub async fn create_film(&self, input: &FilmInput) -> Result<Film> {
        let mut transaction = self.write().await?;
        refuse_added_film(&mut transaction, input, None).await?;
        let insert = sqlx::query(
            "INSERT INTO films (title, title_original, status, started_on, notes, cover_url,
                 cover_explicit, banner_url, summary, released_on, minutes, directors, studio,
                 genres, tmdb_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16)",
        );
        let id = bind_film(insert, input)
            .bind(Utc::now())
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        let film = fetch_film(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(film)
    }

    pub async fn update_film(&self, id: i64, input: &FilmInput) -> Result<Film> {
        let mut transaction = self.write().await?;
        refuse_added_film(&mut transaction, input, Some(id)).await?;
        let update = sqlx::query(
            "UPDATE films SET title = $1, title_original = $2, status = $3, started_on = $4,
                 notes = $5, cover_url = $6, cover_explicit = $7, banner_url = $8, summary = $9,
                 released_on = $10, minutes = $11, directors = $12, studio = $13, genres = $14,
                 tmdb_id = $15, updated_at = $16
             WHERE id = $17",
        );
        let result = bind_film(update, input)
            .bind(Utc::now())
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "film")?;
        let film = fetch_film(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(film)
    }

    /// Its watches go with it.
    pub async fn delete_film(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM films WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "film")
    }

    /// Puts back a film the user has just removed, with its watches and images, as
    /// [`Self::restore_anime`] does.
    pub async fn restore_film(&self, removed: &RemovedFilm) -> Result<()> {
        let id = removed.film.id;
        let mut transaction = self.write().await?;
        refuse_added_film(&mut transaction, &removed.film.data, None).await?;
        insert_films(&mut transaction, std::slice::from_ref(&removed.film)).await?;
        let watched: Vec<FilmWatchEntry> = (removed.watched.iter())
            .filter(|entry| entry.data.film_id == id)
            .cloned()
            .collect();
        insert_film_watches(&mut transaction, &watched).await?;
        let gallery = media::images_of(&removed.gallery, GalleryOwner::Film(id));
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Records that the user watched a film to its end. It leaves where it stood, because
    /// the user has just said they are done with it.
    pub async fn create_film_watch(&self, input: &FilmWatchInput) -> Result<FilmWatchEntry> {
        let mut transaction = self.write().await?;
        let cleared =
            sqlx::query("UPDATE films SET status = NULL, started_on = NULL WHERE id = $1")
                .bind(input.film_id)
                .execute(&mut *transaction)
                .await?;
        found(cleared.rows_affected(), "film")?;
        let id = sqlx::query_scalar(
            "INSERT INTO film_watches (film_id, started_on, finished_on, notes, rating)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id",
        )
        .bind(input.film_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(FilmWatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_film_watch(
        &self,
        id: i64,
        input: &FilmWatchInput,
    ) -> Result<FilmWatchEntry> {
        self.film(input.film_id).await?;
        let result = sqlx::query(
            "UPDATE film_watches
             SET film_id = $1, started_on = $2, finished_on = $3, notes = $4, rating = $5
             WHERE id = $6",
        )
        .bind(input.film_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "watch")?;
        Ok(FilmWatchEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn delete_film_watch(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM film_watches WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "watch")
    }
}

#[derive(FromRow)]
pub(super) struct FilmRow {
    id: i64,
    title: String,
    title_original: Option<String>,
    status: Option<String>,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    banner_url: Option<String>,
    summary: Option<String>,
    released_on: Option<NaiveDate>,
    minutes: Option<i64>,
    directors: Option<String>,
    studio: Option<String>,
    genres: Json<Vec<String>>,
    tmdb_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<FilmRow> for Film {
    fn from(row: FilmRow) -> Self {
        Self {
            id: row.id,
            data: FilmInput {
                title: row.title,
                title_original: row.title_original,
                status: row.status.as_deref().and_then(FilmStatus::parse),
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                banner_url: row.banner_url,
                summary: row.summary,
                released_on: row.released_on,
                minutes: row.minutes.and_then(|minutes| minutes.try_into().ok()),
                directors: row.directors,
                studio: row.studio,
                genres: row.genres.0,
                tmdb_id: row.tmdb_id,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
pub(super) struct FilmWatchRow {
    id: i64,
    film_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    notes: String,
    rating: Option<i16>,
}

impl From<FilmWatchRow> for FilmWatchEntry {
    fn from(row: FilmWatchRow) -> Self {
        Self {
            id: row.id,
            data: FilmWatchInput {
                film_id: row.film_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
            },
        }
    }
}

pub(super) async fn fetch_film(connection: &mut SqliteConnection, id: i64) -> Result<Film> {
    let row: Option<FilmRow> = sqlx::query_as("SELECT * FROM films WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Film::from).ok_or(Error::NotFound("film"))
}

/// One of TMDB is in the catalogue once: adding it again would split its watches in two.
async fn refuse_added_film(
    connection: &mut SqliteConnection,
    input: &FilmInput,
    except: Option<i64>,
) -> Result<()> {
    let Some(tmdb_id) = input.tmdb_id else {
        return Ok(());
    };
    let added: Option<String> =
        sqlx::query_scalar("SELECT title FROM films WHERE tmdb_id = $1 AND id IS NOT $2")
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

/// The fields of a film, as `$1` to `$15` of an insert or an update.
fn bind_film<'q>(
    query: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments>,
    input: &'q FilmInput,
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments> {
    query
        .bind(&input.title)
        .bind(&input.title_original)
        .bind(input.status.map(FilmStatus::as_str))
        .bind(input.started_on)
        .bind(&input.notes)
        .bind(&input.cover_url)
        .bind(input.cover_explicit)
        .bind(&input.banner_url)
        .bind(&input.summary)
        .bind(input.released_on)
        .bind(input.minutes.map(i64::from))
        .bind(&input.directors)
        .bind(&input.studio)
        .bind(Json(&input.genres))
        .bind(input.tmdb_id)
}

/// Films with the ids they had, as a restore puts them back.
pub(super) async fn insert_films(connection: &mut SqliteConnection, all: &[Film]) -> Result<()> {
    for chunk in all.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO films (id, title, title_original, status, started_on, notes, cover_url,
                 cover_explicit, banner_url, summary, released_on, minutes, directors, studio,
                 genres, tmdb_id, created_at, updated_at) ",
        );
        insert.push_values(chunk, |mut row, film| {
            let data = &film.data;
            row.push_bind(film.id)
                .push_bind(&data.title)
                .push_bind(&data.title_original)
                .push_bind(data.status.map(FilmStatus::as_str))
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.banner_url)
                .push_bind(&data.summary)
                .push_bind(data.released_on)
                .push_bind(data.minutes.map(i64::from))
                .push_bind(&data.directors)
                .push_bind(&data.studio)
                .push_bind(Json(&data.genres))
                .push_bind(data.tmdb_id)
                .push_bind(film.created_at)
                .push_bind(film.updated_at);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Watches of films with the ids they had.
pub(super) async fn insert_film_watches(
    connection: &mut SqliteConnection,
    watches: &[FilmWatchEntry],
) -> Result<()> {
    for chunk in watches.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO film_watches (id, film_id, started_on, finished_on, notes, rating) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.film_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}
