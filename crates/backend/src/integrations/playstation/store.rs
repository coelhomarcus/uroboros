//! The PlayStation Store: the wishlist, the pictures of a game, and what it costs and whether
//! PlayStation Plus has it.

use chrono::{DateTime, Utc};
use futures_util::future::join_all;
use reqwest::header;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use uroboros_shared::{
    AccountList, FoundOffer, OfferPrice, Platform, PlatformGame, PlayStationOffer, PlusTier,
    Screenshot, Showcase,
};

use super::{NAME, PlayStation};
use crate::{
    error::{Error, Result},
    integrations::fetch_json,
};

/// Store lookups running at the same time.
const STORE_REQUESTS: usize = 8;

// Queries of the PlayStation Store site. The store only answers queries it knows, by the hash of
// their text, so these must stay byte for byte as the site prints them: fields in alphabetical
// order, `__typename` everywhere and a newline at the end.
const WISHLIST_QUERY: &str = "query wcaRetrieveWishlist {
  storeWishlist {
    __typename
    id
  }
}
";
const MEDIA_FRAGMENTS: &str = "fragment ConceptMedia on Concept {
  __typename
  id
  media {
    __typename
    role
    type
    url
  }
  name
  personalizedMeta {
    __typename
    media {
      __typename
      role
      type
      url
    }
  }
}

fragment ProductMedia on Product {
  __typename
  id
  media {
    __typename
    role
    type
    url
  }
  name
  personalizedMeta {
    __typename
    media {
      __typename
      role
      type
      url
    }
  }
}

";
const PRODUCT_QUERY: &str = "query productRetrieveForMedia($productId: String!) {
  productRetrieve(productId: $productId) {
    __typename
    concept {
      __typename
      ...ConceptMedia
    }
    ...ProductMedia
  }
}
";
const CONCEPT_QUERY: &str = "query conceptRetrieveForMedia($conceptId: String!) {
  conceptRetrieve(conceptId: $conceptId) {
    __typename
    defaultProduct {
      __typename
      ...ProductMedia
    }
    ...ConceptMedia
  }
}
";

/// The hash the store site sends for `productRetrieveForCtasWithPrice`, the offers of a product as
/// its page shows them. Its text is not ours to rebuild, so the hash is kept as the site prints it.
const OFFERS_QUERY_HASH: &str = "911a43f47dbbf7b2f3d513d6237dedfd679e57af3f34787667a22ecad6a249cd";

/// The hash the store site sends for `getSearchResults`, its search box.
const SEARCH_QUERY_HASH: &str = "4df6284f982e57bec70f23c77e2c219dc792eb19af7fb3d3a81767aa3f1958aa";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchReply {
    universal_search: Option<SearchPage>,
}

