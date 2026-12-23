//! What the profile counts: what each year finished, and where the games, the anime and the manga
//! stand now, whatever the year.
use super::year::{Done, Year};
use crate::{format, nav::Group};
use chrono::Datelike as _;
use std::collections::{HashMap, HashSet};
use uroboros_shared::{
    AnimeInput, AnimeStatus, Completion, GameInput, GameStatus, Library, MangaInput, MangaStatus,
};

#[derive(Default)]
pub(super) struct Stats {
    pub collection: usize,
    pub systems: usize,
    pub playing: Vec<i64>,
    pub games: Year,
    pub anime: Year,
    pub manga: Year,
    /// The playthroughs of the year by how far they went, in the order of [`Completion::ALL`].
    pub completion: [usize; 3],
    pub backlog: usize,
    pub timed: usize,
    pub seconds: u64,
    pub watch: Counted,
    pub reading: Counted,
}

/// What the anime or the manga add up to in what they are counted by.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Counted {
    /// Those seen or begun: what is only wanted is not of the collection yet.
    pub collection: usize,
    /// Being watched or read now, the latest touched first.
    pub current: Vec<i64>,
    pub wanted: usize,
    pub wanted_length: Length,
    /// Of each time one was finished in the year.
    pub year_length: Length,
    /// The longest finished in the year, by its id.
    pub longest: Option<(i64, u32)>,
}

/// How long some anime or manga are together.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct Length {
    /// Episodes or chapters.
    pub parts: u64,
    /// Of the light novels, whose chapters nobody counts.
    pub volumes: u64,
    /// How many say how long they are.
    pub known: usize,
    pub unknown: usize,
}

impl Length {
    fn add(&mut self, total: Option<u32>, by_volume: bool) {
        match total {
            Some(total) if by_volume => self.volumes += u64::from(total),
            Some(total) => self.parts += u64::from(total),
            None => {
                self.unknown += 1;
                return;
            }
        }
        self.known += 1;
    }
}

impl Stats {
    pub fn new(library: &Library, year: i32) -> Self {
        let mut stats = Self::default();
        stats.count_games(library, year);
        stats.count_anime(library, year);
        stats.count_manga(library, year);
        stats
    }

    pub fn year(&self, group: Group) -> &Year {
        match group {
            Group::Games => &self.games,
            Group::Anime => &self.anime,
            Group::Manga => &self.manga,
        }
    }

    fn count_games(&mut self, library: &Library, year: i32) {
        let games: HashMap<i64, &GameInput> =
            (library.games.iter()).map(|g| (g.id, &g.data)).collect();
        let completed: HashSet<i64> = (library.finished.iter())
            .map(|entry| entry.data.game_id)
            .collect();
        let mut playing = Vec::new();
        let mut systems = HashSet::new();
        for game in &library.games {
            if game.data.status != Some(GameStatus::Wishlist) || completed.contains(&game.id) {
                self.collection += 1;
                let name = game.data.platform.as_deref().map(str::trim);
                if let Some(name) = name.filter(|name| !name.is_empty()) {
                    systems.insert(name.to_ascii_uppercase());
                }
            }
            if game.data.status == Some(GameStatus::Playing) {
                playing.push((game.updated_at, game.id));
            }
            if game.data.status == Some(GameStatus::Backlog) {
                self.backlog += 1;
                let time = game.time_to_beat.as_ref().and_then(|t| t.main);
                if let Some(seconds) = time.filter(|s| *s > 0) {
                    self.timed += 1;
                    self.seconds += u64::from(seconds);
                }
            }
        }
        self.playing = latest_first(playing);
        self.systems = systems.len();
        for entry in &library.finished {
            if entry.data.finished_on.is_some_and(|on| on.year() == year)
                && let Some(i) = (entry.data.completion)
                    .and_then(|c| Completion::ALL.iter().position(|&o| o == c))
            {
                self.completion[i] += 1;
            }
        }
        let done = library.finished.iter().map(|entry| {
            let f = &entry.data;
            let game = games.get(&f.game_id);
            Done {
                title: f.game_id,
                on: f.finished_on,
                rating: f.rating,
                genres: game.map_or(&[], |g| &g.genres),
                kind: (f.played_on.as_deref())
                    .or(f.platform.as_deref())
                    .or_else(|| game.and_then(|g| g.platform.as_deref())),
                makers: (game.and_then(|g| g.developer.as_deref()))
                    .into_iter()
                    .collect(),
            }
        });
        self.games = Year::of(done, year);
    }

