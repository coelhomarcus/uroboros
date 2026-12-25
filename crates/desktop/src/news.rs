//! What the app found by itself and tells the user once: a wish on sale or out, an episode, a season
//! that goes on from another. `wish_news.rs` and `anime_news.rs` find it, and `views/notices.rs`
//! shows it.

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    format,
    toast::{Cover, Message},
    views::tiles::Opens,
};

/// After this, what was told is old news even if nobody saw it.
const LIFETIME: TimeDelta = TimeDelta::days(30);

/// That something was told, and whether the user has seen it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub at: DateTime<Utc>,
    pub is_new: bool,
}

impl Told {
    pub fn now(at: DateTime<Utc>) -> Self {
        Self { at, is_new: true }
    }

    pub fn is_old(&self, now: DateTime<Utc>) -> bool {
        now - self.at > LIFETIME
    }
}

/// Something to tell the user.
#[derive(Clone)]
pub struct News {
    /// What tells it from the others.
    pub key: String,
    pub title: String,
    pub what: What,
    pub told: Told,
    pub opens: Opens,
    pub cover: Cover,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Sale {
        percent: u8,
        price: String,
    },
    Launch {
        is_today: bool,
    },
    /// The last episode that aired of an anime being watched.
    Episode {
        number: u32,
    },
    /// The first one of an anime the user means to watch.
    Premiere,
    /// An anime that goes on from one the user watched, which is only announced or on air by now.
    Sequel {
        is_out: bool,
    },
}

/// Where the user follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    Wishes,
    Anime,
}

impl What {
    pub fn topic(&self) -> Topic {
        match self {
            Self::Sale { .. } | Self::Launch { .. } => Topic::Wishes,
            Self::Episode { .. } | Self::Premiere | Self::Sequel { .. } => Topic::Anime,
        }
    }

    /// What kind of news it is, over its name.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Sale { .. } => "Em promoção",
            Self::Launch { .. } => "Lançamento",
            Self::Episode { .. } => "Novo episódio",
            Self::Premiere => "Estreia",
            Self::Sequel { .. } => "Continuação",
        }
    }
}

impl News {
    /// As a line under its name says it.
    pub fn detail(&self) -> String {
        match &self.what {
            What::Sale { percent, price } => format!("-{percent}% · {price}"),
            What::Launch { is_today: true } => "Sai hoje".into(),
            What::Launch { is_today: false } => "Já saiu".into(),
            What::Episode { number } => format!("O episódio {number} já saiu"),
            What::Premiere => "O primeiro episódio já saiu".into(),
            What::Sequel { is_out: true } => "Já estreou".into(),
            What::Sequel { is_out: false } => "Foi anunciada".into(),
        }
    }
}

impl News {
    /// [`Self::detail`] where nothing else says what kind of news it is.
    pub fn line(&self) -> String {
        match self.what {
            What::Sequel { .. } => format!("{} · {}", self.what.label(), self.detail()),
            _ => self.detail(),
        }
    }
}

/// What a toast says of it, with the covers of the first few. In the app there is art to show, so the
/// name leads and what happened is a label over it. All of `news` are of one topic.
pub fn message(news: &[News]) -> Option<Message> {
    let covers = news.iter().map(|news| news.cover.clone());
    if let [one] = news {
        let message = Message::new(one.title.clone())
            .label(one.what.label())
            .detail(one.detail());
        return Some(message.covers(covers));
    }
    let (_, names) = headline(news)?;
    let (sales, launches) = (count(news, is_sale), count(news, is_launch));
    let (title, topic) = match (news.first()?.what.topic(), sales, launches) {
        (Topic::Anime, ..) => (anime_counted(news), "Animes"),
        (Topic::Wishes, sales, 0) => (format!("{sales} jogos em promoção"), "Lista de desejos"),
        (Topic::Wishes, 0, launches) => (format!("{launches} lançamentos"), "Lista de desejos"),
        (Topic::Wishes, ..) => (wishes_counted(sales, launches), "Lista de desejos"),
    };
    let message = Message::new(title).label(topic).detail(names);
    Some(message.covers(covers))
}

