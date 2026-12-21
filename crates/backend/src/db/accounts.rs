//! The games of the accounts: what a sync replaces, and what the user links, hides and chooses for them.

use super::*;

impl Db {
    /// Replaces what `platform` reported before, keeping the links the user made.
    /// `keep_wishlist` and `keep_shared` are for a sync that could not read them, `unread_wishes` for
    /// the part of the wishlist it could not read.
    ///
    /// Returns the catalogue games that were on the wishlist of the account and no longer are.
    pub async fn replace_platform_games(
        &self,
        platform: Platform,
        games: &[PlatformGame],
        unread_wishes: &[String],
        keep_wishlist: bool,
        keep_shared: bool,
    ) -> Result<Vec<i64>> {
        let mut transaction = self.write().await?;
        let before: Vec<LinkRow> = sqlx::query_as(
            "SELECT external_id, list, game_id, finished_id, unlinked FROM platform_games
             WHERE platform = $1 AND (game_id IS NOT NULL OR unlinked)",
        )
        .bind(platform.as_str())
        .fetch_all(&mut *transaction)
        .await?;
        let found: HashSet<&str> = games.iter().map(|g| g.external_id.as_str()).collect();
        // Steam leaves a wished game out of the wishlist when the family lends it, but the user did
        // not take it out.
        let still_wished: HashSet<&str> = games
            .iter()
            .filter(|game| game.list == AccountList::Wishlist || game.shared)
            .map(|game| game.external_id.as_str())
            .chain(unread_wishes.iter().map(String::as_str))
            .collect();
        let dropped = before
            .iter()
            .filter(|row| {
                let id = row.external_id.as_str();
                row.list == AccountList::Wishlist.as_str()
                    && !still_wished.contains(id)
                    // In another list, it left the wishlist even if that could not be read.
                    && (!keep_wishlist || found.contains(id))
            })
            .filter_map(|row| row.game_id)
            .collect();
        let links: HashMap<String, _> = before
            .into_iter()
            .map(|row| {
                (
                    row.external_id,
                    (row.game_id, row.finished_id, row.unlinked),
                )
            })
            .collect();

        sqlx::query(
            "DELETE FROM platform_games
             WHERE platform = $1 AND NOT ($3 AND shared)
               AND NOT (list = 'wishlist'
                        AND external_id NOT IN (SELECT value FROM json_each($4))
                        AND ($2 OR external_id IN (SELECT value FROM json_each($5))))",
        )
        .bind(platform.as_str())
        .bind(keep_wishlist)
        .bind(keep_shared)
        // A wished game that came back in another list, because it was bought, is replaced.
        .bind(Json(found.into_iter().collect::<Vec<_>>()))
        .bind(Json(unread_wishes))
        .execute(&mut *transaction)
        .await?;
        // One statement for many rows, parsed once.
        for chunk in games.chunks(INSERT_CHUNK) {
            let mut insert = QueryBuilder::new(
                "INSERT INTO platform_games (platform, external_id, name, list, image_url,
                     cover_url, image_explicit, playtime_minutes, last_played_at,
                     trophy_progress, system, added_at, started_on, finished_on, rating, alternative_titles, game_id,
                     finished_id, unlinked, shared, trophy_id, release) ",
            );
            insert.push_values(chunk, |mut row, game| {
                let (game_id, finished_id, unlinked) =
                    links.get(&game.external_id).copied().unwrap_or_default();
                row.push_bind(platform.as_str())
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
                    .push_bind(game_id)
                    .push_bind(finished_id)
                    .push_bind(unlinked)
                    .push_bind(game.shared)
                    .push_bind(&game.trophy_id)
                    .push_bind(game.release.map(Json));
            });
            insert
                .push(" ON CONFLICT DO NOTHING")
                .build()
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(dropped)
    }

