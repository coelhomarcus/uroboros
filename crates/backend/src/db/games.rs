//! The games of the catalogue and their playthroughs: adding, editing, merging and bringing them back.

use super::*;

impl Db {
    /// Every game of the catalogue, without the playthroughs and the accounts.
    pub async fn games(&self) -> Result<Vec<Game>> {
        let games: Vec<GameRow> = sqlx::query_as("SELECT * FROM games ORDER BY lower(title), id")
            .fetch_all(&self.pool)
            .await?;
        Ok(games.into_iter().map(Game::from).collect())
    }

    pub async fn game(&self, id: i64) -> Result<Game> {
        let mut connection = self.pool.acquire().await?;
        fetch_game(&mut connection, id).await
    }

    pub async fn create_game(&self, input: &GameInput) -> Result<Game> {
        let mut transaction = self.write().await?;
        let id = insert_game(&mut transaction, input).await?;
        let game = fetch_game(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(game)
    }

    pub async fn update_game(&self, id: i64, input: &GameInput) -> Result<Game> {
        let mut transaction = self.write().await?;
        write_game(&mut transaction, id, input).await?;
        let game = fetch_game(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(game)
    }

    /// Fills in what a game is missing with the metadata found for `title`, the first that has each
    /// thing. Finding it takes seconds, in which the user may have edited the game: it goes into the
    /// game as it is now, and nowhere when it has another title by then. `None` when nothing changed.
    pub async fn apply_match(
        &self,
        id: i64,
        title: &str,
        found: &[SearchResult],
    ) -> Result<Option<Game>> {
        let mut transaction = self.write().await?;
        let before = fetch_game(&mut transaction, id).await?.data;
        let mut input = before.clone();
        for result in found {
            result.fill(&mut input);
        }
        if before.title != title || input == before {
            return Ok(None);
        }
        write_game(&mut transaction, id, &input).await?;
        let game = fetch_game(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(Some(game))
    }

    /// Not a user edit, so `updated_at` stays.
    pub async fn set_time_to_beat(&self, id: i64, times: &TimeToBeat) -> Result<Game> {
        let mut transaction = self.write().await?;
        let result = sqlx::query("UPDATE games SET time_to_beat = $1 WHERE id = $2")
            .bind(Json(times))
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "game")?;
        let game = fetch_game(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(game)
    }

    pub async fn delete_game(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM games WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "game")
    }

    /// Records a finished playthrough. The game leaves the backlog, because the user has
    /// just said they are done with it.
    pub async fn create_finished(&self, input: &FinishedInput) -> Result<FinishedEntry> {
        let mut transaction = self.write().await?;
        let cleared =
            sqlx::query("UPDATE games SET status = NULL, started_on = NULL WHERE id = $1")
                .bind(input.game_id)
                .execute(&mut *transaction)
                .await?;
        found(cleared.rows_affected(), "game")?;
        let id = insert_finished(&mut transaction, input).await?;
        transaction.commit().await?;
        Ok(FinishedEntry {
            id,
            data: input.clone(),
        })
    }

    pub async fn update_finished(&self, id: i64, input: &FinishedInput) -> Result<FinishedEntry> {
        self.game(input.game_id).await?;
        let result = sqlx::query(
            "UPDATE finished_entries
             SET game_id = $1, started_on = $2, finished_on = $3, platform = $4, notes = $5, rating = $6,
                 played_on = $7, completion = $8
             WHERE id = $9",
        )
        .bind(input.game_id)
        .bind(input.started_on)
        .bind(input.finished_on)
        .bind(&input.platform)
        .bind(&input.notes)
        .bind(input.rating.map(i16::from))
        .bind(&input.played_on)
        .bind(input.completion.map(Completion::as_str))
        .bind(id)
        .execute(&self.pool)
        .await?;
        found(result.rows_affected(), "finished entry")?;
        Ok(FinishedEntry {
            id,
            data: input.clone(),
        })
    }

    /// Empties what the user wrote about every playthrough, and nothing else of them.
    pub async fn clear_reviews(&self) -> Result<()> {
        sqlx::query("UPDATE finished_entries SET notes = '' WHERE notes <> ''")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Empties the notes of every game.
    pub async fn clear_notes(&self) -> Result<()> {
        sqlx::query("UPDATE games SET notes = '' WHERE notes <> ''")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_finished(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM finished_entries WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "finished entry")
    }

    /// Folds `others` into `keep`, the same game added more than once: their playthroughs, the
    /// account games that stood for them, their collections, their place in the queue and their
    /// images go to it, what it lacks is taken from them, and they leave the catalogue. Asked for
    /// by the user, as any other change to playthroughs.
    pub async fn merge_games(&self, keep: i64, others: &[i64]) -> Result<Game> {
        let others: Vec<i64> = others.iter().copied().filter(|id| *id != keep).collect();
        let mut transaction = self.write().await?;
        let kept = fetch_game(&mut transaction, keep).await?;
        let mut merged = Vec::new();
        for id in &others {
            merged.push(fetch_game(&mut transaction, *id).await?.data);
        }
        let input = merge_input(&kept.data, &merged);
        for id in &others {
            for query in [
                "UPDATE finished_entries SET game_id = $1 WHERE game_id = $2",
                "UPDATE platform_games SET game_id = $1 WHERE game_id = $2",
                "INSERT OR IGNORE INTO collection_games (collection_id, game_id, position, tier)
                 SELECT collection_id, $1, position, tier FROM collection_games WHERE game_id = $2",
                // The queue keeps the first place either of them had.
                "UPDATE up_next SET position = MIN(position,
                     (SELECT position FROM up_next WHERE game_id = $2))
                 WHERE game_id = $1 AND EXISTS (SELECT 1 FROM up_next WHERE game_id = $2)",
                "INSERT OR IGNORE INTO up_next (game_id, position)
                 SELECT $1, position FROM up_next WHERE game_id = $2",
                "UPDATE gallery_images SET game_id = $1,
                     position = position + COALESCE(
                         (SELECT MAX(position) FROM gallery_images WHERE game_id = $1), 0)
                 WHERE game_id = $2",
                "DELETE FROM games WHERE id = $2",
            ] {
                sqlx::query(query)
                    .bind(keep)
                    .bind(id)
                    .execute(&mut *transaction)
                    .await?;
            }
        }
        // With the rest: the others are gone, and what was taken from them is only here.
        write_game(&mut transaction, keep, &input).await?;
        let game = fetch_game(&mut transaction, keep).await?;
        transaction.commit().await?;
        Ok(game)
    }

    /// Puts back a game the user has just removed, and what hung on it, as it was: the undo of a
    /// removal, an explicit action of the user like any other that writes playthroughs. Account
    /// games a sync has linked to something else since stay as they are, and so do games of a
    /// collection or of the queue that are gone.
    pub async fn restore_game(&self, removed: &RemovedGame) -> Result<()> {
        let id = removed.game.id;
        let mut transaction = self.write().await?;
        insert_games(&mut transaction, std::slice::from_ref(&removed.game)).await?;
        let finished: Vec<FinishedEntry> = (removed.finished.iter())
            .filter(|entry| entry.data.game_id == id)
            .cloned()
            .collect();
        insert_finished_entries(&mut transaction, &finished).await?;
        for link in &removed.accounts {
            sqlx::query(
                "UPDATE platform_games SET game_id = $1, finished_id = $2
                 WHERE platform = $3 AND external_id = $4 AND game_id IS NULL",
            )
            .bind(id)
            .bind(link.finished_id)
            .bind(link.platform.as_str())
            .bind(&link.external_id)
            .execute(&mut *transaction)
            .await?;
        }
        for collection in &removed.collections {
            let exists: Option<i64> =
                sqlx::query_scalar("SELECT id FROM collections WHERE id = $1")
                    .bind(collection.id)
                    .fetch_optional(&mut *transaction)
                    .await?;
            if exists.is_none() {
                continue;
            }
            sqlx::query("DELETE FROM collection_games WHERE collection_id = $1")
                .bind(collection.id)
                .execute(&mut *transaction)
                .await?;
            for (position, game_id) in collection.game_ids.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO collection_games (collection_id, game_id, position, tier)
                     SELECT $1, id, $3, $4 FROM games WHERE id = $2",
                )
                .bind(collection.id)
                .bind(game_id)
                .bind(position as i64 + 1)
                .bind(collection.tiers.get(game_id).map(|tier| tier.as_str()))
                .execute(&mut *transaction)
                .await?;
            }
        }
        if removed.up_next.contains(&id) {
            let existing: Vec<i64> = sqlx::query_scalar("SELECT id FROM games")
                .fetch_all(&mut *transaction)
                .await?;
            let order: Vec<i64> = (removed.up_next.iter().copied())
                .filter(|game| existing.contains(game))
                .collect();
            sqlx::query("DELETE FROM up_next")
                .execute(&mut *transaction)
                .await?;
            insert_up_next(&mut transaction, &order).await?;
        }
        let gallery: Vec<GalleryImage> = (removed.gallery.iter())
            .filter(|image| image.owner == GalleryOwner::Game(id))
            .cloned()
            .collect();
        insert_gallery(&mut transaction, &gallery).await?;
        transaction.commit().await?;
        Ok(())
    }
}