#[derive(Deserialize)]
struct SearchPage {
    results: Option<Vec<SearchHit>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchHit {
    #[serde(rename = "__typename")]
    kind: Option<String>,
    id: Option<String>,
    name: Option<String>,
    store_display_classification: Option<String>,
}

/// The name of a product as a title: what the store adds for the consoles goes, as in
/// "ELDEN RING PS4 & PS5".
fn product_title(name: &str) -> String {
    let normalized = crate::matching::normalize(name);
    let mut words: Vec<&str> = normalized.split(' ').collect();
    while words
        .last()
        .is_some_and(|word| matches!(*word, "ps4" | "ps5" | "e" | "and"))
    {
        words.pop();
    }
    words.join(" ")
}

/// The product of the store a title stands for: one full game of that very title, and no more.
/// When in doubt, none, as metadata is matched.
fn pick_product(title: &str, hits: Vec<SearchHit>) -> Option<String> {
    let wanted = crate::matching::titles(title);
    let mut found: Vec<String> = (hits.into_iter())
        .filter(|hit| hit.kind.as_deref() == Some("Product"))
        .filter(|hit| hit.store_display_classification.as_deref() == Some("FULL_GAME"))
        .filter(|hit| {
            (hit.name.as_deref()).is_some_and(|name| wanted.contains(&product_title(name)))
        })
        .filter_map(|hit| hit.id)
        .collect();
    found.dedup();
    match found.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OffersReply {
    product_retrieve: Option<OffersProduct>,
}

#[derive(Deserialize)]
struct OffersProduct {
    webctas: Option<Vec<Cta>>,
}

/// One of the buttons of the page of a product, with the price it stands for.
#[derive(Deserialize)]
struct Cta {
    #[serde(rename = "type")]
    kind: Option<String>,
    price: Option<CtaPrice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CtaPrice {
    base_price: Option<String>,
    base_price_value: Option<i64>,
    discounted_price: Option<String>,
    discounted_value: Option<i64>,
    currency_code: Option<String>,
    /// Milliseconds since 1970, as text.
    end_time: Option<String>,
    #[serde(default)]
    service_branding: Option<Vec<String>>,
    #[serde(default)]
    is_tied_to_subscription: bool,
    tier_label: Option<String>,
}

impl CtaPrice {
    fn is_branded(&self, service: &str) -> bool {
        (self.service_branding.iter().flatten()).any(|brand| brand == service)
    }

    fn offer_price(&self) -> Option<OfferPrice> {
        let initial = self.base_price_value?;
        let current = self.discounted_value.unwrap_or(initial);
        let discount = match initial {
            0 => 0,
            _ if current >= initial => 0,
            _ => (100. - current as f64 * 100. / initial as f64).round() as u8,
        };
        Some(OfferPrice {
            currency: self.currency_code.clone()?,
            initial,
            current,
            discount_percent: discount,
            initial_formatted: self.base_price.clone().unwrap_or_default(),
            current_formatted: (self.discounted_price.clone())
                .or_else(|| self.base_price.clone())
                .unwrap_or_default(),
        })
    }
}

fn tier(label: Option<&str>) -> PlusTier {
    match label {
        Some("TIER_10") => PlusTier::Essential,
        Some("TIER_30") => PlusTier::Deluxe,
        _ => PlusTier::Extra,
    }
}

/// What the buttons of a product say: the price anyone pays, the one members pay, and whether a
/// tier of PlayStation Plus has it in its catalogue. Trials and other services, such as EA Play,
/// say nothing of these.
fn offer(product_id: String, ctas: Vec<Cta>) -> PlayStationOffer {
    let mut found = PlayStationOffer {
        product_id,
        price: None,
        plus_price: None,
        catalog: None,
        sale_ends: None,
    };
    for cta in ctas {
        let (Some(kind), Some(price)) = (cta.kind, cta.price) else {
            continue;
        };
        if kind.contains("TRIAL") {
            continue;
        }
        if kind.contains("CATALOG") || price.is_tied_to_subscription {
            let tier = match kind.contains("CLASSICS") {
                true => PlusTier::Deluxe,
                false => tier(price.tier_label.as_deref()),
            };
            // The lowest tier that has it is the one to name.
            found.catalog = Some(found.catalog.map_or(tier, |known| known.min(tier)));
        } else if price.is_branded("PS_PLUS") {
            found.plus_price = found.plus_price.or_else(|| price.offer_price());
        } else if !price.is_branded("EA_ACCESS")
            && !price.is_branded("UBISOFT_PLUS")
            && found.price.is_none()
        {
            found.price = price.offer_price();
            found.sale_ends = (price.end_time.as_deref())
                .and_then(|ms| ms.parse::<i64>().ok())
                .and_then(DateTime::<Utc>::from_timestamp_millis)
                .filter(|_| found.price.as_ref().is_some_and(|p| p.discount_percent > 0));
        }
    }
    // A members' price no lower than everyone's is no price of their own.
    if let (Some(plus), Some(price)) = (&found.plus_price, &found.price)
        && plus.current >= price.current
    {
        found.plus_price = None;
    }
    found
}

#[derive(Deserialize)]
struct StoreReply {
    #[serde(default)]
    data: Value,
    #[serde(default)]
    errors: Vec<StoreError>,
}

#[derive(Deserialize)]
struct StoreError {
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Wishlist {
    store_wishlist: Vec<WishlistItem>,
}

#[derive(Deserialize)]
struct WishlistItem {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProductReply {
    product_retrieve: StoreItem,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConceptReply {
    concept_retrieve: StoreItem,
}

#[derive(Deserialize)]
struct StoreItem {
    name: String,
    media: Option<Vec<Media>>,
}

#[derive(Deserialize)]
struct Media {
    role: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    url: Option<String>,
}

impl StoreItem {
    fn into_showcase(self) -> Showcase {
        let media = self.media.unwrap_or_default().into_iter();
        Showcase {
            screenshots: media
                .filter(|media| media.role.as_deref() == Some("SCREENSHOT"))
                .filter_map(|media| media.url)
                .map(|url| Screenshot {
                    thumb_url: url.clone(),
                    url,
                    explicit: false,
                })
                .collect(),
            ..Showcase::default()
        }
    }

    fn into_game(self, id: String) -> PlatformGame {
        let mut images: Vec<Media> = self
            .media
            .unwrap_or_default()
            .into_iter()
            .filter(|media| media.kind.as_deref() == Some("IMAGE"))
            .collect();
        // `MASTER` is the square art, the same shape as the one of played games.
        images.sort_by_key(|media| media.role.as_deref() != Some("MASTER"));
        PlatformGame {
            list: AccountList::Wishlist,
            image_url: images.into_iter().find_map(|media| media.url),
            ..PlatformGame::new(Platform::Playstation, id, self.name)
        }
    }
}

impl PlayStation {
    /// The pictures the store has of a wished game. It says nothing else about it.
    pub async fn showcase(&self, store_id: &str) -> Result<Showcase> {
        let credentials = self
            .credentials
            .as_ref()
            .ok_or(Error::NotConfigured(NAME))?;
        let token = self.sign_in(&credentials.npsso).await?;
        let item = self
            .store_item(store_id, &token, &credentials.locale)
            .await?;
        Ok(item.into_showcase())
    }

    /// The games of the wishlist, and the ids of the ones the store did not describe.
    pub(super) async fn wishlist(
        &self,
        token: &str,
        locale: &str,
    ) -> Result<(Vec<PlatformGame>, Vec<String>)> {
        let list: Wishlist = self
            .store_query(
                "wcaRetrieveWishlist",
                WISHLIST_QUERY,
                json!({}),
                token,
                locale,
            )
            .await?;
        let mut games = Vec::new();
        let mut unread = Vec::new();
        let mut failure = None;
        for chunk in list.store_wishlist.chunks(STORE_REQUESTS) {
            let lookups: Vec<_> = chunk
                .iter()
                .map(|item| self.store_item(&item.id, token, locale))
                .collect();
            for (item, found) in chunk.iter().zip(join_all(lookups).await) {
                match found {
                    Ok(found) => games.push(found.into_game(item.id.clone())),
                    // The store forgets products it no longer sells.
                    Err(error) => {
                        unread.push(item.id.clone());
                        failure = Some(error);
                    }
                }
            }
        }
        match failure {
            Some(error) if games.is_empty() => Err(error),
            _ => Ok((games, unread)),
        }
    }

    /// What each of `product_ids` costs and what PlayStation Plus gives of it. Numeric ids are
    /// concepts, games not for sale yet, and are left out, as are products the store no longer
    /// knows; when it knows none of them, that is the error.
    pub async fn offers(&self, product_ids: &[String]) -> Result<Vec<PlayStationOffer>> {
        let credentials = self
            .credentials
            .as_ref()
            .ok_or(Error::NotConfigured(NAME))?;
        let ids: Vec<&String> = (product_ids.iter())
            .filter(|id| !id.bytes().all(|b| b.is_ascii_digit()))
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let token = self.sign_in(&credentials.npsso).await?;
        self.signed_offers(&ids, &token, &credentials.locale).await
    }

    /// The offers of the store for games wished elsewhere, found by their titles. A title the
    /// store has no one full game for is left out.
    pub async fn find_offers(&self, titles: &[String]) -> Result<Vec<FoundOffer>> {
        let credentials = self
            .credentials
            .as_ref()
            .ok_or(Error::NotConfigured(NAME))?;
        if titles.is_empty() {
            return Ok(Vec::new());
        }
        let token = self.sign_in(&credentials.npsso).await?;
        let locale = credentials.locale.as_str();
        let (language, country) = locale.split_once('-').unwrap_or((locale, locale));
        let mut found: Vec<(String, String)> = Vec::new();
        let mut failure = None;
        for chunk in titles.chunks(STORE_REQUESTS) {
            let searches = chunk.iter().map(|title| {
                self.store_operation::<SearchReply>(
                    "getSearchResults",
                    SEARCH_QUERY_HASH,
                    json!({ "countryCode": country.to_uppercase(), "languageCode": language,
                            "nextCursor": "", "pageOffset": 0, "pageSize": 10,
                            "searchTerm": title }),
                    &token,
                    locale,
                )
            });
            for (title, reply) in chunk.iter().zip(join_all(searches).await) {
                match reply {
                    Ok(reply) => {
                        let hits = (reply.universal_search)
                            .and_then(|page| page.results)
                            .unwrap_or_default();
                        if let Some(id) = pick_product(title, hits) {
                            found.push((title.clone(), id));
                        }
                    }
                    Err(error) => failure = Some(error),
                }
            }
        }
        if let Some(error) = failure.filter(|_| found.is_empty()) {
            return Err(error);
        }
        let ids: Vec<&String> = found.iter().map(|(_, id)| id).collect();
        let offers = self.signed_offers(&ids, &token, locale).await?;
        Ok((found.into_iter())
            .filter_map(|(title, id)| {
                let offer = offers.iter().find(|offer| offer.product_id == id)?.clone();
                Some(FoundOffer { title, offer })
            })
            .collect())
    }

    async fn signed_offers(
        &self,
        ids: &[&String],
        token: &str,
        locale: &str,
    ) -> Result<Vec<PlayStationOffer>> {
        let mut offers = Vec::new();
        let mut failure = None;
        for chunk in ids.chunks(STORE_REQUESTS) {
            let lookups = chunk.iter().map(|id| {
                self.store_operation::<OffersReply>(
                    "productRetrieveForCtasWithPrice",
                    OFFERS_QUERY_HASH,
                    json!({ "productId": id }),
                    token,
                    locale,
                )
            });
            for (id, reply) in chunk.iter().zip(join_all(lookups).await) {
                match reply {
                    Ok(reply) => {
                        let ctas = (reply.product_retrieve)
                            .and_then(|product| product.webctas)
                            .unwrap_or_default();
                        offers.push(offer((*id).clone(), ctas));
                    }
                    Err(error) => failure = Some(error),
                }
            }
        }
        match failure {
            Some(error) if offers.is_empty() => Err(error),
            _ => Ok(offers),
        }
    }

    /// The wishlist mixes products, such as `UP9000-PPSA08338_00-ABC`, with numeric concepts,
    /// which are games not for sale yet.
    async fn store_item(&self, id: &str, token: &str, locale: &str) -> Result<StoreItem> {
        if id.bytes().all(|b| b.is_ascii_digit()) {
            let reply: ConceptReply = self
                .store_query(
                    "conceptRetrieveForMedia",
                    &format!("{MEDIA_FRAGMENTS}{CONCEPT_QUERY}"),
                    json!({ "conceptId": id }),
                    token,
                    locale,
                )
                .await?;
            Ok(reply.concept_retrieve)
        } else {
            let reply: ProductReply = self
                .store_query(
                    "productRetrieveForMedia",
                    &format!("{MEDIA_FRAGMENTS}{PRODUCT_QUERY}"),
                    json!({ "productId": id }),
                    token,
                    locale,
                )
                .await?;
            Ok(reply.product_retrieve)
        }
    }

    async fn store_query<T: DeserializeOwned>(
        &self,
        operation: &str,
        query: &str,
        variables: Value,
        token: &str,
        locale: &str,
    ) -> Result<T> {
        self.store_operation(operation, &query_hash(query), variables, token, locale)
            .await
    }

    /// A query the store knows by `hash`.
    async fn store_operation<T: DeserializeOwned>(
        &self,
        operation: &str,
        hash: &str,
        variables: Value,
        token: &str,
        locale: &str,
    ) -> Result<T> {
        let extensions = json!({
            "persistedQuery": { "version": 1, "sha256Hash": hash }
        });
        let reply: StoreReply = fetch_json(
            NAME,
            self.http
                .get(format!("{}/op", self.store))
                .query(&[
                    ("operationName", operation),
                    ("variables", &variables.to_string()),
                    ("extensions", &extensions.to_string()),
                ])
                // The store refuses requests a plain browser form could make.
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-psn-store-locale-override", locale)
                .bearer_auth(token),
        )
        .await?;
        // A refused field comes back as `null` next to the error that explains it.
        serde_json::from_value(reply.data).map_err(|_| {
            let reason = reply.errors.into_iter().next().map(|error| error.message);
            let reason = reason.unwrap_or_else(|| "unexpected reply".into());
            Error::upstream(NAME, format!("store: {reason}"))
        })
    }
}

fn query_hash(query: &str) -> String {
    let digest = Sha256::digest(query.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store confirmed it knows this hash. An edit to the query text would break it.
    #[test]
    fn hashes_queries_like_the_store_site() {
        assert_eq!(
            query_hash(WISHLIST_QUERY),
            "d1100cceb7df0c4699cbcdb83a35003e06729e6578a526d51f694d24e923e6f7"
        );
    }

    fn ctas(value: Value) -> Vec<Cta> {
        serde_json::from_value(value).unwrap()
    }

    /// As the store answered for Detroit: Become Human, in the Extra catalogue and on sale.
    #[test]
    fn reads_the_catalogue_and_the_sale_of_a_product() {
        let found = offer(
            "UP9000-CUSA08344_00-DETROIT000000001".into(),
            ctas(json!([
                { "type": "UPSELL_PS_PLUS_GAME_CATALOG", "price": {
                    "basePrice": "R$71,50", "basePriceValue": 7150, "discountedPrice": "Incluído",
                    "discountedValue": 0, "currencyCode": "BRL", "isTiedToSubscription": true,
                    "serviceBranding": ["PS_PLUS"], "tierLabel": "TIER_20" } },
                { "type": "ADD_TO_CART", "price": {
                    "basePrice": "R$71,50", "basePriceValue": 7150, "discountedPrice": "R$35,75",
                    "discountedValue": 3575, "currencyCode": "BRL", "endTime": "1797926340000",
                    "isTiedToSubscription": false, "serviceBranding": ["NONE"] } }
            ])),
        );
        assert_eq!(found.catalog, Some(PlusTier::Extra));
        let price = found.price.unwrap();
        assert_eq!(
            (price.initial, price.current, price.discount_percent),
            (7150, 3575, 50)
        );
        assert_eq!(price.current_formatted, "R$35,75");
        assert_eq!(
            found.sale_ends.unwrap().timestamp_millis(),
            1_797_926_340_000
        );
        assert!(found.plus_price.is_none());
    }

    #[test]
    fn tells_a_members_price_from_a_trial_or_another_service() {
        let found = offer(
            "P".into(),
            ctas(json!([
                { "type": "UPSELL_PS_PLUS_GAME_TRIAL", "price": {
                    "basePriceValue": 100, "currencyCode": "BRL", "tierLabel": "TIER_30",
                    "isTiedToSubscription": true, "serviceBranding": ["PS_PLUS"] } },
                { "type": "UPSELL_EA_ACCESS_DISCOUNT", "price": {
                    "basePriceValue": 20000, "discountedValue": 2000, "currencyCode": "BRL",
                    "serviceBranding": ["EA_ACCESS"] } },
                { "type": "UPSELL_PS_PLUS_DISCOUNT", "price": {
                    "basePrice": "R$200,00", "basePriceValue": 20000, "discountedPrice": "R$120,00",
                    "discountedValue": 12000, "currencyCode": "BRL", "serviceBranding": ["PS_PLUS"] } },
                { "type": "ADD_TO_CART", "price": {
                    "basePrice": "R$200,00", "basePriceValue": 20000, "discountedPrice": "R$200,00",
                    "discountedValue": 20000, "currencyCode": "BRL", "endTime": "1797926340000",
                    "serviceBranding": ["NONE"] } }
            ])),
        );
        assert_eq!(found.catalog, None);
        assert_eq!(
            found.plus_price.map(|p| (p.current, p.discount_percent)),
            Some((12000, 40))
        );
        let price = found.price.unwrap();
        assert_eq!((price.current, price.discount_percent), (20000, 0));
        // Without a discount, the end of a sale means nothing.
        assert!(found.sale_ends.is_none());
    }

    #[test]
    fn picks_the_one_full_game_of_that_title() {
        let hits = |list: Value| -> Vec<SearchHit> { serde_json::from_value(list).unwrap() };
        let elden = json!([
            { "__typename": "Product", "id": "BUNDLE", "storeDisplayClassification": "GAME_BUNDLE",
              "name": "ELDEN RING Shadow of the Erdtree Edition PS4 & PS5" },
            { "__typename": "Product", "id": "GAME", "storeDisplayClassification": "FULL_GAME",
              "name": "ELDEN RING PS4 & PS5" },
            { "__typename": "Product", "id": "NIGHTREIGN", "storeDisplayClassification": "FULL_GAME",
              "name": "ELDEN RING NIGHTREIGN PS4 e PS5" }
        ]);
        assert_eq!(
            pick_product("Elden Ring", hits(elden.clone())),
            Some("GAME".into())
        );
        // A title the store only sells as something else, or twice, is no match.
        assert_eq!(pick_product("Shadow of the Erdtree", hits(elden)), None);
        let twice = json!([
            { "__typename": "Product", "id": "A", "storeDisplayClassification": "FULL_GAME",
              "name": "Hades" },
            { "__typename": "Product", "id": "B", "storeDisplayClassification": "FULL_GAME",
              "name": "Hades PS5" }
        ]);
        assert_eq!(pick_product("Hades", hits(twice)), None);
    }
}