    /// Games the user took off the wishlist of an account stop being wished for here too, unless
    /// another account still wishes for them. They stay in the catalogue, with no status.
    pub async fn drop_wishes(&self, game_ids: &[i64]) -> Result<()> {
        sqlx::query(
            "UPDATE games SET status = NULL, updated_at = $2
             WHERE id IN (SELECT value FROM json_each($1)) AND status = 'wishlist'
               AND NOT EXISTS (
                   SELECT 1 FROM platform_games
                   WHERE game_id = games.id AND list = 'wishlist')",
        )
        .bind(Json(game_ids))
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn platform_game(
        &self,
        platform: Platform,
        external_id: &str,
    ) -> Result<PlatformGame> {
        let row: Option<PlatformGameRow> = sqlx::query_as(concat!(
            "SELECT * FROM ",
            platform_games!(),
            " WHERE platform = $1 AND external_id = $2"
        ))
        .bind(platform.as_str())
        .bind(external_id)
        .fetch_optional(&self.pool)
        .await?;
        row.and_then(PlatformGameRow::into_domain)
            .ok_or(Error::NotFound("platform game"))
    }

    /// Says which game, and which of its playthroughs, an account game is.
    pub async fn link_platform_game(&self, link: &LinkPlatformGame) -> Result<PlatformGame> {
        if let Some(id) = link.game_id {
            self.game(id).await?;
        }
        if let Some(id) = link.finished_id {
            let game_id: Option<i64> =
                sqlx::query_scalar("SELECT game_id FROM finished_entries WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&self.pool)
                    .await?;
            let game_id = game_id.ok_or(Error::NotFound("finished entry"))?;
            if link.game_id != Some(game_id) {
                return Err(Error::Invalid(
                    "the finished entry is from another game".into(),
                ));
            }
        }
        // A sync that read the links before this one would write them back without it, so this
        // waits for the write lock as a sync does.
        let mut transaction = self.write().await?;
        let result = sqlx::query(
            "UPDATE platform_games SET game_id = $1, finished_id = $2, unlinked = $1 IS NULL
             WHERE platform = $3 AND external_id = $4",
        )
        .bind(link.game_id)
        .bind(link.finished_id)
        .bind(link.platform.as_str())
        .bind(&link.external_id)
        .execute(&mut *transaction)
        .await?;
        found(result.rows_affected(), "platform game")?;
        transaction.commit().await?;
        self.platform_game(link.platform, &link.external_id).await
    }

    /// The account games linked to a catalogue game.
    pub async fn platform_games_of(&self, game_id: i64) -> Result<Vec<PlatformGame>> {
        let rows: Vec<PlatformGameRow> = sqlx::query_as(concat!(
            "SELECT * FROM ",
            platform_games!(),
            " WHERE game_id = $1 ORDER BY platform, name"
        ))
        .bind(game_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(PlatformGameRow::into_domain)
            .collect())
    }

    pub async fn hide_platform_game(&self, request: &HidePlatformGame) -> Result<PlatformGame> {
        // Checked first, so that a typo does not leave a hidden row for no game.
        self.platform_game(request.platform, &request.external_id)
            .await?;
        let query = if request.hidden {
            "INSERT INTO hidden_platform_games (platform, external_id, hidden_at)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM hidden_platform_games WHERE platform = $1 AND external_id = $2"
        };
        sqlx::query(query)
            .bind(request.platform.as_str())
            .bind(&request.external_id)
            .bind(Utc::now())
            .execute(&self.pool)
            .await?;
        self.platform_game(request.platform, &request.external_id)
            .await
    }

    /// Sets the images of an account game, or with none of them takes them away.
    pub async fn set_account_artwork(&self, request: &AccountArtwork) -> Result<PlatformGame> {
        // Checked first, so that a typo does not leave images for no game.
        self.platform_game(request.platform, &request.external_id)
            .await?;
        let artwork = &request.artwork;
        let query = if artwork.is_empty() {
            sqlx::query("DELETE FROM account_artwork WHERE platform = $1 AND external_id = $2")
                .bind(request.platform.as_str())
                .bind(&request.external_id)
        } else {
            sqlx::query(
                "INSERT INTO account_artwork (platform, external_id, cover_url, cover_explicit,
                     hero_url, logo_url, logo_place)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (platform, external_id) DO UPDATE SET cover_url = excluded.cover_url,
                     cover_explicit = excluded.cover_explicit, hero_url = excluded.hero_url,
                     logo_url = excluded.logo_url, logo_place = excluded.logo_place",
            )
            .bind(request.platform.as_str())
            .bind(&request.external_id)
            .bind(&artwork.cover_url)
            .bind(artwork.cover_explicit)
            .bind(&artwork.hero_url)
            .bind(&artwork.logo_url)
            .bind(artwork.logo_place.map(Json))
        };
        query.execute(&self.pool).await?;
        self.platform_game(request.platform, &request.external_id)
            .await
    }

    /// Links account games recognised by a sync. One the user has linked meanwhile is kept.
    pub async fn link_recognized(&self, links: &[LinkPlatformGame]) -> Result<()> {
        if links.is_empty() {
            return Ok(());
        }
        let mut transaction = self.write().await?;
        for link in links {
            sqlx::query(
                "UPDATE platform_games SET game_id = $1, finished_id = $2
                 WHERE platform = $3 AND external_id = $4 AND game_id IS NULL AND NOT unlinked",
            )
            .bind(link.game_id)
            .bind(link.finished_id)
            .bind(link.platform.as_str())
            .bind(&link.external_id)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}
