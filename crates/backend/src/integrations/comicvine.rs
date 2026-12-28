//! Comic Vine, the largest catalogue of comics, by its API. <https://comicvine.gamespot.com/api/>
//!
//! It takes a key of the user, who may ask it 200 things of each kind an hour. What the app keeps as
//! a comic is what Comic Vine calls a volume: a whole series, such as "Absolute Batman", or a book.

use chrono::{NaiveDate, TimeDelta, Utc};
use reqwest::Client;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use uroboros_shared::ComicResult;

use super::{anilist, fetch_known};
use crate::{
    error::{Error, Result},
    matching,
};

const NAME: &str = "Comic Vine";
/// What a volume and an issue are in an address, before their id.
const VOLUME: &str = "4050";
const ISSUE: &str = "4000";
const VOLUME_FIELDS: &str = "id,name,start_year,publisher,count_of_issues,image,deck,description";
const WHOLE_VOLUME_FIELDS: &str = "id,name,start_year,publisher,count_of_issues,image,deck,\
                                   description,first_issue,last_issue";
/// Covers of issues to choose from, the most Comic Vine gives at once.
const COVERS: &str = "100";
/// A series whose last issue is no older than this still goes on: most come out every month or two,
/// and Comic Vine does not say which ones ended.
const STILL_GOING: TimeDelta = TimeDelta::days(120);
/// Who is named as having made a comic, of the many who worked on an issue.
const AUTHORS: usize = 3;

pub struct ComicVine {
    http: Client,
    api: String,
    key: Option<String>,
}

/// Every answer comes in one, a failure too.
#[derive(Deserialize)]
struct Envelope {
    status_code: i32,
    #[serde(default)]
    error: String,
    #[serde(default)]
    results: Value,
}

#[derive(Deserialize)]
struct Volume {
    id: i64,
    name: Option<String>,
    /// Text, for it is typed by hand: "2024", now and then with something else.
    start_year: Option<Value>,
    publisher: Option<Named>,
    count_of_issues: Option<u32>,
    image: Option<Image>,
    deck: Option<String>,
    description: Option<String>,
    first_issue: Option<Reference>,
    last_issue: Option<Reference>,
}

#[derive(Deserialize)]
struct Named {
    name: Option<String>,
}

#[derive(Deserialize)]
struct Reference {
    id: i64,
}

#[derive(Default, Deserialize)]
struct Issue {
    image: Option<Image>,
    /// What is printed on the cover, about two months after it was sold.
    cover_date: Option<NaiveDate>,
    /// When it was sold.
    store_date: Option<NaiveDate>,
    #[serde(default)]
    person_credits: Vec<Person>,
}

#[derive(Deserialize)]
struct Person {
    name: Option<String>,
    /// All they did, such as "penciler, inker, cover".
    #[serde(default)]
    role: String,
}

#[derive(Deserialize)]
struct Image {
    super_url: Option<String>,
    original_url: Option<String>,
    medium_url: Option<String>,
}

impl Image {
    fn url(self) -> Option<String> {
        [self.super_url, self.original_url, self.medium_url]
            .into_iter()
            .flatten()
            // The picture Comic Vine shows for what has none.
            .find(|url| !url.contains("-blank."))
    }
}

impl ComicVine {
    pub fn new(http: Client, api: String, key: Option<String>) -> Self {
        Self { http, api, key }
    }

    pub fn is_configured(&self) -> bool {
        self.key.is_some()
    }

    /// Series and books that may be the one searched for. Comic Vine puts what only shares a word
    /// among the first, so those that say all of it come before.
    pub async fn search(&self, query: &str) -> Result<Vec<ComicResult>> {
        let params = [
            ("resources", "volume"),
            ("query", query),
            ("limit", "50"),
            ("field_list", VOLUME_FIELDS),
        ];
        let found: Vec<Volume> = self.get("search", &params).await?.unwrap_or_default();
        let mut comics: Vec<ComicResult> = found.into_iter().map(Volume::into_comic).collect();
        let wanted = matching::normalize(query);
        comics.sort_by_key(|comic| {
            let title = matching::normalize(&comic.title);
            match title {
                _ if title == wanted => 0,
                _ if title.starts_with(&wanted) => 1,
                _ if title.contains(&wanted) => 2,
                _ => 3,
            }
        });
        Ok(comics)
    }

