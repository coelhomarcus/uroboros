//! Kitsu, by its public API: more covers of anime and manga, and the banners MyAnimeList does not
//! have. It takes no key. An anime or a manga is found by its id on MyAnimeList or on AniList, never
//! by its title, which could name another.

use reqwest::Client;
use serde::Deserialize;
use uroboros_shared::MediaKind;

use super::fetch_json;
use crate::error::Result;

const NAME: &str = "Kitsu";
/// What JSON:API asks a client to accept.
const JSON_API: &str = "application/vnd.api+json";

pub struct Kitsu {
    http: Client,
    api: String,
}

/// What Kitsu shows an anime or a manga with.
#[derive(Debug, Default, PartialEq)]
pub struct KitsuArt {
    pub poster: Option<String>,
    pub banner: Option<String>,
}

#[derive(Deserialize)]
struct Mappings {
    #[serde(default)]
    included: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    attributes: Attributes,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attributes {
    poster_image: Option<Image>,
    cover_image: Option<Image>,
}

#[derive(Deserialize)]
struct Image {
    large: Option<String>,
    original: Option<String>,
}

impl Image {
    fn url(self) -> Option<String> {
        self.large.or(self.original)
    }
}

impl Kitsu {
    pub fn new(http: Client, api: String) -> Self {
        Self { http, api }
    }

    /// The poster and the banner of the anime or the manga of these ids, by MyAnimeList's first.
    /// `None` when Kitsu knows neither.
    pub async fn art(
        &self,
        kind: MediaKind,
        mal_id: Option<i64>,
        anilist_id: Option<i64>,
    ) -> Result<Option<KitsuArt>> {
        for (site, id) in [("myanimelist", mal_id), ("anilist", anilist_id)] {
            let Some(id) = id else { continue };
            let site = format!("{site}/{}", kind.as_str());
            let request = (self.http.get(format!("{}/mappings", self.api)))
                .header("Accept", JSON_API)
                .query(&[
                    ("filter[externalSite]", site.as_str()),
                    ("filter[externalId]", &id.to_string()),
                    ("include", "item"),
                ]);
            let mappings: Mappings = fetch_json(NAME, request).await?;
            if let Some(item) = mappings.included.into_iter().next() {
                let attributes = item.attributes;
                return Ok(Some(KitsuArt {
                    poster: attributes.poster_image.and_then(Image::url),
                    banner: attributes.cover_image.and_then(Image::url),
                }));
            }
        }
        Ok(None)
    }
}
