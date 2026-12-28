//! Text shown to the user, in Brazilian Portuguese.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc, Weekday};
use uroboros_shared::{
    AccountList, AnimeFormat, AnimeSeason, AnimeStatus, ComicStatus, Completion, DatePrecision,
    FilmStatus, FinishedInput, GameStatus, MangaFormat, MangaStatus, Medium, Platform, Provider,
    Relation, Release, SeriesStatus,
};

use crate::config::Scheme;

pub const MONTHS: [&str; 12] = [
    "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
];

/// When a game comes out, saying no more than the store does.
pub fn release(release: Release) -> String {
    let Some(date) = release.date else {
        return "Sem data".into();
    };
    let month = MONTHS[date.month0() as usize];
    match release.precision {
        DatePrecision::Day => format!("{} {month} {}", date.day(), date.year()),
        DatePrecision::Month => format!("{month} {}", date.year()),
        DatePrecision::Quarter => format!("{}º tri {}", date.month0() / 3 + 1, date.year()),
        DatePrecision::Year => date.year().to_string(),
    }
}

/// When a game not out by `today` comes out: how many days are left when the store gives the day
/// and it is near, else as precisely as the store says.
pub fn until(release: Release, today: NaiveDate) -> String {
    let Some(date) = release.date else {
        return "Em breve".into();
    };
    match (release.precision, (date - today).num_days()) {
        (DatePrecision::Day, ..=0) => "Hoje".into(),
        (DatePrecision::Day, 1) => "Amanhã".into(),
        (DatePrecision::Day, days @ 2..=30) => format!("Em {days} dias"),
        _ => self::release(release),
    }
}

/// The day an episode airs, as it is said in a sentence: "hoje", "sexta", "12 jan".
pub fn air_day(airs_on: NaiveDate, today: NaiveDate) -> String {
    match (airs_on - today).num_days() {
        ..=0 => "hoje".into(),
        1 => "amanhã".into(),
        2..=6 => match airs_on.weekday() {
            Weekday::Mon => "segunda",
            Weekday::Tue => "terça",
            Weekday::Wed => "quarta",
            Weekday::Thu => "quinta",
            Weekday::Fri => "sexta",
            Weekday::Sat => "sábado",
            Weekday::Sun => "domingo",
        }
        .into(),
        _ => format!("{} {}", airs_on.day(), MONTHS[airs_on.month0() as usize]),
    }
}

/// The same with the time: "sexta, 12:30".
pub fn air_time<Tz: TimeZone<Offset: std::fmt::Display>>(
    airs_at: DateTime<Tz>,
    today: NaiveDate,
) -> String {
    let day = air_day(airs_at.date_naive(), today);
    format!("{day}, {}", airs_at.format("%H:%M"))
}

/// Label for one game.
pub fn status(status: GameStatus) -> &'static str {
    match status {
        GameStatus::Playing => "Jogando",
        GameStatus::Ongoing => "Em rotação",
        GameStatus::Backlog => "Backlog",
        GameStatus::Wishlist => "Desejado",
        GameStatus::Paused => "Pausado",
        GameStatus::Dropped => "Largado",
    }
}

pub fn anime_status(status: AnimeStatus) -> &'static str {
    match status {
        AnimeStatus::Watching => "Assistindo",
        AnimeStatus::Planning => "Quero assistir",
        AnimeStatus::Paused => "Pausado",
        AnimeStatus::Dropped => "Abandonado",
    }
}

pub fn anime_format(format: AnimeFormat) -> &'static str {
    match format {
        AnimeFormat::Tv => "TV",
        AnimeFormat::TvShort => "TV curta",
        AnimeFormat::Movie => "Filme",
        AnimeFormat::Special => "Especial",
        AnimeFormat::Ova => "OVA",
        AnimeFormat::Ona => "ONA",
        AnimeFormat::Music => "Clipe",
    }
}