/// What a game kept in a merge becomes: its own fields, and those it lacks from the others, in
/// their order. Notes are put together, as the user wrote each of them.
pub(super) fn merge_input(keep: &GameInput, others: &[GameInput]) -> GameInput {
    fn take<T: Clone>(mine: &mut Option<T>, theirs: &Option<T>) {
        if mine.is_none() {
            mine.clone_from(theirs);
        }
    }
    let mut merged = keep.clone();
    for other in others {
        if merged.cover_url.is_none() && other.cover_url.is_some() {
            merged.cover_url.clone_from(&other.cover_url);
            merged.cover_explicit = other.cover_explicit;
        }
        take(&mut merged.status, &other.status);
        take(&mut merged.platform, &other.platform);
        take(&mut merged.started_on, &other.started_on);
        take(&mut merged.hero_url, &other.hero_url);
        take(&mut merged.logo_url, &other.logo_url);
        take(&mut merged.logo_place, &other.logo_place);
        take(&mut merged.summary, &other.summary);
        take(&mut merged.release_date, &other.release_date);
        take(&mut merged.developer, &other.developer);
        take(&mut merged.igdb_id, &other.igdb_id);
        take(&mut merged.vndb_id, &other.vndb_id);
        take(&mut merged.steam_app_id, &other.steam_app_id);
        take(&mut merged.box_art, &other.box_art);
        take(&mut merged.medium, &other.medium);
        if merged.genres.is_empty() {
            merged.genres.clone_from(&other.genres);
        }
        let notes = other.notes.trim();
        if !notes.is_empty() && !merged.notes.contains(notes) {
            merged.notes = match merged.notes.trim() {
                "" => notes.to_owned(),
                mine => format!("{mine}\n\n{notes}"),
            };
        }
    }
    merged
}

