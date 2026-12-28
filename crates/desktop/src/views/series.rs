//! The series, of what the screens they share with the anime, the manga, the comics and the films show
//! ([`super::media`]). Each is one with all its seasons, as TMDB counts it. Every one is added by hand;
//! the site only describes them.

use chrono::{DateTime, Datelike as _, NaiveDate, Utc};
use gpui_kit::assets::IconName;
use gpui_kit::{App, Window};
use uroboros_shared::{
    GalleryOwner, Library, MediaKind, MediaSource, Series, SeriesInput, SeriesResult, SeriesStatus,
    SeriesWatchEntry, SeriesWatchInput,
};

use super::media::{self, Media, Record, Seen, Sorts, Text};
use crate::{
    api::{Api, ApiError, ApiResult, OnSites},
    edit::Edit,
    format,
    nav::{Group, MediaShelf, Route},
    state::{AppState, remove_series},
};

media::input!(SeriesInput, SeriesStatus, Watching, progress, |data| {
    title_romaji: None,
    // The original title: that is what is under the one it goes by.
    title_native: data.title_original.as_ref(),
    genres: &data.genres,
    anilist_id: None,
    mal_id: None,
    comicvine_id: None,
    tmdb_id: data.tmdb_id,
});

static TEXT: Text = Text {
    name: "Série",
    done: "Assistida",
    search: "Buscar nas séries",
    name_it: "Nome da série",
    finds: "Uma série é uma só, com todas as temporadas dela.",
    no_catalogue: "Procure uma série, como Breaking Bad, e diga onde está para você.",
    how_done: "Uma série entra aqui quando você marca como assistida.",
    never_done: "Você ainda não marcou como assistida.",
    done_again: "Assistiu de novo",
    begin_again: "Assistir novamente",
    records: ("registro", "registros"),
    thoughts: "O que achou? O final, os personagens, a trilha...",
    current: IconName::Play,
    sorts: Sorts::new("Assistidas por último", "Estreia", IconName::Play),
    entry_key: "series-watch",
};

impl Media for Series {
    type Input = SeriesInput;
    type Entry = SeriesWatchEntry;

    const KIND: MediaKind = MediaKind::Series;
    const GROUP: Group = Group::Series;
    const TEXT: &'static Text = &TEXT;
    const HOME: Route = Route::Series;
    const SOURCES: &'static [MediaSource] = &[MediaSource::Tmdb];

    fn id(&self) -> i64 {
        self.id
    }

    fn data(&self) -> &SeriesInput {
        &self.data
    }

    fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    fn all(library: &Library) -> &[Self] {
        &library.series
    }

    fn entries(library: &Library) -> &[SeriesWatchEntry] {
        &library.series_watches
    }

    fn find(state: &AppState, id: i64) -> Option<&Self> {
        state.series(id)
    }

    fn entries_of(state: &AppState, id: i64) -> Vec<SeriesWatchEntry> {
        state.series_watches_of(id).cloned().collect()
    }