/// The season of the Japanese schedule, as it is said here: "Outono de 2023".
pub fn anime_season(season: AnimeSeason, year: Option<i32>) -> String {
    let name = match season {
        AnimeSeason::Winter => "Inverno",
        AnimeSeason::Spring => "Primavera",
        AnimeSeason::Summer => "Verão",
        AnimeSeason::Fall => "Outono",
    };
    match year {
        Some(year) => format!("{name} de {year}"),
        None => name.to_owned(),
    }
}

/// How far into an anime the user is: "5 de 28 episódios", or of an unknown count.
pub fn episodes(progress: u32, total: Option<u32>) -> String {
    match total {
        Some(total) => format!(
            "{progress} de {}",
            count(total as usize, "episódio", "episódios")
        ),
        None => count(progress as usize, "episódio", "episódios"),
    }
}

pub fn manga_status(status: MangaStatus) -> &'static str {
    match status {
        MangaStatus::Reading => "Lendo",
        MangaStatus::Planning => "Quero ler",
        MangaStatus::Paused => "Pausado",
        MangaStatus::Dropped => "Abandonado",
    }
}

pub fn comic_status(status: ComicStatus) -> &'static str {
    match status {
        ComicStatus::Reading => "Lendo",
        ComicStatus::Planning => "Quero ler",
        ComicStatus::Paused => "Pausado",
        ComicStatus::Dropped => "Abandonado",
    }
}

pub fn film_status(status: FilmStatus) -> &'static str {
    match status {
        FilmStatus::Watching => "Assistindo",
        FilmStatus::Planning => "Quero assistir",
        FilmStatus::Paused => "Pausado",
        FilmStatus::Dropped => "Abandonado",
    }
}

pub fn series_status(status: SeriesStatus) -> &'static str {
    match status {
        SeriesStatus::Watching => "Assistindo",
        SeriesStatus::Planning => "Quero assistir",
        SeriesStatus::Paused => "Pausada",
        SeriesStatus::Dropped => "Abandonada",
    }
}

/// How long a film or an episode is: "45 min", "2h 16min".
pub fn runtime(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}min"),
    }
}

/// What a manga is, with the name its country gives it: a Korean one is a manhwa.
pub fn manga_format(format: MangaFormat, country: Option<&str>) -> &'static str {
    match (format, country) {
        (MangaFormat::Manga, Some("KR")) => "Manhwa",
        (MangaFormat::Manga, Some("CN" | "TW")) => "Manhua",
        (MangaFormat::Manga, _) => "Mangá",
        (MangaFormat::Novel, _) => "Light novel",
        (MangaFormat::OneShot, _) => "One-shot",
    }
}

/// What an anime or a manga is to the one whose page shows it.
pub fn relation(relation: Relation) -> &'static str {
    match relation {
        Relation::Source => "Obra original",
        Relation::Adaptation => "Adaptação",
        Relation::Prequel => "Prequel",
        Relation::Sequel => "Sequel",
        Relation::Parent => "História principal",
        Relation::SideStory => "História paralela",
        Relation::SpinOff => "Spin-off",
        Relation::Alternative => "Versão alternativa",
        Relation::Summary => "Resumo",
        Relation::Compilation => "Compilação",
        Relation::Contains => "Contém",
        Relation::Character => "Personagens em comum",
        Relation::Other => "Outros",
    }
}

/// How far into a manga the user is: "120 de 327 capítulos", or of an unknown count.
pub fn chapters(progress: u32, total: Option<u32>) -> String {
    match total {
        Some(total) => format!(
            "{progress} de {}",
            count(total as usize, "capítulo", "capítulos")
        ),
        None => count(progress as usize, "capítulo", "capítulos"),
    }
}

/// A score of MyAnimeList as it is written here: "9,30".
pub fn score(score: f32) -> String {
    format!("{score:.2}").replace('.', ",")
}

/// A large count in a few characters: "820", "35 mil", "1,2 mi".
pub fn compact(count: u32) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{} mil", count / 1_000),
        _ => format!("{:.1} mi", f64::from(count) / 1_000_000.).replace('.', ","),
    }
}

