//! What the providers said, kept to ask them less: translations, prices, page art, icons and boxes.

use super::*;

impl Db {
    /// The Portuguese of a text translated before.
    pub async fn translation(&self, source: &str) -> Result<Option<String>> {
        Ok(
            sqlx::query_scalar("SELECT translated FROM translations WHERE source = $1")
                .bind(source)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn save_translation(&self, source: &str, translated: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO translations (source, translated, created_at) VALUES ($1, $2, $3)
             ON CONFLICT (source) DO UPDATE
             SET translated = excluded.translated, created_at = excluded.created_at",
        )
        .bind(source)
        .bind(translated)
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Keeps what Steam charges today for each of `prices`. Asked again the same day, the last
    /// answer stays: a sale that starts in the afternoon is the price of that day.
    pub async fn record_prices(&self, prices: &[StorePrice]) -> Result<()> {
        if prices.is_empty() {
            return Ok(());
        }
        let today = Utc::now().date_naive();
        let mut transaction = self.write().await?;
        for price in prices {
            sqlx::query(
                "INSERT INTO price_history
                     (steam_app_id, seen_on, currency, current, initial, discount_percent)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (steam_app_id, seen_on) DO UPDATE
                 SET currency = excluded.currency, current = excluded.current,
                     initial = excluded.initial, discount_percent = excluded.discount_percent",
            )
            .bind(price.steam_app_id)
            .bind(today)
            .bind(&price.currency)
            .bind(price.current)
            .bind(price.initial)
            .bind(i64::from(price.discount_percent))
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Keeps what the PlayStation Store asks today for each of `offers` that is for sale.
    pub async fn record_playstation_prices(&self, offers: &[PlayStationOffer]) -> Result<()> {
        let priced: Vec<(&String, &OfferPrice)> = (offers.iter())
            .filter_map(|offer| Some((&offer.product_id, offer.price.as_ref()?)))
            .collect();
        if priced.is_empty() {
            return Ok(());
        }
        let today = Utc::now().date_naive();
        let mut transaction = self.write().await?;
        for (product_id, price) in priced {
            sqlx::query(
                "INSERT INTO playstation_price_history
                     (product_id, seen_on, currency, current, initial, discount_percent)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (product_id, seen_on) DO UPDATE
                 SET currency = excluded.currency, current = excluded.current,
                     initial = excluded.initial, discount_percent = excluded.discount_percent",
            )
            .bind(product_id)
            .bind(today)
            .bind(&price.currency)
            .bind(price.current)
            .bind(price.initial)
            .bind(i64::from(price.discount_percent))
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Every price the app saw for a product of the PlayStation Store, the oldest first.
    pub async fn playstation_price_history(&self, product_id: &str) -> Result<Vec<PricePoint>> {
        let rows: Vec<(NaiveDate, String, i64, i64, i64)> = sqlx::query_as(
            "SELECT seen_on, currency, current, initial, discount_percent
             FROM playstation_price_history WHERE product_id = $1 ORDER BY seen_on",
        )
        .bind(product_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(price_point).collect())
    }

    /// Every price the app saw for a game, the oldest first.
    pub async fn price_history(&self, steam_app_id: i64) -> Result<Vec<PricePoint>> {
        let rows: Vec<(NaiveDate, String, i64, i64, i64)> = sqlx::query_as(
            "SELECT seen_on, currency, current, initial, discount_percent FROM price_history
             WHERE steam_app_id = $1 ORDER BY seen_on",
        )
        .bind(steam_app_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(price_point).collect())
    }

    /// What was found for the top of the page of a game, and when.
    pub async fn page_art(&self, game: &str) -> Result<Option<(PageArt, DateTime<Utc>)>> {
        let row: Option<(Option<String>, Option<String>, DateTime<Utc>)> =
            sqlx::query_as("SELECT logo_url, hero_url, looked_at FROM page_art WHERE game = $1")
                .bind(game)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(logo_url, hero_url, looked_at)| (PageArt { logo_url, hero_url }, looked_at)))
    }

    pub async fn save_page_art(&self, game: &str, art: &PageArt) -> Result<()> {
        sqlx::query(
            "INSERT INTO page_art (game, logo_url, hero_url, looked_at) VALUES ($1, $2, $3, $4)
             ON CONFLICT (game) DO UPDATE SET logo_url = excluded.logo_url,
                 hero_url = excluded.hero_url, looked_at = excluded.looked_at",
        )
        .bind(game)
        .bind(&art.logo_url)
        .bind(&art.hero_url)
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The icon found for a game, and when it was looked for.
    pub async fn game_icon(&self, game: &str) -> Result<Option<(Option<String>, DateTime<Utc>)>> {
        Ok(
            sqlx::query_as("SELECT icon_url, looked_at FROM game_icons WHERE game = $1")
                .bind(game)
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    pub async fn save_game_icon(&self, game: &str, icon: Option<&str>) -> Result<()> {
        sqlx::query(
            "INSERT INTO game_icons (game, icon_url, looked_at) VALUES ($1, $2, $3)
             ON CONFLICT (game) DO UPDATE SET icon_url = excluded.icon_url,
                 looked_at = excluded.looked_at",
        )
        .bind(game)
        .bind(icon)
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The boxes found for a visual novel, and when.
    pub async fn novel_boxes(&self, novel: &str) -> Result<Option<(Vec<BoxArt>, DateTime<Utc>)>> {
        let row: Option<(Json<Vec<BoxArt>>, DateTime<Utc>)> =
            sqlx::query_as("SELECT boxes, looked_at FROM novel_boxes WHERE novel = $1")
                .bind(novel)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(boxes, looked_at)| (boxes.0, looked_at)))
    }

    pub async fn save_novel_boxes(&self, novel: &str, boxes: &[BoxArt]) -> Result<()> {
        sqlx::query(
            "INSERT INTO novel_boxes (novel, boxes, looked_at) VALUES ($1, $2, $3)
             ON CONFLICT (novel) DO UPDATE SET boxes = excluded.boxes,
                 looked_at = excluded.looked_at",
        )
        .bind(novel)
        .bind(Json(boxes))
        .bind(Utc::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Recover the purpose of old, unlabelled image files from local data
    /// only. Stream the index so it never needs to fit in memory twice.
    pub async fn visit_cached_art(
        &self,
        mut art: impl FnMut(ArtworkKind, &str),
        mut scan: impl FnMut(&BoxArt),
    ) -> Result<()> {
        type Artwork = (Option<String>, Option<String>, Option<String>);
        let mut images = sqlx::query_as::<_, Artwork>(
            "SELECT cover_url, hero_url, logo_url FROM games
             UNION ALL SELECT cover_url, hero_url, logo_url FROM account_artwork
             UNION ALL SELECT NULL, hero_url, logo_url FROM page_art
             UNION ALL SELECT cover_url, NULL, NULL FROM platform_games
             UNION ALL SELECT image_url, NULL, NULL FROM platform_games",
        )
        .fetch(&self.pool);
        while let Some((cover, hero, logo)) = images.try_next().await? {
            for (kind, url) in [
                (ArtworkKind::Cover, cover),
                (ArtworkKind::Hero, hero),
                (ArtworkKind::Logo, logo),
            ] {
                if let Some(url) = url {
                    art(kind, &url);
                }
            }
        }
        let mut saved = sqlx::query_scalar::<_, Json<BoxArt>>(
            "SELECT box_art FROM games WHERE box_art IS NOT NULL
             UNION ALL SELECT j.value FROM novel_boxes n, json_each(n.boxes) j",
        )
        .fetch(&self.pool);
        while let Some(Json(edition)) = saved.try_next().await? {
            scan(&edition);
        }
        let mut indexed =
            sqlx::query_scalar::<_, Json<Vec<Sides>>>("SELECT boxes FROM launchbox_games")
                .fetch(&self.pool);
        while let Some(Json(boxes)) = indexed.try_next().await? {
            for side in boxes {
                scan(&side.into_art(None, false));
            }
        }
        Ok(())
    }

    /// When the file of LaunchBox was last read.
    pub async fn launchbox_read_at(&self) -> Result<Option<DateTime<Utc>>> {
        Ok(
            sqlx::query_scalar("SELECT read_at FROM launchbox_reads ORDER BY read_at DESC LIMIT 1")
                .fetch_optional(&self.pool)
                .await?,
        )
    }

    /// Only the fields used to rank releases. A cached VNDB edition is already
    /// a match by id, even when the LaunchBox index is still empty.
    pub(crate) async fn box_candidates(&self) -> Result<Vec<BoxCandidate>> {
        Ok(sqlx::query_as(
            "SELECT g.id, g.title, g.platform, g.release_date,
                    json_extract(n.boxes, '$[0]') AS cached
             FROM games g
             LEFT JOIN novel_boxes n ON n.novel = coalesce(g.vndb_id,
                 (SELECT p.external_id FROM platform_games p
                  WHERE p.platform = 'vndb' AND p.game_id = g.id LIMIT 1))
             WHERE g.box_art IS NULL",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// One indexed lookup per normalised title in a single round trip. Two
    /// aliases of one game must never duplicate its editions.
    pub async fn boxed_games(
        &self,
        titles: &[(i64, String)],
    ) -> Result<HashMap<i64, Vec<BoxedGame>>> {
        if titles.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<BoxedRow> = sqlx::query_as(
            "WITH matches AS (
                 SELECT DISTINCT r.value ->> 0 AS requested, t.game
                 FROM json_each($1) r JOIN launchbox_titles t ON t.title = r.value ->> 1
             )
             SELECT m.requested, g.system, g.year, g.explicit, g.boxes
             FROM matches m JOIN launchbox_games g ON g.id = m.game
             ORDER BY m.requested, g.id",
        )
        .bind(Json(titles))
        .fetch_all(&self.pool)
        .await?;
        let mut found = HashMap::<_, Vec<_>>::new();
        for row in rows {
            found.entry(row.requested).or_default().push(BoxedGame {
                titles: vec![],
                system: row.system,
                year: row.year,
                explicit: row.explicit,
                boxes: row.boxes.0,
            });
        }
        Ok(found)
    }

    /// Takes these in the place of all LaunchBox had before.
    pub async fn replace_boxed_games(&self, games: &[BoxedGame]) -> Result<DateTime<Utc>> {
        let mut transaction = self.write().await?;
        for statement in [
            "DELETE FROM launchbox_games",
            "DELETE FROM launchbox_titles",
            "DELETE FROM launchbox_reads",
        ] {
            sqlx::query(statement).execute(&mut *transaction).await?;
        }
        for (id, game) in (1_i64..).zip(games) {
            sqlx::query(
                "INSERT INTO launchbox_games (id, system, year, explicit, boxes)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(id)
            .bind(&game.system)
            .bind(game.year)
            .bind(game.explicit)
            .bind(Json(&game.boxes))
            .execute(&mut *transaction)
            .await?;
            sqlx::query(
                "INSERT OR IGNORE INTO launchbox_titles (title, game)
                 SELECT value, $2 FROM json_each($1)",
            )
            .bind(Json(&game.titles))
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        }
        let read_at = Utc::now();
        sqlx::query("INSERT INTO launchbox_reads (read_at) VALUES ($1)")
            .bind(read_at)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(read_at)
    }
}

/// A line of a price history, as both tables keep it.
pub(super) fn price_point(
    (seen_on, currency, current, initial, discount): (NaiveDate, String, i64, i64, i64),
) -> PricePoint {
    PricePoint {
        seen_on,
        currency,
        current,
        initial,
        discount_percent: u8::try_from(discount).unwrap_or(0),
    }
}
