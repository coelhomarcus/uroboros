//! What is new among the wishes: one that went on sale, or came out. What each was like when last
//! seen is kept in a file, so that a sale is told once, even one that began with the app closed.
//! What the app sees for the first time is only noted: the user knows what they have just wished for.

use std::{collections::BTreeMap, fs, path::PathBuf};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uroboros_shared::{DatePrecision, Platform, Release, StorePrice};

use crate::{
    config, format,
    state::AppState,
    toast::{Cover, Message},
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
    /// Not dismissed by the user yet.
    is_new: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Launch {
    is_out: bool,
    is_new: bool,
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

/// Something to tell the user.
#[derive(Clone)]
pub struct News {
    /// What dismisses it.
    pub key: String,
    pub title: String,
    pub what: What,
    pub opens: Opens,
    pub cover: Cover,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Sale { percent: u8, price: String },
    Launch { is_today: bool },
}

impl News {
    /// As a line under its name says it.
    pub fn detail(&self) -> String {
        match &self.what {
            What::Sale { percent, price } => format!("-{percent}% · {price}"),
            What::Launch { is_today: true } => "Sai hoje".into(),
            What::Launch { is_today: false } => "Já saiu".into(),
        }
    }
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
        let fresh = self.note(&looks);
        if is_quiet {
            self.dismiss_all();
            return Vec::new();
        }
        fresh
    }

    fn note(&mut self, looks: &[Look]) -> Vec<String> {
        let mut fresh = Vec::new();
        for look in looks {
            for (key, percent) in &look.products {
                let Some(percent) = *percent else { continue };
                let sale = self.sales.entry(key.clone()).or_insert(Sale {
                    percent,
                    is_new: false,
                });
                if percent > sale.percent {
                    sale.is_new = true;
                    fresh.push(key.clone());
                }
                sale.is_new &= percent > 0;
                sale.percent = percent;
            }
            if let Some(is_out) = look.is_out {
                let launch = (self.launches.entry(look.key.clone())).or_insert(Launch {
                    is_out,
                    is_new: false,
                });
                if is_out && !launch.is_out {
                    launch.is_new = true;
                    fresh.push(look.key.clone());
                }
                // One put off again.
                launch.is_new &= is_out;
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

    /// Everything not dismissed yet, the launches first and then the largest discounts.
    pub fn list(&self, state: &AppState) -> Vec<News> {
        let has_any = self.sales.values().any(|sale| sale.is_new)
            || self.launches.values().any(|launch| launch.is_new);
        if !has_any {
            return Vec::new();
        }
        let today = today();
        let mut news = Vec::new();
        for wish in wishes(&state.library) {
            let told = |key: String, what: What| News {
                key,
                title: wish.title().to_owned(),
                what,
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
                && self.launches.get(&key).is_some_and(|l| l.is_new)
            {
                let is_today = release.date == Some(today);
                news.push(told(key, What::Launch { is_today }));
            }
            // The first store it is on sale in: the others would say its name again.
            let sale = (products(&wish, state).into_iter())
                .filter(|(key, _)| self.sales.get(key).is_some_and(|sale| sale.is_new))
                .find_map(|(key, price)| Some((key, price?)));
            if let Some((key, price)) = sale {
                let what = What::Sale {
                    percent: price.discount_percent,
                    price: format::money(price.current, &price.currency),
                };
                news.push(told(key, what));
            }
        }
        news.sort_by_key(|news| match news.what {
            What::Launch { .. } => (0, 0),
            What::Sale { percent, .. } => (1, 100 - percent.min(100)),
        });
        news
    }

    pub fn dismiss(&mut self, key: &str) {
        if let Some(sale) = self.sales.get_mut(key) {
            sale.is_new = false;
        }
        if let Some(launch) = self.launches.get_mut(key) {
            launch.is_new = false;
        }
    }

    pub fn dismiss_all(&mut self) {
        self.sales.values_mut().for_each(|sale| sale.is_new = false);
        (self.launches.values_mut()).for_each(|launch| launch.is_new = false);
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

/// What a toast says of it, with the covers of the first few. In the app there is art to show, so the
/// name leads and what happened is a label over it.
pub fn message(news: &[News]) -> Option<Message> {
    let covers = news.iter().map(|news| news.cover.clone());
    if let [one] = news {
        let (label, detail) = match &one.what {
            What::Sale { .. } => ("Em promoção", one.detail()),
            What::Launch { .. } => ("Lançamento", one.detail()),
        };
        let message = Message::new(one.title.clone()).label(label).detail(detail);
        return Some(message.covers(covers));
    }
    let (_, names) = headline(news)?;
    let sales = (news.iter())
        .filter(|news| matches!(news.what, What::Sale { .. }))
        .count();
    let launches = news.len() - sales;
    let title = match (sales, launches) {
        (sales, 0) => format!("{sales} jogos em promoção"),
        (0, launches) => format!("{launches} lançamentos"),
        (sales, launches) => format!(
            "{} e {}",
            format::count(launches, "lançamento", "lançamentos"),
            format::count(sales, "promoção", "promoções")
        ),
    };
    let message = Message::new(title).label("Lista de desejos").detail(names);
    Some(message.covers(covers))
}

/// The headline of a notice of Windows, and what goes under it: the one thing that is new, or how many are.
pub fn headline(news: &[News]) -> Option<(String, String)> {
    if let [one] = news {
        let title = match one.what {
            What::Sale { .. } => format!("{} em promoção", one.title),
            What::Launch { is_today: true } => format!("{} sai hoje", one.title),
            What::Launch { is_today: false } => format!("{} já saiu", one.title),
        };
        let about = match &one.what {
            What::Sale { .. } => one.detail(),
            What::Launch { .. } => "Está na sua Lista de desejos.".into(),
        };
        return Some((title, about));
    }
    let first = news.first()?;
    let sales = (news.iter())
        .filter(|news| matches!(news.what, What::Sale { .. }))
        .count();
    let title = match (sales, news.len() - sales) {
        (sales, 0) => format!("{sales} jogos desejados em promoção"),
        (0, launches) => format!("{launches} jogos desejados saíram"),
        (sales, launches) => format!(
            "{} e {} na Lista de desejos",
            format::count(launches, "lançamento", "lançamentos"),
            format::count(sales, "promoção", "promoções")
        ),
    };
    let about = match news {
        [_, second] => format!("{} e {}", first.title, second.title),
        [_, second, ..] => format!(
            "{}, {} e mais {}",
            first.title,
            second.title,
            news.len() - 2
        ),
        _ => String::new(),
    };
    Some((title, about))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(news.note(&[look("a", Some(30), None)]).is_empty());
        assert!(news.note(&[look("a", Some(30), None)]).is_empty());
        assert_eq!(news.note(&[look("a", Some(50), None)]), ["steam:a"]);
        assert!(news.sales["steam:a"].is_new);
        news.dismiss("steam:a");
        // The same sale, or a smaller one after it, says nothing.
        assert!(news.note(&[look("a", Some(50), None)]).is_empty());
        assert!(news.note(&[look("a", Some(20), None)]).is_empty());
        assert!(!news.sales["steam:a"].is_new);
        // Over, then another.
        assert!(news.note(&[look("a", Some(0), None)]).is_empty());
        assert_eq!(news.note(&[look("a", Some(10), None)]), ["steam:a"]);
        // One nobody saw before it ended is not told anymore.
        news.note(&[look("a", Some(0), None)]);
        assert!(!news.sales["steam:a"].is_new);
    }

    #[test]
    fn a_price_that_did_not_come_changes_nothing() {
        let mut news = WishNews::default();
        news.note(&[look("a", Some(0), None)]);
        assert!(news.note(&[look("a", None, None)]).is_empty());
        assert_eq!(news.note(&[look("a", Some(40), None)]), ["steam:a"]);
        assert!(news.note(&[look("a", None, None)]).is_empty());
        assert!(news.sales["steam:a"].is_new);
    }

    #[test]
    fn a_launch_is_told_when_the_game_was_awaited() {
        let mut news = WishNews::default();
        assert!(news.note(&[look("old", None, Some(true))]).is_empty());
        news.note(&[look("new", None, Some(false))]);
        assert_eq!(news.note(&[look("new", None, Some(true))]), ["new"]);
        // Put off at the last moment, and no longer wished for.
        news.note(&[look("new", None, Some(false))]);
        assert!(!news.launches["new"].is_new);
        news.note(&[]);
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

    #[test]
    fn the_headline_names_one_and_counts_more() {
        let news = |title: &str, what: What| News {
            key: String::new(),
            title: title.into(),
            what,
            opens: Opens::Game(1),
            cover: Cover {
                title: title.to_owned().into(),
                url: None,
                explicit: false,
                shape: Shape::Tall,
            },
        };
        let sale = |title| {
            news(
                title,
                What::Sale {
                    percent: 40,
                    price: "R$ 50,00".into(),
                },
            )
        };
        let launch = news("Silksong", What::Launch { is_today: true });
        let told = |list: &[News]| headline(list).unwrap();
        assert_eq!(
            told(&[sale("Hades II")]),
            ("Hades II em promoção".into(), "-40% · R$ 50,00".into())
        );
        assert_eq!(told(std::slice::from_ref(&launch)).0, "Silksong sai hoje");
        assert_eq!(
            told(&[launch, sale("Hades II"), sale("Celeste")]),
            (
                "1 lançamento e 2 promoções na Lista de desejos".into(),
                "Silksong, Hades II e mais 1".into()
            )
        );
        assert!(headline(&[]).is_none());
    }
}