/// How far into a light novel the user is: "3 de 10 volumes", or of an unknown count.
pub fn volumes(progress: u32, total: Option<u32>) -> String {
    match total {
        Some(total) => format!(
            "{progress} de {}",
            count(total as usize, "volume", "volumes")
        ),
        None => count(progress as usize, "volume", "volumes"),
    }
}

/// How far into a comic the user is: "3 de 12 edições", or of an unknown count.
pub fn issues(progress: u32, total: Option<u32>) -> String {
    match total {
        Some(total) => format!(
            "{progress} de {}",
            count(total as usize, "edição", "edições")
        ),
        None => count(progress as usize, "edição", "edições"),
    }
}

/// How far a playthrough went.
pub fn completion(completion: Completion) -> &'static str {
    match completion {
        Completion::Story => "História",
        Completion::Extras => "História e extras",
        Completion::Full => "100%",
    }
}

/// How the user has a game.
pub fn medium(medium: Medium) -> &'static str {
    match medium {
        Medium::Physical => "Físico",
        Medium::Digital => "Digital",
        Medium::Subscription => "Assinatura",
        Medium::Borrowed => "Emprestado",
    }
}

/// Label for a group of games.
pub fn status_group(status: GameStatus) -> &'static str {
    match status {
        GameStatus::Playing => "Jogando",
        GameStatus::Ongoing => "Em rotação",
        GameStatus::Backlog => "Backlog",
        GameStatus::Wishlist => "Desejados",
        GameStatus::Paused => "Pausados",
        GameStatus::Dropped => "Largados",
    }
}

pub fn provider(provider: Provider) -> &'static str {
    match provider {
        Provider::Igdb => "IGDB",
        Provider::Vndb => "VNDB",
        Provider::Steam => "Steam",
    }
}

pub fn platform(platform: Platform) -> &'static str {
    match platform {
        Platform::Steam => "Steam",
        Platform::Playstation => "PlayStation",
        Platform::Vndb => "VNDB",
    }
}

pub fn scheme(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Carbon => "Carbon Dark",
        Scheme::Purple => "Roxo",
        Scheme::Midnight => "Meia-noite",
        Scheme::Ocean => "Abissal",
        Scheme::Emerald => "Esmeralda",
        Scheme::Crimson => "Carmesim",
        Scheme::Amber => "Âmbar",
        Scheme::Backloggd => "Backloggd",
        Scheme::Sakura => "Sakura",
        Scheme::Neon => "Neon",
        Scheme::Handheld => "Portátil 8-bit",
        Scheme::Arctic => "Ártico",
        Scheme::Oled => "Preto absoluto",
    }
}

pub fn account_list(platform: Platform, list: AccountList) -> &'static str {
    match list {
        AccountList::Library if platform == Platform::Vndb => "Sem situação",
        AccountList::Library => "Na conta",
        AccountList::Playing => "Lendo",
        AccountList::Finished => "Terminados",
        AccountList::Paused => "Pausados",
        AccountList::Dropped => "Largados",
        AccountList::Wishlist => "Lista de desejos",
    }
}

/// An amount in cents as its currency writes it: "R$ 1.234,56" for reais, the code before the
/// number for any other.
pub fn money(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    let prefix = match currency {
        "BRL" => "R$".to_owned(),
        other => other.to_owned(),
    };
    format!("{sign}{prefix} {grouped},{:02}", cents % 100)
}

pub fn plus_tier(tier: uroboros_shared::PlusTier) -> &'static str {
    match tier {
        uroboros_shared::PlusTier::Essential => "Essential",
        uroboros_shared::PlusTier::Extra => "Extra",
        uroboros_shared::PlusTier::Deluxe => "Deluxe",
    }
}

