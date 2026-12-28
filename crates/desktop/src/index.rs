//! Where everything in the library is, by the ids it is looked up with.
//!
//! The screens ask about every game each time they are drawn: which account has it, how it was
//! finished. Looking through the whole library for each answer takes a time that grows with the
//! square of its size.

use std::collections::HashMap;

use uroboros_shared::{
    Anime, Comic, ComicReadEntry, Film, FilmWatchEntry, FinishedEntry, Game, Library, Manga,
    PlatformGame, ReadEntry, Series, SeriesWatchEntry, WatchEntry,
};

/// Positions in the lists of one library. Worked out again whenever that library changes.
#[derive(Debug, Default)]
pub struct Index {
    games: HashMap<i64, usize>,
    /// The others by the game of the catalogue they are of, in the order of the library.
    accounts: HashMap<i64, Vec<usize>>,
    finished: HashMap<i64, Vec<usize>>,
    anime: HashMap<i64, usize>,
    /// The watches by their anime, and the reads by their manga or comic, in the order of the library.
    watched: HashMap<i64, Vec<usize>>,
    manga: HashMap<i64, usize>,
    read: HashMap<i64, Vec<usize>>,
    comics: HashMap<i64, usize>,
    comic_reads: HashMap<i64, Vec<usize>>,
    films: HashMap<i64, usize>,
    film_watches: HashMap<i64, Vec<usize>>,
    series: HashMap<i64, usize>,
    series_watches: HashMap<i64, Vec<usize>>,
}

impl Index {
    pub fn of(library: &Library) -> Self {
        let games = library.games.iter().enumerate();
        let accounts = library.platform_games.iter().map(|game| game.game_id);
        let finished = (library.finished.iter()).map(|entry| Some(entry.data.game_id));
        let watched = (library.watched.iter()).map(|entry| Some(entry.data.anime_id));
        let read = (library.read.iter()).map(|entry| Some(entry.data.manga_id));
        let comic_reads = (library.comic_reads.iter()).map(|entry| Some(entry.data.comic_id));
        let film_watches = (library.film_watches.iter()).map(|entry| Some(entry.data.film_id));
        let series_watches =
            (library.series_watches.iter()).map(|entry| Some(entry.data.series_id));
        Self {
            games: games.map(|(position, game)| (game.id, position)).collect(),
            accounts: by_game(accounts),
            finished: by_game(finished),
            anime: (library.anime.iter().enumerate())
                .map(|(position, anime)| (anime.id, position))
                .collect(),
            watched: by_game(watched),
            manga: (library.manga.iter().enumerate())
                .map(|(position, manga)| (manga.id, position))
                .collect(),
            read: by_game(read),
            comics: (library.comics.iter().enumerate())
                .map(|(position, comic)| (comic.id, position))
                .collect(),
            comic_reads: by_game(comic_reads),
            films: (library.films.iter().enumerate())
                .map(|(position, film)| (film.id, position))
                .collect(),
            film_watches: by_game(film_watches),
            series: (library.series.iter().enumerate())
                .map(|(position, series)| (series.id, position))
                .collect(),
            series_watches: by_game(series_watches),
        }
    }

    pub fn game<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Game> {
        library.games.get(*self.games.get(&id)?)
    }

    pub fn anime<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Anime> {
        library.anime.get(*self.anime.get(&id)?)
    }

    pub fn watches_of<'a>(
        &self,
        library: &'a Library,
        anime_id: i64,
    ) -> impl Iterator<Item = &'a WatchEntry> + use<'a, '_> {
        pick(&self.watched, &library.watched, anime_id)
    }

    pub fn manga<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Manga> {
        library.manga.get(*self.manga.get(&id)?)
    }

    pub fn reads_of<'a>(
        &self,
        library: &'a Library,
        manga_id: i64,
    ) -> impl Iterator<Item = &'a ReadEntry> + use<'a, '_> {
        pick(&self.read, &library.read, manga_id)
    }

    pub fn comic<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Comic> {
        library.comics.get(*self.comics.get(&id)?)
    }

    pub fn comic_reads_of<'a>(
        &self,
        library: &'a Library,
        comic_id: i64,
    ) -> impl Iterator<Item = &'a ComicReadEntry> + use<'a, '_> {
        pick(&self.comic_reads, &library.comic_reads, comic_id)
    }

    pub fn film<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Film> {
        library.films.get(*self.films.get(&id)?)
    }

    pub fn film_watches_of<'a>(
        &self,
        library: &'a Library,
        film_id: i64,
    ) -> impl Iterator<Item = &'a FilmWatchEntry> + use<'a, '_> {
        pick(&self.film_watches, &library.film_watches, film_id)
    }

    pub fn series<'a>(&self, library: &'a Library, id: i64) -> Option<&'a Series> {
        library.series.get(*self.series.get(&id)?)
    }

    pub fn series_watches_of<'a>(
        &self,
        library: &'a Library,
        series_id: i64,
    ) -> impl Iterator<Item = &'a SeriesWatchEntry> + use<'a, '_> {
        pick(&self.series_watches, &library.series_watches, series_id)
    }

    pub fn accounts_of<'a>(
        &self,
        library: &'a Library,
        game_id: i64,
    ) -> impl Iterator<Item = &'a PlatformGame> + use<'a, '_> {
        pick(&self.accounts, &library.platform_games, game_id)
    }

    pub fn finished_of<'a>(
        &self,
        library: &'a Library,
        game_id: i64,
    ) -> impl Iterator<Item = &'a FinishedEntry> + use<'a, '_> {
        pick(&self.finished, &library.finished, game_id)
    }
}

fn by_game(games: impl Iterator<Item = Option<i64>>) -> HashMap<i64, Vec<usize>> {
    let mut positions: HashMap<i64, Vec<usize>> = HashMap::new();
    for (position, game) in games.enumerate() {
        if let Some(game) = game {
            positions.entry(game).or_default().push(position);
        }
    }
    positions
}

fn pick<'a, 'i, T>(
    positions: &'i HashMap<i64, Vec<usize>>,
    items: &'a [T],
    game_id: i64,
) -> impl Iterator<Item = &'a T> + use<'a, 'i, T> {
    (positions.get(&game_id).into_iter().flatten()).filter_map(|position| items.get(*position))
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use uroboros_shared::{AccountList, Game, GameInput, Library, Platform, PlatformGame};

    use super::Index;

    #[test]
    fn finds_what_belongs_to_a_game() {
        let game = |id| Game {
            id,
            data: GameInput::default(),
            time_to_beat: None,
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        };
        let account = |platform, id: &str, game_id, list| PlatformGame {
            game_id,
            list,
            ..PlatformGame::new(platform, id.into(), id.into())
        };
        let library = Library {
            games: vec![game(7), game(3)],
            platform_games: vec![
                account(Platform::Steam, "10", Some(3), AccountList::Library),
                account(Platform::Steam, "20", None, AccountList::Wishlist),
                account(Platform::Vndb, "30", Some(3), AccountList::Library),
            ],
            ..Library::default()
        };
        let index = Index::of(&library);
        assert_eq!(index.game(&library, 3).map(|game| game.id), Some(3));
        assert!(index.game(&library, 4).is_none());
        let accounts = |id| -> Vec<&str> {
            (index
                .accounts_of(&library, id)
                .map(|game| game.external_id.as_str()))
            .collect()
        };
        assert_eq!(accounts(3), ["10", "30"]);
        assert!(accounts(7).is_empty());
    }
}
