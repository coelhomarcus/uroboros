//! The catalogue as a plain list to keep or open in a spreadsheet: one line for each time a game was
//! finished, an anime watched or a manga read, and one for each never finished. Or as a page to open
//! in a browser and show, with the covers. Unlike a backup, nothing reads them back.

use std::collections::HashMap;

use anyhow::Result;
use chrono::NaiveDate;
use serde::Serialize;
use uroboros_shared::{
    Anime, AnimeStatus, Backup, Comic, ComicStatus, Film, FilmStatus, Game, Manga, MangaStatus,
    Series, SeriesStatus,
};

use crate::{format, systems};

/// The kinds of file the list is saved as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Csv,
    Json,
    /// A page of its own, the style in it and no script, with the covers from where they are.
    Html,
}

impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Html => "html",
        }
    }

    pub fn write(self, backup: &Backup) -> Result<String> {
        if self == Self::Html {
            return Ok(html(backup));
        }
        let rows = rows(backup);
        Ok(match self {
            Self::Csv => csv(&rows),
            Self::Json => serde_json::to_string_pretty(&rows)?,
            Self::Html => unreachable!("written above"),
        })
    }
}

/// One line of the list. The names are those the user reads in the file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Jogo, Anime, Mangá or Quadrinho.
    #[serde(rename = "tipo")]
    pub kind: &'static str,
    #[serde(rename = "titulo")]
    pub title: String,
    #[serde(rename = "estante")]
    pub shelf: Option<&'static str>,
    /// Of a game; the format of an anime or a manga, such as TV or Manhwa; the publisher of a comic.
    #[serde(rename = "plataforma")]
    pub platform: Option<String>,
    pub played_on: Option<String>,
    #[serde(rename = "inicio")]
    pub started_on: Option<NaiveDate>,
    #[serde(rename = "termino")]
    pub finished_on: Option<NaiveDate>,
    /// Out of five stars, in halves, as the app shows it.
    #[serde(rename = "nota")]
    pub stars: Option<f32>,
    #[serde(rename = "ate_onde_foi")]
    pub completion: Option<&'static str>,
    /// Of every session of the game, not only of this time it was finished.
    #[serde(rename = "horas_jogadas")]
    pub hours: Option<f32>,
    /// Of a game; the studio of an anime, the authors of a manga or a comic.
    #[serde(rename = "desenvolvedora")]
    pub developer: Option<String>,
    #[serde(rename = "lancamento")]
    pub release_date: Option<NaiveDate>,
    #[serde(rename = "generos")]
    pub genres: Vec<String>,
    #[serde(rename = "anotacoes")]
    pub notes: String,
}

const HEADER: [&str; 14] = [
    "Tipo",
    "Título",
    "Estante",
    "Plataforma",
    "Onde jogou",
    "Início",
    "Término",
    "Nota",
    "Até onde foi",
    "Horas jogadas",
    "Desenvolvedora",
    "Lançamento",
    "Gêneros",
    "Anotações",
];

