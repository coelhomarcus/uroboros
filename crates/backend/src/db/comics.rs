//! The comics, and what was read of them.

use super::*;

impl Db {
    pub async fn comic(&self, id: i64) -> Result<Comic> {
        let mut connection = self.pool.acquire().await?;
        fetch_comic(&mut connection, id).await
    }

    pub async fn create_comic(&self, input: &ComicInput) -> Result<Comic> {
        let mut transaction = self.write().await?;
        refuse_added_comic(&mut transaction, input, None).await?;
        let insert = sqlx::query(
            "INSERT INTO comics (title, status, issues, is_ongoing, progress, started_on, notes,
                 cover_url, cover_explicit, banner_url, summary, start_year, published_on,
                 publisher, authors, comicvine_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $17)",
        );
        let id = bind_comic(insert, input)
            .bind(Utc::now())
            .execute(&mut *transaction)
            .await?
            .last_insert_rowid();
        let comic = fetch_comic(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(comic)
    }

    pub async fn update_comic(&self, id: i64, input: &ComicInput) -> Result<Comic> {
        let mut transaction = self.write().await?;
        refuse_added_comic(&mut transaction, input, Some(id)).await?;
        let update = sqlx::query(
            "UPDATE comics SET title = $1, status = $2, issues = $3, is_ongoing = $4,
                 progress = $5, started_on = $6, notes = $7, cover_url = $8, cover_explicit = $9,
                 banner_url = $10, summary = $11, start_year = $12, published_on = $13,
                 publisher = $14, authors = $15, comicvine_id = $16, updated_at = $17
             WHERE id = $18",
        );
        let result = bind_comic(update, input)
            .bind(Utc::now())
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "comic")?;
        let comic = fetch_comic(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(comic)
    }

