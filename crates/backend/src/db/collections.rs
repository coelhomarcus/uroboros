//! Collections, the queue of what to play next, and the galleries of screenshots.

use super::*;

impl Db {
    /// Puts an image at the end of the gallery of `owner`.
    pub async fn add_gallery_image(
        &self,
        owner: GalleryOwner,
        input: &GalleryInput,
    ) -> Result<GalleryImage> {
        let mut transaction = self.write().await?;
        match owner {
            GalleryOwner::Game(id) => drop(fetch_game(&mut transaction, id).await?),
            GalleryOwner::Anime(id) => drop(fetch_anime(&mut transaction, id).await?),
            GalleryOwner::Manga(id) => drop(fetch_manga(&mut transaction, id).await?),
            GalleryOwner::Comic(id) => drop(fetch_comic(&mut transaction, id).await?),
            GalleryOwner::Film(id) => drop(fetch_film(&mut transaction, id).await?),
            GalleryOwner::Series(id) => drop(fetch_series(&mut transaction, id).await?),
        }
        let row: GalleryRow = sqlx::query_as(
            "INSERT INTO gallery_images (game_id, anime_id, manga_id, comic_id, film_id,
                                         series_id, hash, format, position, added_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                     (SELECT COALESCE(MAX(position), 0) + 1 FROM gallery_images
                      WHERE game_id IS $1 AND anime_id IS $2 AND manga_id IS $3
                          AND comic_id IS $4 AND film_id IS $5 AND series_id IS $6), $9)
             RETURNING id, game_id, anime_id, manga_id, comic_id, film_id, series_id, hash, format,
                 added_at, note",
        )
        .bind(owner.game())
        .bind(owner.anime())
        .bind(owner.manga())
        .bind(owner.comic())
        .bind(owner.film())
        .bind(owner.series())
        .bind(&input.hash)
        .bind(&input.format)
        .bind(Utc::now())
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(row.into())
    }

    /// Replaces what the user wrote about an image.
    pub async fn set_gallery_note(&self, id: i64, note: &str) -> Result<GalleryImage> {
        let row: Option<GalleryRow> = sqlx::query_as(
            "UPDATE gallery_images SET note = $2 WHERE id = $1
             RETURNING id, game_id, anime_id, manga_id, comic_id, film_id, series_id, hash, format,
                 added_at, note",
        )
        .bind(id)
        .bind(note)
        .fetch_optional(&self.pool)
        .await?;
        row.map(GalleryImage::from)
            .ok_or(Error::NotFound("gallery image"))
    }

    /// Takes an image out of its gallery. Its file is the desktop's to keep or delete.
    pub async fn delete_gallery_image(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM gallery_images WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "gallery image")
    }

    /// Replaces the games to play next with `games`, in that order. The caller checks that none
    /// repeats.
    pub async fn set_up_next(&self, games: &[i64]) -> Result<Vec<i64>> {
        let mut transaction = self.write().await?;
        // A short list: each game is looked up, so that a missing one is named as such.
        for game in games {
            fetch_game(&mut transaction, *game).await?;
        }
        sqlx::query("DELETE FROM up_next")
            .execute(&mut *transaction)
            .await?;
        insert_up_next(&mut transaction, games).await?;
        let order = fetch_up_next(&mut transaction).await?;
        transaction.commit().await?;
        Ok(order)
    }

    pub async fn create_collection(&self, name: &str) -> Result<Collection> {
        let mut transaction = self.write().await?;
        ensure_unique_name(&mut transaction, name, None).await?;
        let id = sqlx::query_scalar(
            "INSERT INTO collections (name, created_at) VALUES ($1, $2) RETURNING id",
        )
        .bind(name)
        .bind(Utc::now())
        .fetch_one(&mut *transaction)
        .await?;
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }

    pub async fn rename_collection(&self, id: i64, name: &str) -> Result<Collection> {
        let mut transaction = self.write().await?;
        ensure_unique_name(&mut transaction, name, Some(id)).await?;
        let result = sqlx::query("UPDATE collections SET name = $1 WHERE id = $2")
            .bind(name)
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        found(result.rows_affected(), "collection")?;
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }

    /// The games stay in the catalogue.
    pub async fn delete_collection(&self, id: i64) -> Result<()> {
        let result = sqlx::query("DELETE FROM collections WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(result.rows_affected(), "collection")
    }

    /// Puts `game_id` at the end of the collection. A game already in it stays where it was.
    pub async fn add_to_collection(&self, id: i64, game_id: i64) -> Result<Collection> {
        let mut transaction = self.write().await?;
        fetch_collection(&mut transaction, id).await?;
        fetch_game(&mut transaction, game_id).await?;
        sqlx::query(
            "INSERT INTO collection_games (collection_id, game_id, position)
             VALUES ($1, $2, (SELECT COALESCE(MAX(position), 0) + 1
                              FROM collection_games WHERE collection_id = $1))
             ON CONFLICT (collection_id, game_id) DO NOTHING",
        )
        .bind(id)
        .bind(game_id)
        .execute(&mut *transaction)
        .await?;
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }

    /// Puts the games of a collection in the order of `games`, which must be the games it has.
    pub async fn order_collection(&self, id: i64, games: &[i64]) -> Result<Collection> {
        let mut transaction = self.write().await?;
        let current = fetch_collection(&mut transaction, id).await?;
        let mut given = games.to_vec();
        given.sort_unstable();
        let mut held = current.game_ids.clone();
        held.sort_unstable();
        if given != held {
            return Err(Error::Invalid(
                "the order must have every game of the collection once".into(),
            ));
        }
        for (position, game_id) in games.iter().enumerate() {
            sqlx::query(
                "UPDATE collection_games SET position = $1
                 WHERE collection_id = $2 AND game_id = $3",
            )
            .bind(position as i64 + 1)
            .bind(id)
            .bind(game_id)
            .execute(&mut *transaction)
            .await?;
        }
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }

    /// Gives a game of the collection a tier, or takes it away.
    pub async fn set_collection_tier(
        &self,
        id: i64,
        game_id: i64,
        tier: Option<Tier>,
    ) -> Result<Collection> {
        let mut transaction = self.write().await?;
        let result = sqlx::query(
            "UPDATE collection_games SET tier = $1 WHERE collection_id = $2 AND game_id = $3",
        )
        .bind(tier.map(Tier::as_str))
        .bind(id)
        .bind(game_id)
        .execute(&mut *transaction)
        .await?;
        found(result.rows_affected(), "game in the collection")?;
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }

    /// Takes `game_id` out of the collection, if it was there.
    pub async fn remove_from_collection(&self, id: i64, game_id: i64) -> Result<Collection> {
        let mut transaction = self.write().await?;
        sqlx::query("DELETE FROM collection_games WHERE collection_id = $1 AND game_id = $2")
            .bind(id)
            .bind(game_id)
            .execute(&mut *transaction)
            .await?;
        let collection = fetch_collection(&mut transaction, id).await?;
        transaction.commit().await?;
        Ok(collection)
    }
}

