//! What is new among the wishes: one that went on sale, or came out. What each was like when last
//! seen is kept in a file, so that a sale is told once, even one that began with the app closed.
//! What the app sees for the first time is only noted: the user knows what they have just wished for.

use std::{collections::BTreeMap, fs, path::PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uroboros_shared::{DatePrecision, Platform, Release, StorePrice};

use crate::{
    config, format,
    news::{News, Told, What},
    state::AppState,
    toast::Cover,
    views::{
        tiles::Opens,
        wishlist::{Wish, account_price, today, wishes},
    },
    widgets::Shape,
};

const FILE: &str = "wishes.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WishNews {
    /// By the store and the product, which each has a price of its own.
    sales: BTreeMap<String, Sale>,
    /// By the wish.
    launches: BTreeMap<String, Launch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Sale {
    /// Off, when last seen. 0 out of a sale.
    percent: u8,
    /// While it lasts, for one that began under the eyes of the app.
    #[serde(default)]
    told: Option<Told>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Launch {
    is_out: bool,
    #[serde(default)]
    told: Option<Told>,
}

/// A wish as it is now.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    key: String,
    /// Each product it is on sale as, and how much off, once its store said the price.
    products: Vec<(String, Option<u8>)>,
    /// None when nobody says when it comes out.
    is_out: Option<bool>,
}

impl WishNews {
    pub fn load() -> Self {
        file()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// As the config: a few kilobytes, written only when they change.
    pub fn save(&self) {
        let written = serde_json::to_vec(self)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| match file() {
                Some(path) => config::write_whole(&path, &bytes),
                None => Ok(()),
            });
        if let Err(error) = written {
            tracing::warn!("cannot save what is new in the wishes: {error:#}");
        }
    }

    /// Takes the wishes as they are now, and gives the keys of what the user was not told. With
    /// `is_quiet`, everything is noted and nothing is new.
    pub fn look(&mut self, state: &AppState, is_quiet: bool) -> Vec<String> {
        let wishes = wishes(&state.library);
        let today = today();
        let looks: Vec<Look> = (wishes.iter())
            .map(|wish| Look {
                key: key(wish),
                products: (products(wish, state).into_iter())
                    .map(|(key, price)| (key, price.map(|price| price.discount_percent)))
                    .collect(),
                is_out: wish.release().map(|release| is_out(release, today)),
            })
            .collect();
        let fresh = self.note(&looks, Utc::now());
        if is_quiet {
            self.forget();
            return Vec::new();
        }
        fresh
    }

    fn note(&mut self, looks: &[Look], now: DateTime<Utc>) -> Vec<String> {
        let mut fresh = Vec::new();
        for look in looks {
            for (key, percent) in &look.products {
                let Some(percent) = *percent else { continue };
                let sale = self.sales.entry(key.clone()).or_insert(Sale {
                    percent,
                    told: None,
                });
                if percent > sale.percent {
                    sale.told = Some(Told::now(now));
                    fresh.push(key.clone());
                }
                sale.told = sale.told.filter(|told| percent > 0 && !told.is_old(now));
                sale.percent = percent;
            }
            if let Some(is_out) = look.is_out {
                let launch = (self.launches.entry(look.key.clone()))
                    .or_insert(Launch { is_out, told: None });
                if is_out && !launch.is_out {
                    launch.told = Some(Told::now(now));
                    fresh.push(look.key.clone());
                }
                // Unless it was put off again.
                launch.told = launch.told.filter(|told| is_out && !told.is_old(now));
                launch.is_out = is_out;
            }
        }
        // What is no longer wished for.
        self.sales
            .retain(|key, _| (looks.iter()).any(|l| l.products.iter().any(|(k, _)| k == key)));
        self.launches
            .retain(|key, _| looks.iter().any(|look| look.key == *key));
        fresh
    }

    fn told(&self) -> impl Iterator<Item = &Told> {
        let sales = self.sales.values().filter_map(|sale| sale.told.as_ref());
        sales.chain(self.launches.values().filter_map(|l| l.told.as_ref()))
    }

    /// The user has not seen something of it.
    pub fn has_unseen(&self) -> bool {
        self.told().any(|told| told.is_new)
    }

    /// Everything told that still holds, the launches first and then the largest discounts.
    pub fn list(&self, state: &AppState) -> Vec<News> {
        if self.told().next().is_none() {
            return Vec::new();
        }
        let today = today();
        let mut news = Vec::new();
        for wish in wishes(&state.library) {
            let news_of = |key: String, what: What, told: Told| News {
                key,
                title: wish.title().to_owned(),
                what,
                told,
                opens: Opens::wish(&wish),
                cover: {
                    let (url, explicit) = wish.cover();
                    Cover {
                        title: wish.title().to_owned().into(),
                        url: url.map(str::to_owned),
                        explicit,
                        // As the wall of the wishes shows them.
                        shape: Shape::Tall,
                    }
                },
            };
            let key = key(&wish);
            if let Some(release) = wish.release()
                && let Some(told) = self.launches.get(&key).and_then(|launch| launch.told)
            {
                let is_today = release.date == Some(today);
                news.push(news_of(key, What::Launch { is_today }, told));
            }
            // One store it is on sale in, what is new first: the others would say its name again.
            let sale = (products(&wish, state).into_iter())
                .filter_map(|(key, price)| {
                    let told = self.sales.get(&key)?.told?;
                    Some((key, price?, told))
                })
                .min_by_key(|(.., told)| !told.is_new);
            if let Some((key, price, told)) = sale {
                let what = What::Sale {
                    percent: price.discount_percent,
                    price: format::money(price.current, &price.currency),
                };
                news.push(news_of(key, what, told));
            }
        }
        news.sort_by_key(|news| match news.what {
            What::Launch { .. } => (0, 0),
            What::Sale { percent, .. } => (1, 100 - percent.min(100)),
            _ => (2, 0),
        });
        news
    }

    /// The user saw everything told until now.
    pub fn see_all(&mut self) {
        let sales = self.sales.values_mut().map(|sale| &mut sale.told);
        let launches = self.launches.values_mut().map(|launch| &mut launch.told);
        for told in sales.chain(launches).flatten() {
            told.is_new = false;
        }
    }

    /// Nothing is told anymore, but what was noted stays: the user does not want to hear of it.
    pub fn forget(&mut self) {
        self.sales.values_mut().for_each(|sale| sale.told = None);
        (self.launches.values_mut()).for_each(|launch| launch.told = None);
    }
}

/// Of a day, from that day on; of anything vaguer, once it is over.
fn is_out(release: Release, today: NaiveDate) -> bool {
    match (release.precision, release.date) {
        (DatePrecision::Day, Some(date)) => date <= today,
        _ => !release.is_upcoming(today),
    }
}

/// The same for as long as it is wished for, whatever it is called or linked to.
fn key(wish: &Wish) -> String {
    match (wish.copies.first(), wish.game) {
        (Some(copy), _) => format!("wish:{:?}:{}", copy.platform, copy.external_id),
        (None, Some(game)) => format!("wish:game:{}", game.id),
        (None, None) => String::new(),
    }
}

/// What a wish is in each store that says its price.
fn products<'s>(wish: &Wish, state: &'s AppState) -> Vec<(String, Option<&'s StorePrice>)> {
    let mut products: Vec<_> = (wish.copies.iter())
        .filter(|copy| copy.platform != Platform::Vndb)
        .map(|copy| {
            let key = format!("{:?}:{}", copy.platform, copy.external_id);
            (key, account_price(copy, state))
        })
        .collect();
    if let Some(game) = wish.game
        && let Some(app_id) = game.data.steam_app_id
        && !(wish.copies.iter()).any(|copy| copy.platform == Platform::Steam)
    {
        products.push((
            format!("{:?}:{app_id}", Platform::Steam),
            state.price_of(game),
        ));
    }
    products
}