/// "Dezembro de 2026", for a title over what came in a month.
pub fn month_and_year(date: NaiveDate) -> String {
    const MONTHS: [&str; 12] = [
        "Janeiro",
        "Fevereiro",
        "Março",
        "Abril",
        "Maio",
        "Junho",
        "Julho",
        "Agosto",
        "Setembro",
        "Outubro",
        "Novembro",
        "Dezembro",
    ];
    format!("{} de {}", MONTHS[date.month0() as usize], date.year())
}

pub fn date(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

/// "Hoje" or "Ontem". None for any other day.
pub fn recent_day(date: NaiveDate, today: NaiveDate) -> Option<&'static str> {
    match (today - date).num_days() {
        0 => Some("Hoje"),
        1 => Some("Ontem"),
        _ => None,
    }
}

/// Empty input means "no date"; `Err` means the text is not a date. Besides dd/mm/aaaa it takes
/// what a date is pasted as: other separators, a year of two digits, the digits alone, or the
/// year first.
pub fn parse_date(text: &str, today: NaiveDate) -> Result<Option<NaiveDate>, ()> {
    if !text.contains(|c: char| c.is_ascii_digit()) {
        return Ok(None);
    }
    let (text, _) = date_separators(text, 0);
    whole_date(&text, today).map(Some).ok_or(())
}

/// What a date field shows after an edit turned `before` into `after`, with the cursor at
/// `cursor` (a byte offset in `after`), and where its cursor goes.
///
/// Each part of the date is edited on its own: the slashes stay where they are, so clearing the
/// day leaves the month and the year alone. They are typed for the user, a dash or a dot becomes
/// one, and a whole date pasted in another form is written as dd/mm/aaaa. An edit that leaves
/// no date shape behind, such as a third digit in the day, is refused, as a mask would.
pub fn edit_date(before: &str, after: &str, cursor: usize, today: NaiveDate) -> (String, usize) {
    let (mut text, mut cursor) = date_separators(after, cursor);
    // What the edit put in, between what it left the same at either end: a key adds one
    // character, a paste more, even over a date of the same length.
    let common = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|(x, y)| x == y).count();
    let kept = common(&mut before.bytes().zip(after.bytes()));
    let shorter = before.len().min(after.len()) - kept;
    let tail = common(&mut before.bytes().rev().zip(after.bytes().rev())).min(shorter);
    let put_in = after.len() - kept - tail;
    if put_in > 1
        && let Some(pasted) = whole_date(&text, today)
    {
        let text = date(pasted);
        let end = text.len();
        return (text, end);
    }
    // Typing at the end, a third digit opens the next part.
    if put_in == 1 && after.len() > before.len() && cursor == text.len() {
        let parts = text.split('/').count();
        let last = text.rsplit('/').next().unwrap_or_default();
        if parts < 3 && last.len() == 3 && last.chars().all(|c| c.is_ascii_digit()) {
            text.insert(text.len() - 1, '/');
            cursor += 1;
        }
    }
    if !date_shape(&text) && date_shape(before) {
        return (before.to_owned(), kept.min(before.len()));
    }
    (text, cursor)
}

/// A whole date pasted, typed in full or left in the field, as a date.
fn whole_date(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let number = |digits: &str| -> Option<u32> {
        (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    };
    let year = |digits: &str| -> Option<i32> {
        let year = i32::try_from(number(digits)?).ok()?;
        match digits.len() {
            4 => Some(year),
            // A year of two digits is the latest that is not in the future, give or take one.
            2 if 2000 + year <= today.year() + 1 => Some(2000 + year),
            2 => Some(1900 + year),
            _ => None,
        }
    };
    // The day or the month, of one digit or two.
    let short = |digits: &str| (digits.len() <= 2).then(|| number(digits)).flatten();
    let parts: Vec<&str> = text.split('/').collect();
    let (day, month, year) = match parts[..] {
        [y, m, d] if y.len() == 4 => (short(d)?, short(m)?, year(y)?),
        [d, m, y] => (short(d)?, short(m)?, year(y)?),
        [digits] if digits.len() == 8 || digits.len() == 6 => (
            number(&digits[..2])?,
            number(&digits[2..4])?,
            year(&digits[4..])?,
        ),
        _ => return None,
    };
    NaiveDate::from_ymd_opt(year, month, day).filter(|date| date.year() >= 1970)
}

/// The text without spaces and with every separator a slash, and the cursor where it was.
fn date_separators(text: &str, cursor: usize) -> (String, usize) {
    let removed = text
        .char_indices()
        .take_while(|(ix, _)| *ix < cursor)
        .filter(|(_, c)| c.is_whitespace())
        .map(|(_, c)| c.len_utf8())
        .sum::<usize>();
    let text = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if matches!(c, '-' | '.') { '/' } else { c })
        .collect();
    (text, cursor.saturating_sub(removed))
}