/// Every image: those of the games, then of each kind of media, each gallery in its order.
pub(super) async fn fetch_gallery(connection: &mut SqliteConnection) -> Result<Vec<GalleryImage>> {
    let rows: Vec<GalleryRow> = sqlx::query_as(
        "SELECT id, game_id, anime_id, manga_id, comic_id, film_id, series_id, hash, format,
                added_at, note
         FROM gallery_images
         ORDER BY game_id NULLS LAST, anime_id NULLS LAST, manga_id NULLS LAST,
                  comic_id NULLS LAST, film_id NULLS LAST, series_id, position, id",
    )
    .fetch_all(connection)
    .await?;
    Ok(rows.into_iter().map(GalleryImage::from).collect())
}

pub(super) async fn fetch_up_next(connection: &mut SqliteConnection) -> Result<Vec<i64>> {
    Ok(
        sqlx::query_scalar("SELECT game_id FROM up_next ORDER BY position")
            .fetch_all(connection)
            .await?,
    )
}

/// Every collection, by name, with its games in the order they were added.
pub(super) async fn fetch_collections(
    connection: &mut SqliteConnection,
) -> Result<Vec<Collection>> {
    let rows: Vec<(i64, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, name, created_at FROM collections ORDER BY name COLLATE NOCASE, id",
    )
    .fetch_all(&mut *connection)
    .await?;
    let members: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT collection_id, game_id, tier FROM collection_games
         ORDER BY collection_id, position",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut games: HashMap<i64, Vec<(i64, Option<String>)>> = HashMap::new();
    for (collection, game, tier) in members {
        games.entry(collection).or_default().push((game, tier));
    }
    Ok(rows
        .into_iter()
        .map(|(id, name, created_at)| {
            collection(id, name, created_at, games.remove(&id).unwrap_or_default())
        })
        .collect())
}

pub(super) async fn fetch_collection(
    connection: &mut SqliteConnection,
    id: i64,
) -> Result<Collection> {
    let row: Option<(String, DateTime<Utc>)> =
        sqlx::query_as("SELECT name, created_at FROM collections WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *connection)
            .await?;
    let (name, created_at) = row.ok_or(Error::NotFound("collection"))?;
    let members = sqlx::query_as(
        "SELECT game_id, tier FROM collection_games WHERE collection_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *connection)
    .await?;
    Ok(collection(id, name, created_at, members))
}

/// A collection from its rows: its games in order, each with the tier it may have.
pub(super) fn collection(
    id: i64,
    name: String,
    created_at: DateTime<Utc>,
    members: Vec<(i64, Option<String>)>,
) -> Collection {
    let tiers = (members.iter())
        .filter_map(|(game, tier)| Some((*game, Tier::parse(tier.as_deref()?)?)))
        .collect();
    Collection {
        id,
        name,
        game_ids: members.into_iter().map(|(game, _)| game).collect(),
        created_at,
        tiers,
    }
}

/// A name another collection has would break its unique index: refused with a reason instead.
pub(super) async fn ensure_unique_name(
    connection: &mut SqliteConnection,
    name: &str,
    except: Option<i64>,
) -> Result<()> {
    let taken: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM collections WHERE name = $1 COLLATE NOCASE AND id IS NOT $2",
    )
    .bind(name)
    .bind(except)
    .fetch_optional(connection)
    .await?;
    match taken {
        Some(_) => Err(Error::Invalid(format!(
            "a collection named {name} already exists"
        ))),
        None => Ok(()),
    }
}