/// Writes every field of a game as the user, or a match, left it.
async fn write_game(connection: &mut SqliteConnection, id: i64, input: &GameInput) -> Result<()> {
    let result = sqlx::query(
        "UPDATE games SET title = $1, status = $2, platform = $3, started_on = $4, notes = $5,
             cover_url = $6, cover_explicit = $7, hero_url = $8, summary = $9, release_date = $10,
             developer = $11, genres = $12, igdb_id = $13, vndb_id = $14, steam_app_id = $15,
             updated_at = $16, logo_url = $18, logo_place = $19, box_art = $20, medium = $21,
             -- The times belong to the game they were looked up for. Another title or
             -- IGDB game may be another game, so they are forgotten.
             time_to_beat = CASE WHEN title = $1 AND igdb_id IS $13
                                 THEN time_to_beat END
         WHERE id = $17",
    )
    .bind(&input.title)
    .bind(input.status.map(GameStatus::as_str))
    .bind(&input.platform)
    .bind(input.started_on)
    .bind(&input.notes)
    .bind(&input.cover_url)
    .bind(input.cover_explicit)
    .bind(&input.hero_url)
    .bind(&input.summary)
    .bind(input.release_date)
    .bind(&input.developer)
    .bind(Json(&input.genres))
    .bind(input.igdb_id)
    .bind(&input.vndb_id)
    .bind(input.steam_app_id)
    .bind(Utc::now())
    .bind(id)
    .bind(&input.logo_url)
    .bind(input.logo_place.map(Json))
    .bind(input.box_art.as_ref().map(Json))
    .bind(input.medium.map(Medium::as_str))
    .execute(&mut *connection)
    .await?;
    found(result.rows_affected(), "game")?;
    // An account game that came with images of its own follows those of the catalogue, so that
    // it does not go back to the old ones when the game leaves.
    sqlx::query(
        "UPDATE account_artwork SET cover_url = $1, cover_explicit = $2, hero_url = $3,
             logo_url = $5, logo_place = $6
         WHERE EXISTS (
             SELECT 1 FROM platform_games p
             WHERE p.game_id = $4 AND p.platform = account_artwork.platform
               AND p.external_id = account_artwork.external_id)",
    )
    .bind(&input.cover_url)
    .bind(input.cover_explicit)
    .bind(&input.hero_url)
    .bind(id)
    .bind(&input.logo_url)
    .bind(input.logo_place.map(Json))
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub(super) async fn fetch_game(connection: &mut SqliteConnection, id: i64) -> Result<Game> {
    let row: Option<GameRow> = sqlx::query_as("SELECT * FROM games WHERE id = $1")
        .bind(id)
        .fetch_optional(connection)
        .await?;
    row.map(Game::from).ok_or(Error::NotFound("game"))
}

pub(super) async fn insert_game(
    connection: &mut SqliteConnection,
    input: &GameInput,
) -> Result<i64> {
    let now = Utc::now();
    let id = sqlx::query_scalar(
        "INSERT INTO games (title, status, platform, started_on, notes, cover_url,
             cover_explicit, hero_url, summary, release_date, developer, genres, igdb_id,
             vndb_id, steam_app_id, created_at, updated_at, logo_url, logo_place,
             box_art, medium)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
             $19, $20, $21)
         RETURNING id",
    )
    .bind(&input.title)
    .bind(input.status.map(GameStatus::as_str))
    .bind(&input.platform)
    .bind(input.started_on)
    .bind(&input.notes)
    .bind(&input.cover_url)
    .bind(input.cover_explicit)
    .bind(&input.hero_url)
    .bind(&input.summary)
    .bind(input.release_date)
    .bind(&input.developer)
    .bind(Json(&input.genres))
    .bind(input.igdb_id)
    .bind(&input.vndb_id)
    .bind(input.steam_app_id)
    .bind(now)
    .bind(now)
    .bind(&input.logo_url)
    .bind(input.logo_place.map(Json))
    .bind(input.box_art.as_ref().map(Json))
    .bind(input.medium.map(Medium::as_str))
    .fetch_one(connection)
    .await?;
    Ok(id)
}

pub(super) async fn insert_finished(
    connection: &mut SqliteConnection,
    input: &FinishedInput,
) -> Result<i64> {
    let id = sqlx::query_scalar(
        "INSERT INTO finished_entries (game_id, started_on, finished_on, platform, notes, rating,
             played_on, completion)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id",
    )
    .bind(input.game_id)
    .bind(input.started_on)
    .bind(input.finished_on)
    .bind(&input.platform)
    .bind(&input.notes)
    .bind(input.rating.map(i16::from))
    .bind(&input.played_on)
    .bind(input.completion.map(Completion::as_str))
    .fetch_one(connection)
    .await?;
    Ok(id)
}