    fn seen(entry: &SeriesWatchEntry) -> Seen<'_> {
        let data = &entry.data;
        Seen {
            id: entry.id,
            work: data.series_id,
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: &data.notes,
            rating: data.rating,
        }
    }

    fn on_shelf(shelf: MediaShelf) -> Route {
        Route::SeriesShelf(shelf)
    }

    fn page(id: i64) -> Route {
        Route::SeriesPage(id)
    }

    fn owner(id: i64) -> GalleryOwner {
        GalleryOwner::Series(id)
    }

    fn by(data: &SeriesInput) -> Option<&String> {
        data.creators.as_ref()
    }

    fn format(data: &SeriesInput) -> Option<String> {
        data.network.clone()
    }

    fn released_on(data: &SeriesInput) -> Option<NaiveDate> {
        data.released_on
    }

    fn total(data: &SeriesInput) -> Option<u32> {
        data.total()
    }

    fn counts(data: &SeriesInput) -> Vec<(&'static str, Option<u32>)> {
        vec![("Episódios que já saíram", data.episodes)]
    }

    fn set_counts(data: &mut SeriesInput, counts: &[Option<u32>]) {
        if let [episodes] = *counts {
            data.episodes = episodes;
        }
    }

    fn is_ongoing(data: &SeriesInput) -> Option<bool> {
        Some(data.is_ongoing)
    }

    fn set_ongoing(data: &mut SeriesInput, is_ongoing: bool) {
        data.is_ongoing = is_ongoing;
    }

    /// In minutes: an episode of one may last three of another.
    fn length(data: &SeriesInput) -> Option<u32> {
        data.total()?.checked_mul(data.minutes?)
    }

    // Nobody remembers that they are at the episode 37 of all.
    fn place(data: &SeriesInput) -> Option<(u32, u32)> {
        // Of one season alone, it would say the same number again.
        data.place_of(data.progress)
            .filter(|_| data.seasons.len() > 1)
    }

    fn details(data: &SeriesInput) -> Vec<String> {
        [
            data.released_on.map(|date| date.year().to_string()),
            seasons(data),
            data.creators.clone(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn facts(data: &SeriesInput) -> Vec<(&'static str, String)> {
        [
            ("Temporadas", seasons(data)),
            (
                "Episódios",
                (data.episodes).map(|n| format::count(n as usize, "episódio", "episódios")),
            ),
            (
                "Situação",
                // Of what was typed by its name alone nothing is known.
                (data.episodes.is_some() || data.is_ongoing).then(|| {
                    match data.is_ongoing {
                        true => "Em exibição",
                        false => "Encerrada",
                    }
                    .to_owned()
                }),
            ),
            ("Estreia", data.released_on.map(format::date)),
            ("Duração do episódio", data.minutes.map(format::runtime)),
            ("Criação", data.creators.clone()),
            ("Canal", data.network.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }

    async fn create(api: Api, input: SeriesInput) -> ApiResult<Self> {
        api.create_series(input).await
    }

    async fn update(api: Api, id: i64, input: SeriesInput) -> ApiResult<Self> {
        api.update_series(id, input).await
    }

    async fn search(
        api: Api,
        source: MediaSource,
        query: String,
    ) -> ApiResult<Vec<(MediaSource, SeriesInput)>> {
        let found = api.search_series(query).await?;
        Ok((found.iter().map(|one| (source, one.input()))).collect())
    }

    async fn complete(api: Api, found: SeriesInput) -> SeriesInput {
        let Some(tmdb_id) = found.tmdb_id else {
            return found;
        };
        let Ok(whole) = api.tmdb_series(tmdb_id).await else {
            return found;
        };
        // Where the user stands with it, and what they wrote, was said of what the search found.
        SeriesInput {
            title: found.title,
            status: found.status,
            progress: found.progress,
            started_on: found.started_on,
            notes: found.notes,
            ..whole.input()
        }
    }

    async fn look_up(api: Api, on: OnSites) -> ApiResult<SeriesInput> {
        let id = on.tmdb_id.ok_or(ApiError::NotFound)?;
        let found = api.tmdb_series(id).await?;
        Ok(SeriesResult::input(&found))
    }

    async fn record(api: Api, entry: Option<i64>, work: i64, record: Record) -> ApiResult<Edit> {
        let input = SeriesWatchInput {
            series_id: work,
            started_on: record.started_on,
            finished_on: record.finished_on,
            notes: record.notes,
            rating: record.rating,
        };
        match entry {
            Some(id) => api
                .update_series_watch(id, input)
                .await
                .map(Edit::SeriesWatch),
            None => (api.create_series_watch(input).await).map(Edit::SeriesWatchCreated),
        }
    }

    async fn forget(api: Api, entry: i64) -> ApiResult<Edit> {
        api.delete_series_watch(entry).await?;
        Ok(Edit::SeriesWatchRemoved(entry))
    }

    fn remove(id: i64, window: &mut Window, cx: &mut App) {
        remove_series(id, window, cx);
    }
}

fn seasons(data: &SeriesInput) -> Option<String> {
    (!data.seasons.is_empty()).then(|| format::count(data.seasons.len(), "temporada", "temporadas"))
}

#[cfg(test)]
mod tests {
    use super::{Media, Series, SeriesInput};

    fn series() -> SeriesInput {
        SeriesInput {
            title: "Breaking Bad".into(),
            episodes: Some(20),
            seasons: vec![7, 13],
            ..SeriesInput::default()
        }
    }

    #[test]
    fn a_series_says_the_season_the_count_is_in() {
        let mut data = series();
        assert_eq!(Series::place(&data), None);
        data.progress = 9;
        assert_eq!(Series::place(&data), Some((2, 2)));
        data.minutes = Some(45);
        assert_eq!(Series::length(&data), Some(900));
        // Of one season, the count says it already.
        data.seasons = vec![20];
        assert_eq!(Series::place(&data), None);
    }

    #[test]
    fn a_series_is_over_only_when_its_site_says_so() {
        let mut data = series();
        let stands = |data: &SeriesInput| {
            (Series::facts(data).into_iter())
                .find(|(name, _)| *name == "Situação")
                .map(|(_, value)| value)
        };
        assert_eq!(stands(&data).as_deref(), Some("Encerrada"));
        data.is_ongoing = true;
        assert_eq!(stands(&data).as_deref(), Some("Em exibição"));
        // More are coming: there is no last one to count yet.
        assert_eq!(Series::total(&data), None);
        // Typed by its name alone.
        assert_eq!(stands(&SeriesInput::default()), None);
    }
}
