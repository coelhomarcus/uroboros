//! The prices of the games on Steam, for the wishes and the sales.

use gpui_kit::Context;
use uroboros_shared::{AccountList, Game, Platform, PlayStationOffer, PricePoint, StorePrice};

use super::{AppState, PRICES_INTERVAL, flatten};
use crate::views::wish_news;

impl AppState {
    pub(super) fn watch_prices(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PRICES_INTERVAL).await;
                if this.update(cx, |this, cx| this.load_prices(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Looks for what is new among the wishes, and tells the user. For when the library or the
    /// prices came in.
    fn look_at_wishes(&mut self, cx: &mut Context<Self>) {
        let mut news = std::mem::take(&mut self.wish_news);
        let before = news.clone();
        let fresh = news.look(self, self.config.quiet_wishes);
        self.wish_news = news;
        if self.wish_news != before {
            self.wish_news.save();
        }
        if fresh.is_empty() {
            return;
        }
        let mut found = self.wish_news.list(self);
        found.retain(|news| fresh.contains(&news.key));
        cx.notify();
        // The state is being changed, and a notice reads it.
        cx.defer(move |cx| wish_news::tell(found, cx));
    }

    /// The user saw what `key` says, or everything.
    pub fn dismiss_wish_news(&mut self, key: Option<&str>, cx: &mut Context<Self>) {
        match key {
            Some(key) => self.wish_news.dismiss(key),
            None => self.wish_news.dismiss_all(),
        }
        self.wish_news.save();
        cx.notify();
    }

    /// Asks for the Steam prices of the catalogue, then of the Steam wishlist. Prices are a bonus, so
    /// a failure leaves the ones already known and says nothing.
    pub(super) fn load_prices(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let catalogue: Vec<i64> = self
            .library
            .games
            .iter()
            .filter_map(|game| game.data.steam_app_id)
            .collect();
        let wished: Vec<i64> = self
            .library
            .platform_games
            .iter()
            .filter(|game| game.platform == Platform::Steam && game.list == AccountList::Wishlist)
            .filter_map(|game| game.external_id.parse().ok())
            .filter(|id| !catalogue.contains(id))
            // As many as the server takes at once.
            .take(2000)
            .collect();
        self.prices_pending = !catalogue.is_empty();
        self.load_playstation_offers(cx);
        // What came out says so without any price.
        self.look_at_wishes(cx);
        cx.spawn(async move |this, cx| {
            // Apart, so that a long wishlist the store refuses to price does not cost the rest.
            for app_ids in [catalogue, wished] {
                if app_ids.is_empty() {
                    continue;
                }
                let asked = app_ids.clone();
                let request = api.spawn(move |api| api.steam_prices(app_ids));
                let result = flatten(request.await);
                let shown = this.update(cx, |this, cx| {
                    this.prices_pending = false;
                    if let Ok(found) = result {
                        // The answer leaves out what the store no longer sells.
                        this.prices.retain(|id, _| !asked.contains(id));
                        let found = found.into_iter();
                        this.prices
                            .extend(found.map(|price| (price.steam_app_id, price)));
                        this.revision += 1;
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            this.update(cx, Self::look_at_wishes).ok();
        })
        .detach();
    }

    /// Asks the PlayStation Store what the games of the PlayStation wishlist cost and what
    /// PlayStation Plus has of them. A bonus as the prices of Steam are: a failure says nothing.
    fn load_playstation_offers(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let wished: Vec<String> = (self.library.platform_games.iter())
            .filter(|game| {
                game.platform == Platform::Playstation && game.list == AccountList::Wishlist
            })
            .map(|game| game.external_id.clone())
            .take(500)
            .collect();
        self.find_playstation_offers(cx);
        if wished.is_empty() {
            return;
        }
        let request = api.spawn(move |api| api.playstation_offers(wished));
        cx.spawn(async move |this, cx| {
            let Ok(offers) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.playstation_prices.clear();
                this.playstation_offers.clear();
                for offer in offers {
                    if let Some(price) = &offer.price {
                        let price = StorePrice {
                            steam_app_id: 0,
                            currency: price.currency.clone(),
                            initial: price.initial,
                            current: price.current,
                            discount_percent: price.discount_percent,
                            initial_formatted: price.initial_formatted.clone(),
                            current_formatted: price.current_formatted.clone(),
                        };
                        this.playstation_prices
                            .insert(offer.product_id.clone(), price);
                    }
                    this.playstation_offers
                        .insert(offer.product_id.clone(), offer);
                }
                this.revision += 1;
                this.look_at_wishes(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Looks on the PlayStation Store for the games wished on other stores or in the catalogue, for
    /// what PlayStation Plus has of them. Only a title the store sells as one full game counts.
    fn find_playstation_offers(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let on_psn: std::collections::HashSet<String> = (self.library.platform_games.iter())
            .filter(|game| game.platform == Platform::Playstation)
            .map(|game| crate::format::fold(&game.name))
            .collect();
        let accounts = (self.library.platform_games.iter())
            .filter(|game| game.list == AccountList::Wishlist && !game.hidden)
            .filter(|game| game.platform != Platform::Playstation)
            .map(|game| game.name.clone());
        let catalogue = (self.library.games.iter())
            .filter(|game| game.data.status == Some(uroboros_shared::GameStatus::Wishlist))
            .map(|game| game.data.title.clone());
        let mut titles: Vec<String> = Vec::new();
        for title in accounts.chain(catalogue) {
            let folded = crate::format::fold(&title);
            if !on_psn.contains(&folded) && !titles.iter().any(|t| crate::format::fold(t) == folded)
            {
                titles.push(title);
            }
        }
        titles.truncate(200);
        if titles.is_empty() {
            return;
        }
        let request = api.spawn(move |api| api.playstation_offers_by_title(titles));
        cx.spawn(async move |this, cx| {
            let Ok(found) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.found_offers = (found.into_iter())
                    .map(|found| (crate::format::fold(&found.title), found.offer))
                    .collect();
                this.revision += 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads what the app saw the PlayStation Store ask for a product, once a run.
    pub fn load_playstation_history(&mut self, product_id: String, cx: &mut Context<Self>) {
        if self.playstation_history.contains_key(&product_id) {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.playstation_history
            .insert(product_id.clone(), Vec::new());
        let asked = product_id.clone();
        let request = api.spawn(move |api| api.playstation_price_history(asked));
        cx.spawn(async move |this, cx| {
            let Ok(history) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.playstation_history.insert(product_id, history);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The lowest price the app saw for a product of the PlayStation Store, as for Steam.
    pub fn lowest_playstation_price(&self, product_id: &str) -> Option<PricePoint> {
        let history = self.playstation_history.get(product_id)?;
        let today = self
            .playstation_prices
            .get(product_id)
            .map(|price| PricePoint {
                seen_on: chrono::Local::now().date_naive(),
                currency: price.currency.clone(),
                current: price.current,
                initial: price.initial,
                discount_percent: price.discount_percent,
            });
        lowest(history, today)
    }

    /// What the PlayStation Store says of a product of the PlayStation wishlist.
    pub fn playstation_offer(&self, product_id: &str) -> Option<&PlayStationOffer> {
        self.playstation_offers.get(product_id)
    }

    /// Asks for the price of a Steam game outside the catalogue and the wishlist, such as one the
    /// friends are playing. A failure only leaves it without a price.
    pub fn load_price(&mut self, app_id: i64, cx: &mut Context<Self>) {
        if self.prices.contains_key(&app_id) {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let request = api.spawn(move |api| api.steam_prices(vec![app_id]));
        cx.spawn(async move |this, cx| {
            let Ok(found) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.prices
                    .extend(found.into_iter().map(|price| (price.steam_app_id, price)));
                this.revision += 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads what the app saw Steam charge for a game, for a page or a dialog that shows its price.
    /// Once a run: the history changes once a day, and the price of today is known anyway.
    pub fn load_price_history(&mut self, app_id: i64, cx: &mut Context<Self>) {
        if self.price_history.contains_key(&app_id) {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.price_history.insert(app_id, Vec::new());
        let request = api.spawn(move |api| api.steam_price_history(app_id));
        cx.spawn(async move |this, cx| {
            let Ok(history) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                this.price_history.insert(app_id, history);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The lowest price the app saw for a game, the latest time it was that low, counting today's.
    /// None until it has seen it on two days: one day says nothing about how low it goes.
    pub fn lowest_price(&self, app_id: i64) -> Option<PricePoint> {
        let history = self.price_history.get(&app_id)?;
        let today = self.prices.get(&app_id).map(|price| PricePoint {
            seen_on: chrono::Local::now().date_naive(),
            currency: price.currency.clone(),
            current: price.current,
            initial: price.initial,
            discount_percent: price.discount_percent,
        });
        lowest(history, today)
    }

    pub fn price_of(&self, game: &Game) -> Option<&StorePrice> {
        self.prices.get(&game.data.steam_app_id?)
    }

    /// A game being sold for less than usual.
    pub fn on_sale(&self, game: &Game) -> Option<&StorePrice> {
        self.price_of(game)
            .filter(|price| price.discount_percent > 0)
    }

    /// Percent off right now.
    pub fn discount(&self, game: &Game) -> Option<u8> {
        self.on_sale(game).map(|price| price.discount_percent)
    }
}

/// The lowest of `history` and `today`, in the currency of today, the latest when it was that low.
/// None when they cover a single day.
fn lowest(history: &[PricePoint], today: Option<PricePoint>) -> Option<PricePoint> {
    let currency = today.as_ref().or(history.last())?.currency.clone();
    // Today first, so that the stable sort keeps it ahead of what was seen earlier that day.
    let mut points: Vec<PricePoint> = (today.into_iter())
        .chain(history.iter().cloned())
        .filter(|point| point.currency == currency)
        .collect();
    points.sort_by_key(|point| point.seen_on);
    points.dedup_by_key(|point| point.seen_on);
    if points.len() < 2 {
        return None;
    }
    points
        .into_iter()
        .min_by(|a, b| a.current.cmp(&b.current).then(b.seen_on.cmp(&a.seen_on)))
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use uroboros_shared::PricePoint;

    use super::lowest;

    fn point(day: &str, current: i64) -> PricePoint {
        PricePoint {
            seen_on: day.parse::<NaiveDate>().unwrap(),
            currency: "BRL".into(),
            current,
            initial: 19990,
            discount_percent: 0,
        }
    }

    #[test]
    fn the_lowest_is_the_latest_time_it_was_that_low_and_needs_two_days() {
        let history = [
            point("2026-11-01", 19990),
            point("2026-11-20", 9995),
            point("2026-11-25", 19990),
            point("2026-11-28", 9995),
        ];
        let found = lowest(&history, Some(point("2026-12-19", 14990))).unwrap();
        assert_eq!(
            (found.current, found.seen_on.to_string().as_str()),
            (9995, "2026-11-28")
        );
        // Today counts, and replaces what was seen earlier the same day.
        let cheaper = lowest(&history, Some(point("2026-11-28", 4990))).unwrap();
        assert_eq!(cheaper.current, 4990);
        // One day alone, or another currency, says nothing.
        assert!(lowest(&[], Some(point("2026-12-19", 100))).is_none());
        let mut dollars = point("2026-12-01", 1);
        dollars.currency = "USD".into();
        assert!(lowest(&[dollars], Some(point("2026-12-19", 100))).is_none());
    }
}
