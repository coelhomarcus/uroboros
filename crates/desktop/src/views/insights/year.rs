//! What was finished in a year of one kind: games, anime, manga or comics. Each time counts, as it does in the
//! diary, and only what has a date belongs to a year.
use chrono::{Datelike as _, NaiveDate};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

/// One time something was finished, whatever it is.
pub(super) struct Done<'a> {
    pub title: i64,
    pub on: Option<NaiveDate>,
    pub rating: Option<u8>,
    pub genres: &'a [String],
    /// The system of a game, the publisher of a comic, the format of the rest.
    pub kind: Option<Cow<'a, str>>,
    /// Who made it: the developer, the studio, each author.
    pub makers: Vec<&'a str>,
}

#[derive(Default)]
pub(super) struct Year {
    pub months: [usize; 12],
    pub ratings: [usize; 10],
    /// Without one counted twice.
    pub titles: usize,
    /// Of any year: they say no date, so they are in none.
    pub undated: usize,
    pub kinds: Vec<(String, usize)>,
    pub makers: Vec<(String, usize)>,
    /// Every genre of the year, the most seen first.
    pub genres: Vec<Genre>,
}

/// How many times something of a genre was finished in a year, and how it was rated.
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
fn ranking<S: AsRef<str>>(counts: HashMap<S, usize>) -> Vec<(String, usize)> {
    let mut grouped: HashMap<String, (String, usize, usize)> = HashMap::new();
    let mut spellings: Vec<(&str, usize)> =
        counts.iter().map(|(name, n)| (name.as_ref(), *n)).collect();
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

impl Year {
    pub fn of<'a>(all: impl Iterator<Item = Done<'a>>, year: i32) -> Self {
        let mut stats = Self::default();
        let (mut kinds, mut makers) = (HashMap::new(), HashMap::new());
        let mut genres: HashMap<&str, Genre> = HashMap::new();
        let mut titles = HashSet::new();
        for done in all {
            let Some(date) = done.on else {
                stats.undated += 1;
                continue;
            };
            if date.year() != year {
                continue;
            }
            titles.insert(done.title);
            stats.months[date.month0() as usize] += 1;
            let rating = done.rating.filter(|r| (1..=10).contains(r));
            if let Some(r) = rating {
                stats.ratings[usize::from(r - 1)] += 1;
            }
            for name in done.genres.iter().map(|name| name.trim()) {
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
            for name in done.kind.into_iter().filter(|name| !name.trim().is_empty()) {
                *kinds.entry(name).or_default() += 1;
            }
            for name in (done.makers.into_iter()).filter(|name| !name.trim().is_empty()) {
                *makers.entry(name).or_default() += 1;
            }
        }
        stats.titles = titles.len();
        stats.kinds = ranking(kinds);
        stats.makers = ranking(makers);
        stats.genres = genres.into_values().collect();
        (stats.genres).sort_unstable_by(|a, b| {
            (b.finished.cmp(&a.finished)).then_with(|| a.name.cmp(&b.name))
        });
        stats
    }

    /// Every time something was finished in the year.
    pub fn total(&self) -> usize {
        self.months.iter().sum()
    }

    /// Of every rating given in the year, if any was.
    pub fn mean(&self) -> Option<f32> {
        let n: usize = self.ratings.iter().sum();
        let sum: usize = (self.ratings.iter().enumerate())
            .map(|(i, count)| (i + 1) * count)
            .sum();
        (n > 0).then(|| sum as f32 / n as f32)
    }

    pub fn average(&self) -> String {
        self.mean().map_or_else(|| "—".into(), rating)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_differ_in_case_are_one() {
        let mixed = HashMap::from([("CD PROJEKT RED", 1), ("CD Projekt Red", 2), ("Valve", 1)]);
        assert_eq!(
            ranking(mixed),
            vec![("CD Projekt Red".into(), 3), ("Valve".into(), 1)]
        );
    }

    #[test]
    fn genres_count_each_finish_and_the_best_rated_needs_two_ratings() {
        let genres =
            |names: &[&str]| -> Vec<String> { names.iter().map(|g| g.to_string()).collect() };
        let (rpg, both, puzzle) = (
            genres(&["RPG"]),
            genres(&["RPG", "Action"]),
            genres(&["Puzzle"]),
        );
        let done = |title, genres, rating| Done {
            title,
            on: NaiveDate::from_ymd_opt(2026, 5, 1),
            rating: Some(rating),
            genres,
            kind: None,
            makers: Vec::new(),
        };
        let all = [
            done(1, &rpg, 8),
            done(1, &rpg, 10),
            done(2, &both, 6),
            done(3, &puzzle, 10),
        ];
        let year = Year::of(all.into_iter(), 2026);
        let names: Vec<_> = (year.genres.iter())
            .map(|g| (g.name.as_str(), g.finished))
            .collect();
        assert_eq!(names, [("RPG", 3), ("Action", 1), ("Puzzle", 1)]);
        assert_eq!((year.titles, year.total()), (3, 4));
        // Puzzle has a 10 but a single rating; RPG has three, averaging 8.
        assert_eq!(year.best_genre().map(|g| g.name.as_str()), Some("RPG"));
    }
}