    /// Its reads go with it.
    pub async fn delete_comic(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM comics WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "comic")
    }

    /// Puts back a comic the user has just removed, with its reads and images, as
    /// [`Self::restore_manga`] does.
    pub async fn restore_comic(&self, removed: &RemovedComic) -> Result<()> {
        let id = removed.comic.id;
        let mut transaction = self.write().await?;
        refuse_added_comic(&mut transaction, &removed.comic.data, None).await?;
        insert_comics(&mut transaction, std::slice::from_ref(&removed.comic)).await?;
        let read: Vec<ComicReadEntry> = (removed.read.iter())
            .filter(|entry| entry.data.comic_id == id)
            .cloned()
            .collect();
        insert_comic_reads(&mut transaction, &read).await?;
        let gallery = media::images_of(&removed.gallery, GalleryOwner::Comic(id));
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Records that the user read a comic to its end. It leaves where it stood and its count starts
    /// over, because the user has just said they are done with it.
    pub async fn create_comic_read(&self, input: &ComicReadInput) -> Result<ComicReadEntry> {
        let mut transaction = self.write().await?;
        let cleared = sqlx::query(
            "UPDATE comics SET status = NULL, started_on = NULL, progress = 0 WHERE id = $1",
        )
        .bind(input.comic_id)
        .execute(&mut *transaction)
        .await?;
        found(cleared.rows_affected(), "comic")?;
        let id = sqlx::query_scalar(
            "INSERT INTO comic_reads (comic_id, started_on, finished_on, notes, rating)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id",
        )
        .bind(input.comic_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(ComicReadEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_comic_read(
        &self,
        id: i64,
        input: &ComicReadInput,
    ) -> Result<ComicReadEntry> {
        self.comic(input.comic_id).await?;
        let result = sqlx::query(
            "UPDATE comic_reads
             SET comic_id = $1, started_on = $2, finished_on = $3, notes = $4, rating = $5
             WHERE id = $6",
        )
        .bind(input.comic_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "read")?;
        Ok(ComicReadEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn delete_comic_read(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM comic_reads WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "read")
    }
}

#[derive(FromRow)]
pub(super) struct ComicRow {
    id: i64,
    title: String,
    status: Option<String>,
    issues: Option<i64>,
    is_ongoing: bool,
    progress: i64,
    started_on: Option<NaiveDate>,
    notes: String,
    cover_url: Option<String>,
    cover_explicit: bool,
    banner_url: Option<String>,
    summary: Option<String>,
    start_year: Option<i32>,
    published_on: Option<NaiveDate>,
    publisher: Option<String>,
    authors: Option<String>,
    comicvine_id: Option<i64>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<ComicRow> for Comic {
    fn from(row: ComicRow) -> Self {
        Self {
            id: row.id,
            data: ComicInput {
                title: row.title,
                status: row.status.as_deref().and_then(ComicStatus::parse),
                issues: row.issues.and_then(|count| count.try_into().ok()),
                is_ongoing: row.is_ongoing,
                progress: row.progress.try_into().unwrap_or(0),
                started_on: row.started_on,
                notes: row.notes,
                cover_url: row.cover_url,
                cover_explicit: row.cover_explicit,
                banner_url: row.banner_url,
                summary: row.summary,
                start_year: row.start_year,
                published_on: row.published_on,
                publisher: row.publisher,
                authors: row.authors,
                comicvine_id: row.comicvine_id,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(FromRow)]
pub(super) struct ComicReadRow {
    id: i64,
    comic_id: i64,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    notes: String,
    rating: Option<i16>,
}

impl From<ComicReadRow> for ComicReadEntry {
    fn from(row: ComicReadRow) -> Self {
        Self {
            id: row.id,
            data: ComicReadInput {
                comic_id: row.comic_id,
                started_on: row.started_on,
                finished_on: row.finished_on,
                notes: row.notes,
                rating: row.rating.and_then(|rating| rating.try_into().ok()),
            },
        }
    }
}

pub(super) async fn fetch_comic(connection: &mut SqliteConnection, id: i64) -> Result<Comic> {
    let row: Option<ComicRow> = sqlx::query_as("SELECT * FROM comics WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Comic::from).ok_or(Error::NotFound("comic"))
}

/// A comic of Comic Vine is in the catalogue once: adding it again would split its reads in two.
async fn refuse_added_comic(
    connection: &mut SqliteConnection,
    input: &ComicInput,
    except: Option<i64>,
) -> Result<()> {
    let Some(comicvine_id) = input.comicvine_id else {
        return Ok(());
    };
    let added: Option<String> =
        sqlx::query_scalar("SELECT title FROM comics WHERE comicvine_id = $1 AND id IS NOT $2")
            .bind(comicvine_id)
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

/// The fields of a comic, as `$1` to `$16` of an insert or an update.
fn bind_comic<'q>(
    query: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments>,
    input: &'q ComicInput,
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments> {
    query
        .bind(&input.title)
        .bind(input.status.map(ComicStatus::as_str))
        .bind(input.issues.map(i64::from))
        .bind(input.is_ongoing)
        .bind(i64::from(input.progress))
        .bind(input.started_on)
        .bind(&input.notes)
        .bind(&input.cover_url)
        .bind(input.cover_explicit)
        .bind(&input.banner_url)
        .bind(&input.summary)
        .bind(input.start_year)
        .bind(input.published_on)
        .bind(&input.publisher)
        .bind(&input.authors)
        .bind(input.comicvine_id)
}

/// Comics with the ids they had, as a restore puts them back.
pub(super) async fn insert_comics(
    connection: &mut SqliteConnection,
    comics: &[Comic],
) -> Result<()> {
    for chunk in comics.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO comics (id, title, status, issues, is_ongoing, progress, started_on,
                 notes, cover_url, cover_explicit, banner_url, summary, start_year, published_on,
                 publisher, authors, comicvine_id, created_at, updated_at) ",
        );
        insert.push_values(chunk, |mut row, comic| {
            let data = &comic.data;
            row.push_bind(comic.id)
                .push_bind(&data.title)
                .push_bind(data.status.map(ComicStatus::as_str))
                .push_bind(data.issues.map(i64::from))
                .push_bind(data.is_ongoing)
                .push_bind(i64::from(data.progress))
                .push_bind(data.started_on)
                .push_bind(&data.notes)
                .push_bind(&data.cover_url)
                .push_bind(data.cover_explicit)
                .push_bind(&data.banner_url)
                .push_bind(&data.summary)
                .push_bind(data.start_year)
                .push_bind(data.published_on)
                .push_bind(&data.publisher)
                .push_bind(&data.authors)
                .push_bind(data.comicvine_id)
                .push_bind(comic.created_at)
                .push_bind(comic.updated_at);
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Reads of comics with the ids they had.
pub(super) async fn insert_comic_reads(
    connection: &mut SqliteConnection,
    reads: &[ComicReadEntry],
) -> Result<()> {
    for chunk in reads.chunks(INSERT_CHUNK) {
        let mut insert = QueryBuilder::new(
            "INSERT INTO comic_reads (id, comic_id, started_on, finished_on, notes, rating) ",
        );
        insert.push_values(chunk, |mut row, entry| {
            let data = &entry.data;
            row.push_bind(entry.id)
                .push_bind(data.comic_id)
                .push_bind(data.started_on)
                .push_bind(data.finished_on)
                .push_bind(&data.notes)
                .push_bind(data.rating.map(i16::from));
        });
        insert.build().execute(&mut *connection).await?;
    }
    Ok(())
}
