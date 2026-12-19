//! One playthrough per finish, just as in the diary. Only dated finishes belong to a year.
use chrono::Datelike as _;
use std::collections::{HashMap, HashSet};
use uroboros_shared::{GameStatus, Library};

#[derive(Default)]
pub(super) struct Stats {
    pub collection: usize,
    pub systems: usize,
    pub playing: Vec<i64>,
    pub finished: [usize; 12],
    pub ratings: [usize; 10],
    pub titles: usize,
    pub undated: usize,
    pub platforms: Vec<(String, usize)>,
    pub developers: Vec<(String, usize)>,
    /// Every genre of the games finished in the year, the most played first.
    pub genres: Vec<Genre>,
    /// Each game finished in the year once, with the best rating it got in it, the best first.
    pub finished_games: Vec<(i64, Option<u8>)>,
    pub backlog: usize,
    pub timed: usize,
    pub seconds: u64,
}

/// How many times games of a genre were finished in a year, and how they were rated.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Genre {
    pub name: String,
    pub finished: usize,
    rated: usize,
    points: usize,
}

impl Genre {
    pub fn average(&self) -> Option<f32> {
        (self.rated > 0).then(|| self.points as f32 / self.rated as f32)
    }
}

/// A rating out of 10 as it is written here, with a comma.
pub(super) fn rating(value: f32) -> String {
    format!("{value:.1}").replace('.', ",")
}

/// The three counted the most. Names that differ only in case are one, written as most of them are,
/// since a source may write "CD PROJEKT RED" and another "CD Projekt Red".
fn ranking(counts: HashMap<&str, usize>) -> Vec<(String, usize)> {
    let mut grouped: HashMap<String, (String, usize, usize)> = HashMap::new();
    let mut spellings: Vec<(&str, usize)> = counts.into_iter().collect();
    spellings.sort_unstable();
    for (name, n) in spellings {
        let entry = grouped
            .entry(name.to_lowercase())
            .or_insert_with(|| (name.to_owned(), 0, 0));
        entry.1 += n;
        if n > entry.2 {
            entry.0 = name.to_owned();
            entry.2 = n;
        }
    }
    let mut rows: Vec<(String, usize)> = (grouped.into_values())
        .map(|(name, n, _)| (name, n))
        .collect();
    rows.sort_unstable_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
    rows.truncate(3);
    rows
}