    /// One comic by its id. `None` when Comic Vine has none of that id. Who made it and when it came
    /// out are said by its first issue, and whether it goes on by its last: without them, the rest is
    /// still worth having.
    pub async fn comic(&self, id: i64) -> Result<Option<ComicResult>> {
        let params = [("field_list", WHOLE_VOLUME_FIELDS)];
        let volume: Option<Volume> = self.get(&format!("volume/{VOLUME}-{id}"), &params).await?;
        let Some(volume) = volume else {
            return Ok(None);
        };
        let first_id = volume.first_issue.as_ref().map(|issue| issue.id);
        let last_id = volume.last_issue.as_ref().map(|issue| issue.id);
        // A book is its own first and last.
        let (first, last) = tokio::join!(
            self.issue(first_id),
            self.issue(last_id.filter(|_| last_id != first_id)),
        );
        let mut comic = volume.into_comic();
        let newest = last.as_ref().or(first.as_ref());
        comic.is_ongoing = newest
            .and_then(Issue::latest_date)
            .is_some_and(|date| Utc::now().date_naive() - date < STILL_GOING);
        if let Some(first) = first {
            comic.published_on = first.store_date.or(first.cover_date);
            comic.authors = first.authors();
        }
        Ok(Some(comic))
    }

    /// The covers of a comic: its own, then that of each of its issues, in the order they came out.
    pub async fn covers(&self, id: i64) -> Result<Vec<String>> {
        let own = [("field_list", "id,image")];
        let path = format!("volume/{VOLUME}-{id}");
        let filter = format!("volume:{id}");
        let issues = [
            ("filter", filter.as_str()),
            ("sort", "cover_date:asc"),
            ("limit", COVERS),
            ("field_list", "image"),
        ];
        let (own, issues) = tokio::try_join!(
            self.get::<Volume>(&path, &own),
            self.get::<Vec<Issue>>("issues", &issues),
        )?;
        let mut covers: Vec<String> = Vec::new();
        let images = (own.and_then(|volume| volume.image).into_iter())
            .chain((issues.unwrap_or_default().into_iter()).filter_map(|issue| issue.image));
        for url in images.filter_map(Image::url) {
            if !covers.contains(&url) {
                covers.push(url);
            }
        }
        Ok(covers)
    }

    /// An issue, or `None` when it cannot be read: what it says only completes a comic.
    async fn issue(&self, id: Option<i64>) -> Option<Issue> {
        let params = [("field_list", "cover_date,store_date,person_credits")];
        let path = format!("issue/{ISSUE}-{}", id?);
        self.get(&path, &params)
            .await
            .inspect_err(|error| tracing::warn!(%error, "no issue from Comic Vine"))
            .ok()
            .flatten()
    }

    /// Asks for `path`. `None` when Comic Vine does not know it.
    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<T>> {
        let key = self.key.as_deref().ok_or(Error::NotConfigured(NAME))?;
        let request = (self.http.get(format!("{}/{path}/", self.api)))
            .query(&[("api_key", key), ("format", "json")])
            .query(params);
        let Some(envelope): Option<Envelope> = fetch_known(NAME, request).await? else {
            return Ok(None);
        };
        match envelope.status_code {
            1 => serde_json::from_value(envelope.results)
                .map(Some)
                .map_err(|error| Error::upstream(NAME, error.to_string())),
            101 => Ok(None),
            107 => Err(Error::upstream(
                NAME,
                "asked too much, try again in an hour",
            )),
            _ => Err(Error::upstream(NAME, envelope.error)),
        }
    }
}

