//! The catalogue as a plain list to keep or open in a spreadsheet: one line for each time a game was
//! finished, and one for each game never finished. Or as a page to open in a browser and show, with
//! the covers. Unlike a backup, nothing reads them back.

use std::collections::HashMap;

use anyhow::Result;
use chrono::NaiveDate;
use serde::Serialize;
use uroboros_shared::{Backup, Game};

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
    #[serde(rename = "jogo")]
    pub title: String,
    #[serde(rename = "estante")]
    pub shelf: Option<&'static str>,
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
    #[serde(rename = "desenvolvedora")]
    pub developer: Option<String>,
    #[serde(rename = "lancamento")]
    pub release_date: Option<NaiveDate>,
    #[serde(rename = "generos")]
    pub genres: Vec<String>,
    #[serde(rename = "anotacoes")]
    pub notes: String,
}

const HEADER: [&str; 13] = [
    "Jogo",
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
    rows.sort_by(|a, b| {
        (a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then(a.finished_on.cmp(&b.finished_on))
    });
    rows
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
    let title = escaped(&game.data.title);
    let cover = (game.data.cover_url.as_deref())
        .filter(|url| !game.data.cover_explicit && url.starts_with("https://"))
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
    let generated = chrono::Local::now();
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Meus jogos</title><style>{STYLE}</style></head><body><main>\
         <header><h1>Meus jogos</h1><p>{} · {}</p></header>{body}\
         <footer>Feito pelo Uroboros em {} às {}.</footer></main></body></html>",
        format::count(backup.games.len(), "jogo", "jogos"),
        format::count(backup.finished.len(), "zerado", "zerados"),
        generated.format("%d/%m/%Y"),
        generated.format("%H:%M"),
    )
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
        assert!(lines[0].starts_with("\u{feff}Jogo;Estante;Plataforma;Onde jogou;Início"));
        assert!(lines[1].starts_with("Outer Wilds;;"));
        assert!(lines[1].contains(";2024-03-10;4,5;;2,5;"));
        assert!(lines[2].contains(";5;"));
        assert!(text.contains("\"Zelda; \"\"Breath\"\"\";Jogando;"));
    }

    #[test]
    fn writes_json_with_the_same_fields() {
        let text = Kind::Json.write(&backup()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value[0]["jogo"], "Outer Wilds");
        assert_eq!(value[0]["termino"], "2024-03-10");
        assert_eq!(value[0]["nota"], 4.5);
        assert_eq!(value[2]["estante"], "Jogando");
    }
}