/// Whether the text could still become dd/mm/aaaa: digits in at most three parts, of up to two,
/// two and four digits.
fn date_shape(text: &str) -> bool {
    let parts: Vec<&str> = text.split('/').collect();
    parts.len() <= 3
        && parts
            .iter()
            .zip([2, 2, 4])
            .all(|(part, max)| part.len() <= max && part.chars().all(|c| c.is_ascii_digit()))
}

pub fn playtime(minutes: i64) -> String {
    match minutes {
        ..=0 => "Nunca jogado".into(),
        1..=59 => format!("{minutes} min"),
        _ => format!("{} h", minutes / 60),
    }
}

/// How long a session lasted: "45 min", "2 h", "2 h 5 min".
pub fn minutes(minutes: i64) -> String {
    let minutes = minutes.max(0);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A time to beat, to the nearest half hour, as players read it: "12,5 h".
pub fn hours(seconds: u32) -> String {
    let halves = (seconds + 900) / 1800;
    match halves {
        0 => format!("{} min", (seconds + 30) / 60),
        _ if halves.is_multiple_of(2) => format!("{} h", halves / 2),
        _ => format!("{},5 h", halves / 2),
    }
}

/// A size on disk as Windows shows it, in powers of 1024 and with a decimal comma: "22,3 GB".
pub fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    let shown = if unit == 0 || size >= 100.0 {
        format!("{size:.0}")
    } else {
        format!("{size:.1}").replace('.', ",")
    };
    format!("{shown} {}", UNITS[unit])
}

pub fn count(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

/// How long ago something happened: "há 3 h".
pub fn ago(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - then).num_minutes();
    match minutes {
        ..=0 => "agora há pouco".into(),
        1..60 => format!("há {minutes} min"),
        60..1440 => format!("há {} h", minutes / 60),
        1440..43_200 => format!("há {}", days(minutes / 1440)),
        43_200..525_600 => format!("há {}", count((minutes / 43_200) as usize, "mês", "meses")),
        _ => format!("há {}", count((minutes / 525_600) as usize, "ano", "anos")),
    }
}

/// "431.299".
pub fn thousands(number: u32) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

/// Days spent on a playthrough, counting both ends. `None` when the dates are out of order.
pub fn days_between(start: NaiveDate, finish: NaiveDate) -> Option<i64> {
    let days = (finish - start).num_days() + 1;
    (days > 0).then_some(days)
}

/// [`days_between`] the start and the end of a playthrough, when both are known.
pub fn duration(entry: &FinishedInput) -> Option<i64> {
    days_between(entry.started_on?, entry.finished_on?)
}

pub fn days(days: i64) -> String {
    count(days as usize, "dia", "dias")
}

/// Case-insensitive search that ignores the accents of Portuguese and romanised titles.
pub fn matches(title: &str, query: &str) -> bool {
    let query = fold(query.trim());
    query.is_empty() || fold(title).contains(&query)
}

pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ō' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Small words that are common in English and never Portuguese, and the other way round.
const ENGLISH_WORDS: [&str; 20] = [
    "the", "and", "of", "to", "is", "you", "your", "in", "with", "for", "that", "this", "it",
    "are", "on", "an", "from", "be", "by", "their",
];
const PORTUGUESE_WORDS: [&str; 20] = [
    "de", "que", "não", "uma", "um", "com", "para", "é", "os", "do", "da", "dos", "das", "em",
    "na", "seu", "sua", "por", "mais", "você",
];

/// Whether a text reads as English rather than Portuguese, by the small words each uses most. It
/// only decides whether translating the text is offered.
pub fn looks_english(text: &str) -> bool {
    let (mut english, mut portuguese) = (0, 0);
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let word = word.to_lowercase();
        english += usize::from(ENGLISH_WORDS.contains(&word.as_str()));
        portuguese += usize::from(PORTUGUESE_WORDS.contains(&word.as_str()));
    }
    english > portuguese
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_money_as_its_currency_does() {
        assert_eq!(money(9995, "BRL"), "R$ 99,95");
        assert_eq!(money(12_345_678, "BRL"), "R$ 123.456,78");
        assert_eq!(money(5, "BRL"), "R$ 0,05");
        assert_eq!(money(1999, "USD"), "USD 19,99");
    }

    #[test]
    fn shows_how_long_a_session_lasted() {
        assert_eq!(minutes(45), "45 min");
        assert_eq!(minutes(120), "2 h");
        assert_eq!(minutes(125), "2 h 5 min");
    }

    #[test]
    fn shows_sizes_on_disk() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(23_972_777_816), "22,3 GB");
        assert_eq!(bytes(150 * 1024 * 1024), "150 MB");
    }

    #[test]
    fn tells_english_from_portuguese() {
        assert!(looks_english(
            "Explore a vast ruined kingdom of insects and heroes. Descend into the world of Hallownest."
        ));
        assert!(!looks_english(
            "Explore um vasto reino em ruínas de insetos e heróis. Desça ao mundo de Hallownest."
        ));
        assert!(
            !looks_english("Hollow Knight"),
            "a name alone is no reason to translate"
        );
    }

    #[test]
    fn separates_thousands() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(431), "431");
        assert_eq!(thousands(12_345), "12.345");
        assert_eq!(thousands(1_431_299), "1.431.299");
    }

    #[test]
    fn tells_how_long_ago() {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let before = |minutes| ago(now - chrono::Duration::minutes(minutes), now);
        assert_eq!(before(0), "agora há pouco");
        assert_eq!(before(59), "há 59 min");
        assert_eq!(before(60), "há 1 h");
        assert_eq!(before(1440), "há 1 dia");
        assert_eq!(before(60 * 24 * 65), "há 2 meses");
        assert_eq!(before(60 * 24 * 364), "há 12 meses");
        assert_eq!(before(60 * 24 * 365), "há 1 ano");
    }

    #[test]
    fn parses_dates() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let parse = |text| parse_date(text, today);
        let day = |y, m, d| Ok(NaiveDate::from_ymd_opt(y, m, d));
        assert_eq!(parse(""), Ok(None));
        assert_eq!(parse("__/__/____"), Ok(None));
        assert_eq!(parse("05/12/2026"), day(2026, 12, 5));
        assert_eq!(parse("25-07-26"), day(2026, 7, 25));
        assert_eq!(parse(" 25.07.2026 "), day(2026, 7, 25));
        assert_eq!(parse("5/7/98"), day(1998, 7, 5));
        assert_eq!(parse("2026-07-25"), day(2026, 7, 25));
        assert_eq!(parse("25072026"), day(2026, 7, 25));
        assert_eq!(parse("250726"), day(2026, 7, 25));
        assert_eq!(parse("01/01/27"), day(2027, 1, 1));
        assert_eq!(parse("31/02/2026"), Err(()));
        assert_eq!(parse("05/12"), Err(()));
        assert_eq!(parse("05/12/202"), Err(()));
        assert_eq!(parse("01/01/1969"), Err(()));
    }

    #[test]
    fn edits_dates_part_by_part() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let edit = |before, after: &str, cursor| edit_date(before, after, cursor, today);
        let shown = |text: &str, cursor| (text.to_owned(), cursor);

        // Pasted whole, in any form.
        assert_eq!(edit("", "25-07-26", 8), shown("25/07/2026", 10));
        assert_eq!(
            edit("01/01/2020", "2026-07-25", 10),
            shown("25/07/2026", 10)
        );
        // Typed, the slashes come by themselves and a dash becomes one.
        assert_eq!(edit("02", "021", 3), shown("02/1", 4));
        assert_eq!(edit("02/12", "02/122", 6), shown("02/12/2", 7));
        assert_eq!(edit("02", "02-", 3), shown("02/", 3));
        // Clearing the day keeps the rest, and the day is typed again in its place.
        assert_eq!(edit("02/12/2026", "/12/2026", 0), shown("/12/2026", 0));
        assert_eq!(edit("/12/2026", "0/12/2026", 1), shown("0/12/2026", 1));
        assert_eq!(edit("0/12/2026", "05/12/2026", 2), shown("05/12/2026", 2));
        assert_eq!(edit("02/12/2026", "5/12/2026", 1), shown("5/12/2026", 1));
        // A digit too many, or a letter, is refused.
        assert_eq!(edit("02/12/2026", "025/12/2026", 3), shown("02/12/2026", 2));
        assert_eq!(
            edit("02/12/2026", "02/12/20261", 11),
            shown("02/12/2026", 10)
        );
        assert_eq!(edit("02/12", "02/12a", 6), shown("02/12", 5));
        // A year typed by hand is not finished at two digits.
        assert_eq!(edit("25/07/2", "25/07/20", 8), shown("25/07/20", 8));
    }

    #[test]
    fn counts_days_and_rejects_reversed_dates() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 1, d).unwrap();
        assert_eq!(days_between(day(1), day(1)), Some(1));
        assert_eq!(days_between(day(1), day(7)), Some(7));
        assert_eq!(days_between(day(7), day(1)), None);
    }

    #[test]
    fn rounds_times_to_beat_to_half_hours() {
        assert_eq!(hours(600), "10 min");
        assert_eq!(hours(36000), "10 h");
        assert_eq!(hours(37800), "10,5 h");
        assert_eq!(hours(38600), "10,5 h");
        assert_eq!(hours(39000), "11 h");
    }

    #[test]
    fn search_ignores_case_and_accents() {
        assert!(matches("ABZÛ", "abzu"));
        assert!(matches("心霊物件 | Haunted Property", "心霊"));
        assert!(!matches("Stray", "strays"));
    }

    #[test]
    fn names_the_day_an_episode_airs() {
        // A Thursday.
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let said = |days| air_day(today + chrono::TimeDelta::days(days), today);
        assert_eq!(said(0), "hoje");
        assert_eq!(said(1), "amanhã");
        assert_eq!(said(2), "sábado");
        assert_eq!(said(6), "quarta");
        // The same weekday would be read as today's.
        assert_eq!(said(7), "31 dez");
        let airs_at = Utc.with_ymd_and_hms(2026, 12, 25, 15, 5, 0).unwrap();
        assert_eq!(air_time(airs_at, today), "amanhã, 15:05");
    }

    #[test]
    fn says_no_more_of_a_release_than_the_store() {
        let date = NaiveDate::from_ymd_opt(2027, 5, 20).unwrap();
        let within = |precision| Release::within(date, precision);
        assert_eq!(release(within(DatePrecision::Day)), "20 mai 2027");
        assert_eq!(release(within(DatePrecision::Month)), "mai 2027");
        assert_eq!(release(within(DatePrecision::Quarter)), "2º tri 2027");
        assert_eq!(release(within(DatePrecision::Year)), "2027");
        assert_eq!(release(Release::coming()), "Sem data");
    }
}