impl Volume {
    fn into_comic(self) -> ComicResult {
        let summary = self.description.as_deref().map(synopsis);
        ComicResult {
            comicvine_id: self.id,
            title: self.name.unwrap_or_default(),
            issues: self.count_of_issues.filter(|count| *count > 0),
            is_ongoing: false,
            start_year: self.start_year.as_ref().and_then(year),
            published_on: None,
            publisher: self.publisher.and_then(|publisher| publisher.name),
            authors: None,
            summary: summary
                .filter(|text| !text.is_empty())
                .or(self.deck.filter(|deck| !deck.trim().is_empty())),
            cover_url: self.image.and_then(Image::url),
        }
    }
}

impl Issue {
    fn latest_date(&self) -> Option<NaiveDate> {
        self.store_date.max(self.cover_date)
    }

    /// Who wrote it, then who drew it.
    fn authors(&self) -> Option<String> {
        let who = |roles: &[&str]| {
            let does = |person: &&Person| {
                (person.role.split(','))
                    .map(|role| role.trim().to_lowercase())
                    .any(|role| roles.contains(&role.as_str()))
            };
            (self.person_credits.iter())
                .filter(does)
                .filter_map(|person| person.name.as_deref())
                .collect::<Vec<_>>()
        };
        let mut authors: Vec<&str> = Vec::new();
        let made = who(&["writer"])
            .into_iter()
            .chain(who(&["artist", "penciler", "penciller"]));
        for name in made {
            if !authors.contains(&name) {
                authors.push(name);
            }
        }
        authors.truncate(AUTHORS);
        (!authors.is_empty()).then(|| authors.join(", "))
    }
}

/// The first four digits in a row of what was typed as a year.
fn year(typed: &Value) -> Option<i32> {
    let text = match typed {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    text.split(|c: char| !c.is_ascii_digit())
        .find(|digits| digits.len() == 4)?
        .parse()
        .ok()
}

/// What a comic is about, without what follows it on its page: lists of collected editions, notes
/// and tables, each under a heading of its own.
fn synopsis(description: &str) -> String {
    let about = ["<h1", "<h2", "<h3", "<h4", "<table", "<figure"]
        .iter()
        .filter_map(|tag| description.find(tag))
        .min()
        .map_or(description, |end| &description[..end]);
    // Some start with a heading: then everything is under one.
    let about = match anilist::plain(about).is_empty() {
        true => description,
        false => about,
    };
    let mut lines = about.replace("</p>", "\n\n").replace("</li>", "\n");
    for heading in ["</h1>", "</h2>", "</h3>", "</h4>"] {
        lines = lines.replace(heading, "\n");
    }
    anilist::plain(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synopsis_leaves_out_what_follows_it() {
        assert_eq!(
            synopsis(
                "<p><em>Without</em> the mansion &amp; <a href=\"/x\">the money</a>.</p><p>He is \
                 back.</p><h4>Collected Editions</h4><ul><li>The Zoo</li></ul>"
            ),
            "Without the mansion & the money.\n\nHe is back."
        );
        assert_eq!(synopsis("<h2>Plot</h2><p>A town.</p>"), "Plot\nA town.");
        assert_eq!(synopsis(""), "");
    }

    #[test]
    fn a_year_is_read_from_what_was_typed() {
        for (typed, expected) in [
            (Value::from("2024"), Some(2024)),
            (Value::from("2019?"), Some(2019)),
            (Value::from(1987), Some(1987)),
            (Value::from("unknown"), None),
            (Value::Null, None),
        ] {
            assert_eq!(year(&typed), expected, "{typed}");
        }
    }

    #[test]
    fn those_who_wrote_come_before_those_who_drew() {
        let person = |name: &str, role: &str| Person {
            name: Some(name.into()),
            role: role.into(),
        };
        let issue = Issue {
            person_credits: vec![
                person("Frank Martin", "colorist"),
                person("Nick Dragotta", "penciler, inker, cover"),
                person("Scott Snyder", "writer"),
            ],
            ..Issue::default()
        };
        assert_eq!(
            issue.authors().as_deref(),
            Some("Scott Snyder, Nick Dragotta")
        );
        assert_eq!(Issue::default().authors(), None);
    }
}