    fn count_anime(&mut self, library: &Library, year: i32) {
        let anime: HashMap<i64, &AnimeInput> =
            (library.anime.iter()).map(|a| (a.id, &a.data)).collect();
        let watched: HashSet<i64> = (library.watched.iter())
            .map(|entry| entry.data.anime_id)
            .collect();
        let mut current = Vec::new();
        for one in &library.anime {
            match one.data.status {
                Some(AnimeStatus::Watching) => current.push((one.updated_at, one.id)),
                Some(AnimeStatus::Planning) => {
                    self.watch.wanted += 1;
                    self.watch.wanted_length.add(one.data.episodes, false);
                }
                _ => {}
            }
            if one.data.status != Some(AnimeStatus::Planning) || watched.contains(&one.id) {
                self.watch.collection += 1;
            }
        }
        self.watch.current = latest_first(current);
        let done = library.watched.iter().filter_map(|entry| {
            let data = anime.get(&entry.data.anime_id)?;
            Some(Done {
                title: entry.data.anime_id,
                on: entry.data.finished_on,
                rating: entry.data.rating,
                genres: &data.genres,
                kind: data.format.map(format::anime_format),
                makers: data.studio.as_deref().into_iter().collect(),
            })
        });
        self.anime = Year::of(done, year);
        for entry in &library.watched {
            if entry.data.finished_on.is_some_and(|on| on.year() == year)
                && let Some(data) = anime.get(&entry.data.anime_id)
            {
                self.watch.finish(entry.data.anime_id, data.episodes, false);
            }
        }
    }

    fn count_manga(&mut self, library: &Library, year: i32) {
        let manga: HashMap<i64, &MangaInput> =
            (library.manga.iter()).map(|m| (m.id, &m.data)).collect();
        let read: HashSet<i64> = (library.read.iter())
            .map(|entry| entry.data.manga_id)
            .collect();
        let mut current = Vec::new();
        for one in &library.manga {
            match one.data.status {
                Some(MangaStatus::Reading) => current.push((one.updated_at, one.id)),
                Some(MangaStatus::Planning) => {
                    self.reading.wanted += 1;
                    (self.reading.wanted_length).add(one.data.total(), one.data.counts_volumes());
                }
                _ => {}
            }
            if one.data.status != Some(MangaStatus::Planning) || read.contains(&one.id) {
                self.reading.collection += 1;
            }
        }
        self.reading.current = latest_first(current);
        let done = library.read.iter().filter_map(|entry| {
            let data = manga.get(&entry.data.manga_id)?;
            Some(Done {
                title: entry.data.manga_id,
                on: entry.data.finished_on,
                rating: entry.data.rating,
                genres: &data.genres,
                kind: (data.format).map(|f| format::manga_format(f, data.country.as_deref())),
                // Written as one line, whoever wrote and whoever drew it.
                makers: (data.authors.as_deref())
                    .map_or_else(Vec::new, |a| a.split(", ").collect()),
            })
        });
        self.manga = Year::of(done, year);
        for entry in &library.read {
            if entry.data.finished_on.is_some_and(|on| on.year() == year)
                && let Some(data) = manga.get(&entry.data.manga_id)
            {
                (self.reading).finish(entry.data.manga_id, data.total(), data.counts_volumes());
            }
        }
    }
}

impl Counted {
    /// One more finished in the year.
    fn finish(&mut self, id: i64, total: Option<u32>, by_volume: bool) {
        self.year_length.add(total, by_volume);
        // Volumes and chapters do not compare.
        if let Some(total) = total.filter(|_| !by_volume)
            && self.longest.is_none_or(|(_, most)| total > most)
        {
            self.longest = Some((id, total));
        }
    }
}