/// The headline of a notice of Windows, and what goes under it: the one thing that is new, or how many
/// are. All of `news` are of one topic.
pub fn headline(news: &[News]) -> Option<(String, String)> {
    if let [one] = news {
        let title = match one.what {
            What::Sale { .. } => format!("{} em promoção", one.title),
            What::Launch { is_today: true } => format!("{} sai hoje", one.title),
            What::Launch { is_today: false } => format!("{} já saiu", one.title),
            What::Episode { number } => format!("{}: episódio {number}", one.title),
            What::Premiere | What::Sequel { is_out: true } => format!("{} estreou", one.title),
            What::Sequel { is_out: false } => format!("{} foi anunciado", one.title),
        };
        let about = match &one.what {
            What::Sale { .. } => one.detail(),
            What::Launch { .. } => "Está na sua Lista de desejos.".into(),
            What::Episode { .. } => "O episódio já saiu.".into(),
            What::Premiere => "Está em Quero assistir.".into(),
            What::Sequel { .. } => "Continua um anime que você assistiu.".into(),
        };
        return Some((title, about));
    }
    let first = news.first()?;
    let (sales, launches) = (count(news, is_sale), count(news, is_launch));
    let title = match (first.what.topic(), sales, launches) {
        (Topic::Anime, ..) => format!("{} nos seus animes", anime_counted(news)),
        (Topic::Wishes, sales, 0) => format!("{sales} jogos desejados em promoção"),
        (Topic::Wishes, 0, launches) => format!("{launches} jogos desejados saíram"),
        (Topic::Wishes, ..) => format!("{} na Lista de desejos", wishes_counted(sales, launches)),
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

fn is_sale(what: &What) -> bool {
    matches!(what, What::Sale { .. })
}

fn is_launch(what: &What) -> bool {
    matches!(what, What::Launch { .. })
}

fn count(news: &[News], is_kind: fn(&What) -> bool) -> usize {
    news.iter().filter(|news| is_kind(&news.what)).count()
}

fn wishes_counted(sales: usize, launches: usize) -> String {
    format!(
        "{} e {}",
        format::count(launches, "lançamento", "lançamentos"),
        format::count(sales, "promoção", "promoções")
    )
}

fn anime_counted(news: &[News]) -> String {
    let episodes = count(news, |what| matches!(what, What::Episode { .. }));
    let premieres = count(news, |what| matches!(what, What::Premiere));
    let sequels = count(news, |what| matches!(what, What::Sequel { .. }));
    let counts: Vec<String> = [
        (episodes, "episódio novo", "episódios novos"),
        (premieres, "estreia", "estreias"),
        (sequels, "continuação", "continuações"),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| format::count(count, one, many))
    .collect();
    match counts.as_slice() {
        [rest @ .., last] if !rest.is_empty() => format!("{} e {last}", rest.join(", ")),
        _ => counts.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::Shape;

    fn news(title: &str, what: What) -> News {
        News {
            key: String::new(),
            title: title.into(),
            what,
            told: Told::now(DateTime::UNIX_EPOCH),
            opens: Opens::Game(1),
            cover: Cover {
                title: title.to_owned().into(),
                url: None,
                explicit: false,
                shape: Shape::Tall,
            },
        }
    }

    #[test]
    fn the_headline_names_one_and_counts_more() {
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

    #[test]
    fn the_news_of_the_anime_count_each_kind() {
        let episode = |title| news(title, What::Episode { number: 8 });
        let sequel = news("Frieren 3", What::Sequel { is_out: false });
        assert_eq!(headline(&[episode("Orb")]).unwrap().0, "Orb: episódio 8");
        assert_eq!(
            headline(&[episode("Orb"), episode("One Piece")]).unwrap().0,
            "2 episódios novos nos seus animes"
        );
        assert_eq!(
            headline(&[episode("Orb"), news("Dandadan", What::Premiere), sequel]).unwrap(),
            (
                "1 episódio novo, 1 estreia e 1 continuação nos seus animes".into(),
                "Orb, Dandadan e mais 1".into()
            )
        );
    }
}