impl Stats {
    pub fn new(library: &Library, year: i32) -> Self {
        let mut stats = Self::default();
        let mut platforms = HashMap::new();
        let mut developers = HashMap::new();
        let mut genres: HashMap<&str, Genre> = HashMap::new();
        let mut best: HashMap<i64, Option<u8>> = HashMap::new();
        let mut titles = HashSet::new();
        let mut games = HashMap::new();
        let mut playing = Vec::new();
        let mut systems = HashSet::new();
        let completed: HashSet<_> = library
            .finished
            .iter()
            .map(|entry| entry.data.game_id)
            .collect();
        for game in &library.games {
            games.insert(game.id, &game.data);
            if game.data.status != Some(GameStatus::Wishlist) || completed.contains(&game.id) {
                stats.collection += 1;
                if let Some(name) = game
                    .data
                    .platform
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    systems.insert(name.to_ascii_uppercase());
                }
            }
            if game.data.status == Some(GameStatus::Playing) {
                playing.push((game.updated_at, game.id));
            }
            if game.data.status == Some(GameStatus::Backlog) {
                stats.backlog += 1;
                if let Some(seconds) = game
                    .time_to_beat
                    .as_ref()
                    .and_then(|t| t.main)
                    .filter(|s| *s > 0)
                {
                    stats.timed += 1;
                    stats.seconds += u64::from(seconds);
                }
            }
        }
        for entry in &library.finished {
            let f = &entry.data;
            let Some(date) = f.finished_on else {
                stats.undated += 1;
                continue;
            };
            if date.year() != year {
                continue;
            }
            titles.insert(f.game_id);
            stats.finished[date.month0() as usize] += 1;
            let rating = f.rating.filter(|r| (1..=10).contains(r));
            if let Some(r) = rating {
                stats.ratings[usize::from(r - 1)] += 1;
            }
            let kept = best.entry(f.game_id).or_default();
            *kept = (*kept).max(rating);
            let game = games.get(&f.game_id);
            for name in game.into_iter().flat_map(|g| &g.genres) {
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                let genre = genres.entry(name).or_insert_with(|| Genre {
                    name: name.to_owned(),
                    finished: 0,
                    rated: 0,
                    points: 0,
                });
                genre.finished += 1;
                if let Some(r) = rating {
                    genre.rated += 1;
                    genre.points += usize::from(r);
                }
            }
            if let Some(name) = f
                .played_on
                .as_deref()
                .or(f.platform.as_deref())
                .or_else(|| game.and_then(|g| g.platform.as_deref()))
                .filter(|v| !v.trim().is_empty())
            {
                *platforms.entry(name).or_default() += 1;
            }
            if let Some(name) = game
                .and_then(|g| g.developer.as_deref())
                .filter(|s| !s.trim().is_empty())
            {
                *developers.entry(name).or_default() += 1;
            }
        }
        playing.sort_unstable_by(|a, b| b.cmp(a));
        stats.playing = playing.into_iter().map(|(_, id)| id).collect();
        stats.systems = systems.len();
        stats.titles = titles.len();
        stats.platforms = ranking(platforms);
        stats.developers = ranking(developers);
        stats.genres = genres.into_values().collect();
        (stats.genres).sort_unstable_by(|a, b| {
            (b.finished.cmp(&a.finished)).then_with(|| a.name.cmp(&b.name))
        });
        stats.finished_games = best.into_iter().collect();
        (stats.finished_games).sort_unstable_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
        stats
    }

    /// Of every rating given in the year, if any was.
    pub fn mean(&self) -> Option<f32> {
        let n: usize = self.ratings.iter().sum();
        let sum: usize = (self.ratings.iter().enumerate())
            .map(|(i, count)| (i + 1) * count)
            .sum();
        (n > 0).then(|| sum as f32 / n as f32)
    }

    /// The genre rated best in the year: of those rated at least twice, unless none was.
    pub fn best_genre(&self) -> Option<&Genre> {
        let rated = || self.genres.iter().filter(|g| g.average().is_some());
        let pool: Vec<_> = match rated().filter(|g| g.rated >= 2).count() {
            0 => rated().collect(),
            _ => rated().filter(|g| g.rated >= 2).collect(),
        };
        pool.into_iter().max_by(|a, b| {
            (a.average().partial_cmp(&b.average()))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.name.cmp(&a.name))
        })
    }

    pub fn average(&self) -> String {
        self.mean().map_or_else(|| "—".into(), rating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, NaiveDate};
    use uroboros_shared::{FinishedEntry, FinishedInput};
    #[test]
    fn header_counts_the_collection_and_orders_current_games_by_update() {
        use uroboros_shared::{Game, GameInput};
        let now = chrono::Utc::now();
        let game = |id, status, platform: &str| Game {
            id,
            created_at: now,
            updated_at: now + chrono::Duration::seconds(id),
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
        let stats = Stats::new(&library, now.with_timezone(&Local).year());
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
            games: vec![],
            platform_games: vec![],
            finished,
            collections: Vec::new(),
            up_next: Vec::new(),
            gallery: Vec::new(),
        };
        let stats = Stats::new(&library, 2024);
        assert_eq!(stats.titles, 1);
        assert_eq!(stats.undated, 1);
        assert_eq!(stats.finished[1], 2);
        assert_eq!(stats.platforms, vec![("PC".into(), 2)]);
        let mixed = HashMap::from([("CD PROJEKT RED", 1), ("CD Projekt Red", 2), ("Valve", 1)]);
        assert_eq!(
            super::ranking(mixed),
            vec![("CD Projekt Red".into(), 3), ("Valve".into(), 1)]
        );
        assert_eq!(stats.average(), "8,5");
        assert_eq!(Stats::new(&library, 2023).average(), "—");
    }

    #[test]
    fn genres_count_each_finish_and_the_best_rated_needs_two_ratings() {
        use uroboros_shared::{Game, GameInput};
        let now = chrono::Utc::now();
        let game = |id, genres: &[&str]| Game {
            id,
            created_at: now,
            updated_at: now,
            data: GameInput {
                genres: genres.iter().map(|g| g.to_string()).collect(),
                ..Default::default()
            },
            time_to_beat: None,
        };
        let day = NaiveDate::from_ymd_opt(2026, 5, 1);
        let finish = |id, game_id, rating| FinishedEntry {
            id,
            data: FinishedInput {
                game_id,
                finished_on: day,
                rating,
                ..Default::default()
            },
        };
        let library = Library {
            games: vec![
                game(1, &["RPG"]),
                game(2, &["RPG", "Action"]),
                game(3, &["Puzzle"]),
            ],
            finished: vec![
                finish(1, 1, Some(8)),
                finish(2, 1, Some(10)),
                finish(3, 2, Some(6)),
                finish(4, 3, Some(10)),
            ],
            ..Default::default()
        };
        let stats = Stats::new(&library, 2026);
        let names: Vec<_> = stats
            .genres
            .iter()
            .map(|g| (g.name.as_str(), g.finished))
            .collect();
        assert_eq!(names, [("RPG", 3), ("Action", 1), ("Puzzle", 1)]);
        // Puzzle has a 10 but a single rating; RPG has three, averaging 8.
        assert_eq!(stats.best_genre().map(|g| g.name.as_str()), Some("RPG"));
        // A replay counts once, with its best rating.
        assert_eq!(
            stats.finished_games,
            [(1, Some(10)), (3, Some(10)), (2, Some(6))]
        );
    }
}