pub fn rows(backup: &Backup) -> Vec<Row> {
    // As the accounts count them, like the page of the game.
    let mut minutes: HashMap<i64, i64> = HashMap::new();
    for account in &backup.platform_games {
        if let Some(game_id) = account.game_id {
            *minutes.entry(game_id).or_default() += account.playtime_minutes.max(0);
        }
    }
    let games: HashMap<i64, &Game> = backup.games.iter().map(|game| (game.id, game)).collect();
    let row = |game: &Game| Row {
        kind: "Jogo",
        title: game.data.title.clone(),
        shelf: game.data.status.map(format::status),
        platform: system_name(game.data.platform.as_deref()),
        played_on: None,
        started_on: game.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: (minutes.get(&game.id).copied())
            .filter(|minutes| *minutes > 0)
            .map(|minutes| (minutes as f32 / 6.).round() / 10.),
        developer: game.data.developer.clone(),
        release_date: game.data.release_date,
        genres: game.data.genres.clone(),
        notes: game.data.notes.trim().to_owned(),
    };
    let mut rows: Vec<Row> = Vec::new();
    for entry in &backup.finished {
        let Some(game) = games.get(&entry.data.game_id) else {
            continue;
        };
        let finished = &entry.data;
        let base = row(game);
        rows.push(Row {
            platform: system_name(finished.platform.as_deref()).or(base.platform.clone()),
            played_on: system_name(finished.played_on.as_deref()),
            started_on: finished.started_on.or(base.started_on),
            finished_on: finished.finished_on,
            stars: finished.rating.map(|rating| f32::from(rating) / 2.),
            completion: finished.completion.map(format::completion),
            notes: [finished.notes.trim(), &base.notes]
                .into_iter()
                .filter(|notes| !notes.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
            ..base
        });
    }
    let finished: Vec<i64> = backup
        .finished
        .iter()
        .map(|entry| entry.data.game_id)
        .collect();
    rows.extend(
        (backup.games.iter())
            .filter(|game| !finished.contains(&game.id))
            .map(row),
    );
    rows.extend(anime_rows(backup));
    rows.extend(manga_rows(backup));
    rows.extend(comic_rows(backup));
    rows.extend(film_rows(backup));
    rows.extend(series_rows(backup));
    // Games, then each kind of media, each by title.
    let order = |kind: &str| {
        ["Jogo", "Anime", "Mangá", "Quadrinho", "Filme", "Série"]
            .iter()
            .position(|k| *k == kind)
    };
    rows.sort_by(|a, b| {
        (order(a.kind).cmp(&order(b.kind)))
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then(a.finished_on.cmp(&b.finished_on))
    });
    rows
}

/// One line for each time an anime was watched to its end, one for each never watched.
fn anime_rows(backup: &Backup) -> Vec<Row> {
    let base = |anime: &Anime| Row {
        kind: "Anime",
        title: anime.data.title.clone(),
        shelf: anime.data.status.map(format::anime_status),
        platform: anime
            .data
            .format
            .map(|f| format::anime_format(f).to_owned()),
        played_on: None,
        started_on: anime.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: None,
        developer: anime.data.studio.clone(),
        release_date: anime.data.aired_on,
        genres: anime.data.genres.clone(),
        notes: anime.data.notes.trim().to_owned(),
    };
    let by_id: HashMap<i64, &Anime> = backup.anime.iter().map(|a| (a.id, a)).collect();
    let mut rows: Vec<Row> = (backup.watched.iter())
        .filter_map(|entry| {
            let anime = by_id.get(&entry.data.anime_id)?;
            let data = &entry.data;
            Some(seen(
                base(anime),
                data.started_on,
                data.finished_on,
                data.rating,
                &data.notes,
            ))
        })
        .collect();
    rows.extend(
        (backup.anime.iter())
            .filter(|anime| !backup.watched.iter().any(|e| e.data.anime_id == anime.id))
            .map(base),
    );
    rows
}

/// One line for each time a manga was read to its end, one for each never read.
fn manga_rows(backup: &Backup) -> Vec<Row> {
    let base = |manga: &Manga| Row {
        kind: "Mangá",
        title: manga.data.title.clone(),
        shelf: manga.data.status.map(format::manga_status),
        platform: (manga.data.format)
            .map(|f| format::manga_format(f, manga.data.country.as_deref()).to_owned()),
        played_on: None,
        started_on: manga.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: None,
        developer: manga.data.authors.clone(),
        release_date: manga.data.published_on,
        genres: manga.data.genres.clone(),
        notes: manga.data.notes.trim().to_owned(),
    };
    let by_id: HashMap<i64, &Manga> = backup.manga.iter().map(|m| (m.id, m)).collect();
    let mut rows: Vec<Row> = (backup.read.iter())
        .filter_map(|entry| {
            let manga = by_id.get(&entry.data.manga_id)?;
            let data = &entry.data;
            Some(seen(
                base(manga),
                data.started_on,
                data.finished_on,
                data.rating,
                &data.notes,
            ))
        })
        .collect();
    rows.extend(
        (backup.manga.iter())
            .filter(|manga| !backup.read.iter().any(|e| e.data.manga_id == manga.id))
            .map(base),
    );
    rows
}

/// One line for each time a comic was read to its end, one for each never read.
fn comic_rows(backup: &Backup) -> Vec<Row> {
    let base = |comic: &Comic| Row {
        kind: "Quadrinho",
        title: comic.data.title.clone(),
        shelf: comic.data.status.map(format::comic_status),
        platform: comic.data.publisher.clone(),
        played_on: None,
        started_on: comic.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: None,
        developer: comic.data.authors.clone(),
        release_date: comic.data.published_on,
        genres: Vec::new(),
        notes: comic.data.notes.trim().to_owned(),
    };
    let by_id: HashMap<i64, &Comic> = backup.comics.iter().map(|c| (c.id, c)).collect();
    let mut rows: Vec<Row> = (backup.comic_reads.iter())
        .filter_map(|entry| {
            let comic = by_id.get(&entry.data.comic_id)?;
            let data = &entry.data;
            Some(seen(
                base(comic),
                data.started_on,
                data.finished_on,
                data.rating,
                &data.notes,
            ))
        })
        .collect();
    rows.extend(
        (backup.comics.iter())
            .filter(|comic| {
                !backup
                    .comic_reads
                    .iter()
                    .any(|e| e.data.comic_id == comic.id)
            })
            .map(base),
    );
    rows
}

/// One line for each time a film was watched to its end, one for each never watched.
fn film_rows(backup: &Backup) -> Vec<Row> {
    let base = |film: &Film| Row {
        kind: "Filme",
        title: film.data.title.clone(),
        shelf: film.data.status.map(format::film_status),
        platform: film.data.studio.clone(),
        played_on: None,
        started_on: film.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: None,
        developer: film.data.directors.clone(),
        release_date: film.data.released_on,
        genres: film.data.genres.clone(),
        notes: film.data.notes.trim().to_owned(),
    };
    let by_id: HashMap<i64, &Film> = backup.films.iter().map(|one| (one.id, one)).collect();
    let mut rows: Vec<Row> = (backup.film_watches.iter())
        .filter_map(|entry| {
            let film = by_id.get(&entry.data.film_id)?;
            let data = &entry.data;
            Some(seen(
                base(film),
                data.started_on,
                data.finished_on,
                data.rating,
                &data.notes,
            ))
        })
        .collect();
    rows.extend(
        (backup.films.iter())
            .filter(|film| {
                !backup
                    .film_watches
                    .iter()
                    .any(|e| e.data.film_id == film.id)
            })
            .map(base),
    );
    rows
}

/// One line for each time a series was watched to its end, one for each never watched.
fn series_rows(backup: &Backup) -> Vec<Row> {
    let base = |series: &Series| Row {
        kind: "Série",
        title: series.data.title.clone(),
        shelf: series.data.status.map(format::series_status),
        platform: series.data.network.clone(),
        played_on: None,
        started_on: series.data.started_on,
        finished_on: None,
        stars: None,
        completion: None,
        hours: None,
        developer: series.data.creators.clone(),
        release_date: series.data.released_on,
        genres: series.data.genres.clone(),
        notes: series.data.notes.trim().to_owned(),
    };
    let by_id: HashMap<i64, &Series> = backup.series.iter().map(|one| (one.id, one)).collect();
    let mut rows: Vec<Row> = (backup.series_watches.iter())
        .filter_map(|entry| {
            let series = by_id.get(&entry.data.series_id)?;
            let data = &entry.data;
            Some(seen(
                base(series),
                data.started_on,
                data.finished_on,
                data.rating,
                &data.notes,
            ))
        })
        .collect();
    rows.extend(
        (backup.series.iter())
            .filter(|series| {
                !backup
                    .series_watches
                    .iter()
                    .any(|e| e.data.series_id == series.id)
            })
            .map(base),
    );
    rows
}

/// The line of one time an anime, a manga or a comic was seen to its end: its dates, rating and review.
fn seen(
    base: Row,
    started_on: Option<NaiveDate>,
    finished_on: Option<NaiveDate>,
    rating: Option<u8>,
    notes: &str,
) -> Row {
    Row {
        started_on: started_on.or(base.started_on),
        finished_on,
        stars: rating.map(|rating| f32::from(rating) / 2.),
        notes: [notes.trim(), &base.notes]
            .into_iter()
            .filter(|notes| !notes.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        ..base
    }
}

/// What the app calls a system, from the code a game keeps.
fn system_name(code: Option<&str>) -> Option<String> {
    let code = code?.trim();
    if code.is_empty() {
        return None;
    }
    Some(systems::find(code).map_or_else(|| code.to_owned(), |system| system.name.to_owned()))
}

/// As Excel opens it in Portuguese without asking: fields apart by `;`, decimals with a comma and a
/// mark at the start that says the text is UTF-8, or the accents come out wrong.
fn csv(rows: &[Row]) -> String {
    let mut text = String::from('\u{feff}');
    let mut line = |fields: Vec<String>| {
        let fields: Vec<String> = fields.iter().map(|field| quoted(field)).collect();
        text.push_str(&fields.join(";"));
        text.push_str("\r\n");
    };
    line(HEADER.map(str::to_owned).to_vec());
    for row in rows {
        let date = |date: Option<NaiveDate>| date.map(|date| date.to_string()).unwrap_or_default();
        let number = |value: Option<f32>| value.map(decimal).unwrap_or_default();
        line(vec![
            row.kind.to_owned(),
            row.title.clone(),
            row.shelf.unwrap_or_default().to_owned(),
            row.platform.clone().unwrap_or_default(),
            row.played_on.clone().unwrap_or_default(),
            date(row.started_on),
            date(row.finished_on),
            number(row.stars),
            row.completion.unwrap_or_default().to_owned(),
            number(row.hours),
            row.developer.clone().unwrap_or_default(),
            date(row.release_date),
            row.genres.join(", "),
            row.notes.clone(),
        ]);
    }
    text
}

/// Text as HTML shows it, whatever it holds.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// One cover of the page, with what is said under it. A cover flagged as explicit, or a link that
/// is not to the web, stays out: the title stands in for it.
fn card(game: &Game, line: &str) -> String {
    let data = &game.data;
    cover_card(
        &data.title,
        data.cover_url.as_deref(),
        data.cover_explicit,
        line,
    )
}

/// [`card`] for anything with a title and a cover.
fn cover_card(title: &str, cover_url: Option<&str>, explicit: bool, line: &str) -> String {
    let title = escaped(title);
    let cover = cover_url
        .filter(|url| !explicit && url.starts_with("https://"))
        .map_or_else(
            || format!("<div class=\"cover none\">{title}</div>"),
            |url| {
                format!(
                    "<img class=\"cover\" src=\"{}\" alt=\"\" loading=\"lazy\">",
                    escaped(url)
                )
            },
        );
    format!(
        "<figure title=\"{title}\">{cover}<figcaption><b>{title}</b><span>{}</span></figcaption></figure>",
        escaped(line)
    )
}

const STYLE: &str = "
:root { color-scheme: dark; --bg: #0f1013; --panel: #181a1f; --text: #e8e9ec; --muted: #8b8f98;
  --gold: #e2b33c; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--text);
  font: 15px/1.45 system-ui, -apple-system, 'Segoe UI', sans-serif; }
main { max-width: 1280px; margin: 0 auto; padding: 40px 32px 64px; }
header h1 { margin: 0; font-size: 34px; }
header p { margin: 4px 0 0; color: var(--muted); }
section { margin-top: 40px; }
h2 { font-size: 19px; margin: 0 0 14px; display: flex; gap: 10px; align-items: baseline; }
h2 small { color: var(--muted); font-weight: 500; font-size: 14px; }
.wall { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 18px 14px; }
figure { margin: 0; min-width: 0; }
.cover { display: block; width: 100%; aspect-ratio: 3 / 4; object-fit: cover; border-radius: 8px;
  background: var(--panel); }
.cover.none { display: flex; align-items: center; justify-content: center; padding: 12px;
  text-align: center; color: var(--muted); font-size: 13px; }
figcaption { margin-top: 6px; font-size: 13px; }
figcaption b { display: block; font-weight: 600; white-space: nowrap; overflow: hidden;
  text-overflow: ellipsis; }
figcaption span { color: var(--muted); }
.stars { color: var(--gold); letter-spacing: 1px; }
footer { margin-top: 48px; color: var(--muted); font-size: 13px; }
";

/// Ten points as five stars, in halves.
fn stars(rating: u8) -> String {
    let full = usize::from(rating / 2);
    let half = if rating % 2 == 1 { "½" } else { "" };
    format!("{}{half}", "★".repeat(full))
}

/// The catalogue as a page: what is being played, each shelf, and what was finished, by year.
fn html(backup: &Backup) -> String {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use uroboros_shared::GameStatus;

    let games: HashMap<i64, &Game> = backup.games.iter().map(|game| (game.id, game)).collect();
    let on = |game: &Game| system_name(game.data.platform.as_deref()).unwrap_or_default();
    let mut body = String::new();
    let mut section = |title: &str, cards: Vec<String>| {
        if cards.is_empty() {
            return;
        }
        let _ = write!(
            body,
            "<section><h2>{}<small>{}</small></h2><div class=\"wall\">{}</div></section>",
            escaped(title),
            cards.len(),
            cards.concat()
        );
    };
    let shelves = [
        GameStatus::Playing,
        GameStatus::Ongoing,
        GameStatus::Backlog,
        GameStatus::Paused,
        GameStatus::Dropped,
        GameStatus::Wishlist,
    ];
    for shelf in shelves {
        let mut on_shelf: Vec<&Game> = (backup.games.iter())
            .filter(|game| game.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|game| format::fold(&game.data.title));
        section(
            format::status_group(shelf),
            on_shelf
                .into_iter()
                .map(|game| card(game, &on(game)))
                .collect(),
        );
    }
    let mut years: BTreeMap<std::cmp::Reverse<i32>, Vec<(NaiveDate, String)>> = BTreeMap::new();
    let mut undated = Vec::new();
    for entry in &backup.finished {
        let Some(game) = games.get(&entry.data.game_id) else {
            continue;
        };
        let rating = entry.data.rating.map(stars);
        match entry.data.finished_on {
            Some(day) => {
                let line = rating.unwrap_or_else(|| format::date(day));
                let card = card(game, &line).replace("<span>", "<span class=\"stars\">");
                years
                    .entry(std::cmp::Reverse(chrono::Datelike::year(&day)))
                    .or_default()
                    .push((day, card));
            }
            None => undated.push(card(game, &rating.unwrap_or_else(|| on(game)))),
        }
    }
    for (std::cmp::Reverse(year), mut cards) in years {
        cards.sort_by_key(|card| std::cmp::Reverse(card.0));
        section(
            &format!("Zerados em {year}"),
            cards.into_iter().map(|(_, card)| card).collect(),
        );
    }
    section("Zerados sem data", undated);

    // The anime, the manga and the comics, each as the games: its shelves, then what was seen, by year.
    let anime_shelves = [
        AnimeStatus::Watching,
        AnimeStatus::Planning,
        AnimeStatus::Paused,
        AnimeStatus::Dropped,
    ];
    for shelf in anime_shelves {
        let mut on_shelf: Vec<&Anime> = (backup.anime.iter())
            .filter(|anime| anime.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|anime| format::fold(&anime.data.title));
        let cards = on_shelf.into_iter().map(|anime| {
            let data = &anime.data;
            let line = data.format.map_or("", format::anime_format);
            cover_card(
                &data.title,
                data.cover_url.as_deref(),
                data.cover_explicit,
                line,
            )
        });
        section(
            &format!("Animes: {}", format::anime_status(shelf)),
            cards.collect(),
        );
    }
    let anime: HashMap<i64, &Anime> = backup.anime.iter().map(|a| (a.id, a)).collect();
    let watched = (backup.watched.iter()).filter_map(|entry| {
        let data = &anime.get(&entry.data.anime_id)?.data;
        let cover = (
            data.title.as_str(),
            data.cover_url.as_deref(),
            data.cover_explicit,
        );
        Some((entry.data.finished_on, entry.data.rating, cover))
    });
    for (title, cards) in by_year("Assistidos", watched) {
        section(&title, cards);
    }
    let manga_shelves = [
        MangaStatus::Reading,
        MangaStatus::Planning,
        MangaStatus::Paused,
        MangaStatus::Dropped,
    ];
    for shelf in manga_shelves {
        let mut on_shelf: Vec<&Manga> = (backup.manga.iter())
            .filter(|manga| manga.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|manga| format::fold(&manga.data.title));
        let cards = on_shelf.into_iter().map(|manga| {
            let data = &manga.data;
            let line =
                (data.format).map_or("", |f| format::manga_format(f, data.country.as_deref()));
            cover_card(
                &data.title,
                data.cover_url.as_deref(),
                data.cover_explicit,
                line,
            )
        });
        section(
            &format!("Mangás: {}", format::manga_status(shelf)),
            cards.collect(),
        );
    }
    let manga: HashMap<i64, &Manga> = backup.manga.iter().map(|m| (m.id, m)).collect();
    let read = (backup.read.iter()).filter_map(|entry| {
        let data = &manga.get(&entry.data.manga_id)?.data;
        let cover = (
            data.title.as_str(),
            data.cover_url.as_deref(),
            data.cover_explicit,
        );
        Some((entry.data.finished_on, entry.data.rating, cover))
    });
    for (title, cards) in by_year("Mangás lidos", read) {
        section(&title, cards);
    }

    let comic_shelves = [
        ComicStatus::Reading,
        ComicStatus::Planning,
        ComicStatus::Paused,
        ComicStatus::Dropped,
    ];
    for shelf in comic_shelves {
        let mut on_shelf: Vec<&Comic> = (backup.comics.iter())
            .filter(|comic| comic.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|comic| format::fold(&comic.data.title));
        let cards = on_shelf.into_iter().map(|comic| {
            let data = &comic.data;
            let line = data.publisher.as_deref().unwrap_or_default();
            cover_card(
                &data.title,
                data.cover_url.as_deref(),
                data.cover_explicit,
                line,
            )
        });
        section(
            &format!("Quadrinhos: {}", format::comic_status(shelf)),
            cards.collect(),
        );
    }
    let comic: HashMap<i64, &Comic> = backup.comics.iter().map(|c| (c.id, c)).collect();
    let comic_reads = (backup.comic_reads.iter()).filter_map(|entry| {
        let data = &comic.get(&entry.data.comic_id)?.data;
        let cover = (
            data.title.as_str(),
            data.cover_url.as_deref(),
            data.cover_explicit,
        );
        Some((entry.data.finished_on, entry.data.rating, cover))
    });
    for (title, cards) in by_year("Quadrinhos lidos", comic_reads) {
        section(&title, cards);
    }

    let film_shelves = [
        FilmStatus::Watching,
        FilmStatus::Planning,
        FilmStatus::Paused,
        FilmStatus::Dropped,
    ];
    for shelf in film_shelves {
        let mut on_shelf: Vec<&Film> = (backup.films.iter())
            .filter(|film| film.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|film| format::fold(&film.data.title));
        let cards = on_shelf.into_iter().map(|film| {
            let data = &film.data;
            let line = data.studio.as_deref().unwrap_or_default();
            cover_card(
                &data.title,
                data.cover_url.as_deref(),
                data.cover_explicit,
                line,
            )
        });
        section(
            &format!("Filmes: {}", format::film_status(shelf)),
            cards.collect(),
        );
    }
    let film: HashMap<i64, &Film> = backup.films.iter().map(|one| (one.id, one)).collect();
    let film_watches = (backup.film_watches.iter()).filter_map(|entry| {
        let data = &film.get(&entry.data.film_id)?.data;
        let cover = (
            data.title.as_str(),
            data.cover_url.as_deref(),
            data.cover_explicit,
        );
        Some((entry.data.finished_on, entry.data.rating, cover))
    });
    for (title, cards) in by_year("Filmes assistidos", film_watches) {
        section(&title, cards);
    }

    let series_shelves = [
        SeriesStatus::Watching,
        SeriesStatus::Planning,
        SeriesStatus::Paused,
        SeriesStatus::Dropped,
    ];
    for shelf in series_shelves {
        let mut on_shelf: Vec<&Series> = (backup.series.iter())
            .filter(|series| series.data.status == Some(shelf))
            .collect();
        on_shelf.sort_by_key(|series| format::fold(&series.data.title));
        let cards = on_shelf.into_iter().map(|series| {
            let data = &series.data;
            let line = data.network.as_deref().unwrap_or_default();
            cover_card(
                &data.title,
                data.cover_url.as_deref(),
                data.cover_explicit,
                line,
            )
        });
        section(
            &format!("Séries: {}", format::series_status(shelf)),
            cards.collect(),
        );
    }
    let series: HashMap<i64, &Series> = backup.series.iter().map(|one| (one.id, one)).collect();
    let series_watches = (backup.series_watches.iter()).filter_map(|entry| {
        let data = &series.get(&entry.data.series_id)?.data;
        let cover = (
            data.title.as_str(),
            data.cover_url.as_deref(),
            data.cover_explicit,
        );
        Some((entry.data.finished_on, entry.data.rating, cover))
    });
    for (title, cards) in by_year("Séries assistidas", series_watches) {
        section(&title, cards);
    }

    let counts: Vec<String> = [
        Some(format::count(backup.games.len(), "jogo", "jogos")),
        Some(format::count(backup.finished.len(), "zerado", "zerados")),
        (!backup.anime.is_empty()).then(|| format::count(backup.anime.len(), "anime", "animes")),
        (!backup.manga.is_empty()).then(|| format::count(backup.manga.len(), "mangá", "mangás")),
        (!backup.comics.is_empty())
            .then(|| format::count(backup.comics.len(), "quadrinho", "quadrinhos")),
        (!backup.films.is_empty()).then(|| format::count(backup.films.len(), "filme", "filmes")),
        (!backup.series.is_empty()).then(|| format::count(backup.series.len(), "série", "séries")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let generated = chrono::Local::now();
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Meu catálogo</title><style>{STYLE}</style></head><body><main>\
         <header><h1>Meu catálogo</h1><p>{}</p></header>{body}\
         <footer>Feito pelo Uroboros em {} às {}.</footer></main></body></html>",
        counts.join(" · "),
        generated.format("%d/%m/%Y"),
        generated.format("%H:%M"),
    )
}

/// What was seen to its end, as cards under "<what> em <year>", the latest year and the latest
/// first, and those of no date last.
fn by_year<'a>(
    what: &str,
    seen: impl Iterator<
        Item = (
            Option<NaiveDate>,
            Option<u8>,
            (&'a str, Option<&'a str>, bool),
        ),
    >,
) -> Vec<(String, Vec<String>)> {
    use std::collections::BTreeMap;
    let mut years: BTreeMap<std::cmp::Reverse<i32>, Vec<(NaiveDate, String)>> = BTreeMap::new();
    let mut undated = Vec::new();
    for (finished_on, rating, (title, cover, explicit)) in seen {
        let rating = rating.map(stars);
        match finished_on {
            Some(day) => {
                let line = rating.unwrap_or_else(|| format::date(day));
                let card = cover_card(title, cover, explicit, &line)
                    .replace("<span>", "<span class=\"stars\">");
                let year = std::cmp::Reverse(chrono::Datelike::year(&day));
                years.entry(year).or_default().push((day, card));
            }
            None => undated.push(cover_card(
                title,
                cover,
                explicit,
                &rating.unwrap_or_default(),
            )),
        }
    }
    let mut sections: Vec<(String, Vec<String>)> = (years.into_iter())
        .map(|(std::cmp::Reverse(year), mut cards)| {
            cards.sort_by_key(|card| std::cmp::Reverse(card.0));
            let cards = cards.into_iter().map(|(_, card)| card).collect();
            (format!("{what} em {year}"), cards)
        })
        .collect();
    sections.push((format!("{what} sem data"), undated));
    sections
}

/// "4,5", and "4" for a whole number.
fn decimal(value: f32) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0")
        .map_or_else(|| text.replace('.', ","), str::to_owned)
}

fn quoted(field: &str) -> String {
    if field.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uroboros_shared::{
        BACKUP_VERSION, FinishedEntry, FinishedInput, GameInput, GameStatus, Platform, PlatformGame,
    };

    use super::*;

    fn game(id: i64, title: &str) -> Game {
        let now = Utc::now();
        Game {
            id,
            data: GameInput {
                title: title.into(),
                ..GameInput::default()
            },
            time_to_beat: None,
            created_at: now,
            updated_at: now,
        }
    }

    fn date(day: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(2024, 3, day)
    }

    fn backup() -> Backup {
        let mut outer = game(1, "Outer Wilds");
        outer.data.notes = "Melhor jogo".into();
        outer.data.platform = Some("pc".into());
        let mut zelda = game(2, "Zelda; \"Breath\"");
        zelda.data.status = Some(GameStatus::Playing);
        zelda.data.started_on = date(1);
        let finished = |id, finished_on, rating| FinishedEntry {
            id,
            data: FinishedInput {
                game_id: 1,
                finished_on,
                rating,
                notes: format!("Vez {id}"),
                ..FinishedInput::default()
            },
        };
        let mut steam = PlatformGame::new(Platform::Steam, "753640".into(), "Outer Wilds".into());
        steam.game_id = Some(1);
        steam.playtime_minutes = 150;
        Backup {
            version: BACKUP_VERSION,
            created_at: Utc::now(),
            games: vec![zelda, outer],
            finished: vec![
                finished(2, date(20), Some(10)),
                finished(1, date(10), Some(9)),
            ],
            platform_games: vec![steam],
            hidden_platform_games: Vec::new(),
            account_artwork: Vec::new(),
            collections: Vec::new(),
            up_next: Vec::new(),
            gallery: Vec::new(),
            anime: Vec::new(),
            watched: Vec::new(),
            manga: Vec::new(),
            read: Vec::new(),
            comics: Vec::new(),
            comic_reads: Vec::new(),
            films: Vec::new(),
            film_watches: Vec::new(),
            series: Vec::new(),
            series_watches: Vec::new(),
            desktop: None,
        }
    }

    #[test]
    fn the_page_shows_shelves_and_years_and_escapes_what_it_is_given() {
        let mut page_backup = backup();
        page_backup.games[0].data.title = "Zelda <Breath> & \"Wild\"".into();
        page_backup.games[0].data.cover_url = Some("https://cdn/zelda.png".into());
        page_backup.games[1].data.status = Some(GameStatus::Playing);
        page_backup.games[1].data.cover_url = Some("javascript:alert(1)".into());
        let page = Kind::Html.write(&page_backup).unwrap();
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("Zelda &lt;Breath&gt; &amp; &quot;Wild&quot;"));
        assert!(!page.contains("<Breath>"));
        assert!(page.contains("src=\"https://cdn/zelda.png\""));
        // A link that is not to the web never becomes an image.
        assert!(!page.contains("javascript:"));
        assert!(page.contains("Jogando"));
        assert!(page.contains("Zerados em 2024"));
        assert!(page.contains("★★★★★"));
        assert!(!page.contains("<script"));
    }

    #[test]
    fn lists_each_playthrough_and_each_game_never_finished() {
        let rows = rows(&backup());
        let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(titles, ["Outer Wilds", "Outer Wilds", "Zelda; \"Breath\""]);
        assert_eq!(rows[0].finished_on, date(10));
        assert_eq!(rows[0].stars, Some(4.5));
        assert_eq!(rows[0].hours, Some(2.5));
        assert_eq!(rows[0].notes, "Vez 1\n\nMelhor jogo");
        assert_eq!(rows[1].stars, Some(5.));
        assert_eq!(rows[2].shelf, Some("Jogando"));
        assert_eq!(rows[2].started_on, date(1));
        assert_eq!(rows[2].hours, None);
    }

    #[test]
    fn writes_a_csv_excel_opens_in_portuguese() {
        let text = Kind::Csv.write(&backup()).unwrap();
        let lines: Vec<_> = text.split("\r\n").collect();
        assert!(lines[0].starts_with("\u{feff}Tipo;Título;Estante;Plataforma;Onde jogou;Início"));
        assert!(lines[1].starts_with("Jogo;Outer Wilds;;"));
        assert!(lines[1].contains(";2024-03-10;4,5;;2,5;"));
        assert!(lines[2].contains(";5;"));
        assert!(text.contains("Jogo;\"Zelda; \"\"Breath\"\"\";Jogando;"));
    }

    #[test]
    fn anime_manga_and_comics_come_after_the_games_with_what_was_seen() {
        use uroboros_shared::{
            AnimeFormat, AnimeInput, ComicInput, ComicReadEntry, ComicReadInput, MangaFormat,
            MangaInput, ReadEntry, ReadInput, WatchEntry, WatchInput,
        };
        let now = Utc::now();
        let mut with_media = backup();
        with_media.anime = vec![
            Anime {
                id: 1,
                data: AnimeInput {
                    title: "Mushishi".into(),
                    format: Some(AnimeFormat::Tv),
                    studio: Some("Artland".into()),
                    ..AnimeInput::default()
                },
                created_at: now,
                updated_at: now,
            },
            Anime {
                id: 2,
                data: AnimeInput {
                    title: "Frieren".into(),
                    status: Some(AnimeStatus::Watching),
                    ..AnimeInput::default()
                },
                created_at: now,
                updated_at: now,
            },
        ];
        with_media.watched = vec![WatchEntry {
            id: 1,
            data: WatchInput {
                anime_id: 1,
                finished_on: date(5),
                rating: Some(9),
                ..WatchInput::default()
            },
        }];
        with_media.manga = vec![Manga {
            id: 1,
            data: MangaInput {
                title: "Solo Leveling".into(),
                format: Some(MangaFormat::Manga),
                country: Some("KR".into()),
                ..MangaInput::default()
            },
            created_at: now,
            updated_at: now,
        }];
        with_media.read = vec![ReadEntry {
            id: 1,
            data: ReadInput {
                manga_id: 1,
                finished_on: date(6),
                ..ReadInput::default()
            },
        }];
        with_media.comics = vec![Comic {
            id: 1,
            data: ComicInput {
                title: "Absolute Batman".into(),
                status: Some(ComicStatus::Reading),
                publisher: Some("DC Comics".into()),
                ..ComicInput::default()
            },
            created_at: now,
            updated_at: now,
        }];
        with_media.comic_reads = vec![ComicReadEntry {
            id: 1,
            data: ComicReadInput {
                comic_id: 1,
                finished_on: date(7),
                ..ComicReadInput::default()
            },
        }];
        with_media.films = vec![Film {
            id: 1,
            data: uroboros_shared::FilmInput {
                title: "Matrix".into(),
                status: Some(FilmStatus::Planning),
                ..Default::default()
            },
            created_at: now,
            updated_at: now,
        }];
        with_media.film_watches = vec![uroboros_shared::FilmWatchEntry {
            id: 1,
            data: uroboros_shared::FilmWatchInput {
                film_id: 1,
                finished_on: date(8),
                ..Default::default()
            },
        }];
        with_media.series = vec![Series {
            id: 1,
            data: uroboros_shared::SeriesInput {
                title: "Breaking Bad".into(),
                status: Some(SeriesStatus::Watching),
                network: Some("AMC".into()),
                ..Default::default()
            },
            created_at: now,
            updated_at: now,
        }];
        with_media.series_watches = vec![uroboros_shared::SeriesWatchEntry {
            id: 1,
            data: uroboros_shared::SeriesWatchInput {
                series_id: 1,
                finished_on: date(8),
                ..Default::default()
            },
        }];
        let rows = rows(&with_media);
        let kinds: Vec<(&str, &str)> = rows.iter().map(|r| (r.kind, r.title.as_str())).collect();
        assert_eq!(
            kinds[3..],
            [
                ("Anime", "Frieren"),
                ("Anime", "Mushishi"),
                ("Mangá", "Solo Leveling"),
                ("Quadrinho", "Absolute Batman"),
                ("Filme", "Matrix"),
                ("Série", "Breaking Bad")
            ]
        );
        assert_eq!(rows[3].shelf, Some("Assistindo"));
        assert_eq!((rows[4].stars, rows[4].finished_on), (Some(4.5), date(5)));
        assert_eq!(rows[4].developer.as_deref(), Some("Artland"));
        assert_eq!(rows[5].platform.as_deref(), Some("Manhwa"));
        assert_eq!(rows[6].platform.as_deref(), Some("DC Comics"));
        let page = Kind::Html.write(&with_media).unwrap();
        assert!(page.contains("Animes: Assistindo"));
        assert!(page.contains("Assistidos em 2024"));
        assert!(page.contains("Mangás lidos em 2024"));
        assert!(page.contains("2 animes"));
        assert!(page.contains("Quadrinhos: Lendo"));
        assert!(page.contains("Quadrinhos lidos em 2024"));
        assert!(page.contains("1 quadrinho"));
        assert!(page.contains("Filmes: Quero assistir"));
        assert!(page.contains("Filmes assistidos em 2024"));
        assert!(page.contains("Séries: Assistindo"));
        assert!(page.contains("Séries assistidas em 2024"));
    }

    #[test]
    fn writes_json_with_the_same_fields() {
        let text = Kind::Json.write(&backup()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value[0]["tipo"], "Jogo");
        assert_eq!(value[0]["titulo"], "Outer Wilds");
        assert_eq!(value[0]["termino"], "2024-03-10");
        assert_eq!(value[0]["nota"], 4.5);
        assert_eq!(value[2]["estante"], "Jogando");
    }
}