fn file() -> Option<PathBuf> {
    Some(config::data_dir()?.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: DateTime<Utc> = DateTime::UNIX_EPOCH;

    fn look(key: &str, percent: Option<u8>, is_out: Option<bool>) -> Look {
        Look {
            key: key.into(),
            products: vec![(format!("steam:{key}"), percent)],
            is_out,
        }
    }

    #[test]
    fn a_sale_is_told_once_when_it_begins_and_again_when_it_gets_better() {
        let mut news = WishNews::default();
        // Seen for the first time, on sale or not, nothing is new.
        assert!(news.note(&[look("a", Some(30), None)], NOW).is_empty());
        assert!(news.note(&[look("a", Some(30), None)], NOW).is_empty());
        assert_eq!(news.note(&[look("a", Some(50), None)], NOW), ["steam:a"]);
        assert!(news.has_unseen());
        news.see_all();
        assert!(!news.has_unseen());
        // Seen, it is still there for as long as the sale lasts.
        assert!(news.sales["steam:a"].told.is_some());
        // The same sale, or a smaller one after it, says nothing.
        assert!(news.note(&[look("a", Some(50), None)], NOW).is_empty());
        assert!(news.note(&[look("a", Some(20), None)], NOW).is_empty());
        assert!(!news.has_unseen());
        // Over, then another.
        assert!(news.note(&[look("a", Some(0), None)], NOW).is_empty());
        assert_eq!(news.note(&[look("a", Some(10), None)], NOW), ["steam:a"]);
        // One nobody saw before it ended is not told anymore.
        news.note(&[look("a", Some(0), None)], NOW);
        assert!(news.sales["steam:a"].told.is_none());
    }

    #[test]
    fn a_price_that_did_not_come_changes_nothing() {
        let mut news = WishNews::default();
        news.note(&[look("a", Some(0), None)], NOW);
        assert!(news.note(&[look("a", None, None)], NOW).is_empty());
        assert_eq!(news.note(&[look("a", Some(40), None)], NOW), ["steam:a"]);
        assert!(news.note(&[look("a", None, None)], NOW).is_empty());
        assert!(news.has_unseen());
    }

    #[test]
    fn a_launch_is_told_when_the_game_was_awaited() {
        let mut news = WishNews::default();
        assert!(news.note(&[look("old", None, Some(true))], NOW).is_empty());
        news.note(&[look("new", None, Some(false))], NOW);
        assert_eq!(news.note(&[look("new", None, Some(true))], NOW), ["new"]);
        // Put off at the last moment, and no longer wished for.
        news.note(&[look("new", None, Some(false))], NOW);
        assert!(news.launches["new"].told.is_none());
        news.note(&[], NOW);
        assert_eq!(news, WishNews::default());
    }

    #[test]
    fn a_game_is_out_on_its_day_and_a_vague_one_when_its_period_ends() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let release = Release::on(day("2027-03-10"));
        assert!(!is_out(release, day("2027-03-09")));
        assert!(is_out(release, day("2027-03-10")));
        let month = Release::within(day("2027-03-01"), DatePrecision::Month);
        assert!(!is_out(month, day("2027-03-31")));
        assert!(is_out(month, day("2027-04-01")));
        assert!(!is_out(Release::coming(), day("2027-04-01")));
    }
}