fn latest_first<T: Ord>(mut ids: Vec<(T, i64)>) -> Vec<i64> {
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Duration, NaiveDate, Utc};
    use uroboros_shared::{
        Anime, FinishedEntry, FinishedInput, Game, Manga, MangaFormat, ReadEntry, ReadInput,
        WatchEntry, WatchInput,
    };

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::UNIX_EPOCH + Duration::seconds(seconds)
    }

    #[test]
    fn header_counts_the_collection_and_orders_current_games_by_update() {
        let game = |id, status, platform: &str| Game {
            id,
            created_at: at(0),
            updated_at: at(id),
            data: GameInput {
                status: Some(status),
                platform: Some(platform.into()),
                ..Default::default()
            },
            time_to_beat: None,
        };
        let library = Library {
            games: vec![
                game(1, GameStatus::Playing, "PS5"),
                game(2, GameStatus::Backlog, "ps5"),
                game(3, GameStatus::Playing, "PC"),
                game(4, GameStatus::Wishlist, "NS"),
            ],
            ..Default::default()
        };
        let stats = Stats::new(&library, 2026);
        assert_eq!(stats.collection, 3);
        assert_eq!(stats.systems, 2);
        assert_eq!(stats.playing, [3, 1]);
        assert_eq!(stats.backlog, 1);
    }

    #[test]
    fn replay_and_leap_day_count_without_duplicate_titles() {
        let day = NaiveDate::from_ymd_opt(2024, 2, 29);
        let finished = [
            (day, 10),
            (day, 7),
            (None, 1),
            (NaiveDate::from_ymd_opt(2025, 1, 1), 5),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (finished_on, rating))| FinishedEntry {
            id: i as i64,
            data: FinishedInput {
                game_id: 1,
                finished_on,
                rating: Some(rating),
                platform: Some("PS1".into()),
                played_on: Some("PC".into()),
                ..Default::default()
            },
        })
        .collect();
        let library = Library {
            finished,
            ..Library::default()
        };
        let year = Stats::new(&library, 2024).games;
        assert_eq!(year.titles, 1);
        assert_eq!(year.undated, 1);
        assert_eq!(year.months[1], 2);
        assert_eq!(year.kinds, vec![("PC".into(), 2)]);
        assert_eq!(year.average(), "8,5");
        assert_eq!(Stats::new(&library, 2023).games.average(), "—");
    }

    #[test]
    fn anime_count_each_watch_and_the_episodes_known() {
        let anime = |id, status, episodes| Anime {
            id,
            data: AnimeInput {
                title: format!("Anime {id}"),
                status,
                episodes,
                studio: Some("Madhouse".into()),
                ..Default::default()
            },
            created_at: at(0),
            updated_at: at(id),
        };
        let watch = |id, anime_id, year| WatchEntry {
            id,
            data: WatchInput {
                anime_id,
                finished_on: NaiveDate::from_ymd_opt(year, 3, 1),
                ..Default::default()
            },
        };
        let library = Library {
            anime: vec![
                anime(1, None, Some(26)),
                anime(2, Some(AnimeStatus::Watching), Some(12)),
                anime(3, Some(AnimeStatus::Planning), Some(24)),
                anime(4, Some(AnimeStatus::Planning), None),
                anime(5, Some(AnimeStatus::Watching), None),
            ],
            watched: vec![watch(1, 1, 2026), watch(2, 1, 2026), watch(3, 2, 2025)],
            ..Default::default()
        };
        let stats = Stats::new(&library, 2026);
        assert_eq!((stats.anime.total(), stats.anime.titles), (2, 1));
        assert_eq!(stats.anime.makers, [("Madhouse".to_owned(), 2)]);
        assert_eq!(stats.watch.current, [5, 2]);
        assert_eq!((stats.watch.collection, stats.watch.wanted), (3, 2));
        let wanted = stats.watch.wanted_length;
        assert_eq!((wanted.parts, wanted.known, wanted.unknown), (24, 1, 1));
        assert_eq!(stats.watch.year_length.parts, 52);
        assert_eq!(stats.watch.longest, Some((1, 26)));
        // The games and the manga have a year of their own.
        assert_eq!((stats.games.total(), stats.manga.total()), (0, 0));
    }

    #[test]
    fn manga_count_each_author_and_keep_volumes_apart_from_chapters() {
        let manga = |id, format, chapters, volumes| Manga {
            id,
            data: MangaInput {
                title: format!("Manga {id}"),
                format: Some(format),
                chapters,
                volumes,
                authors: Some("Takehiko Inoue, Eiji Yoshikawa".into()),
                ..Default::default()
            },
            created_at: at(0),
            updated_at: at(id),
        };
        let read = |id, manga_id| ReadEntry {
            id,
            data: ReadInput {
                manga_id,
                finished_on: NaiveDate::from_ymd_opt(2026, 3, 1),
                ..Default::default()
            },
        };
        let library = Library {
            manga: vec![
                manga(1, MangaFormat::Manga, Some(327), Some(37)),
                manga(2, MangaFormat::Novel, None, Some(400)),
            ],
            read: vec![read(1, 1), read(2, 2)],
            ..Default::default()
        };
        let stats = Stats::new(&library, 2026);
        assert_eq!(
            stats.manga.makers,
            [
                ("Eiji Yoshikawa".to_owned(), 2),
                ("Takehiko Inoue".to_owned(), 2)
            ]
        );
        let length = stats.reading.year_length;
        assert_eq!((length.parts, length.volumes), (327, 400));
        assert_eq!(stats.reading.longest, Some((1, 327)));
    }
}
