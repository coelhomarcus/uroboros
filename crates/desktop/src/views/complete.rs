//! Looking up what a work of the catalogue is missing, for the search of many at once in the
//! settings. What it already has stays: the user may have chosen it.
//!
//! One a site describes is asked for by its id there. One typed by hand is looked for by its title,
//! and only a single one of that very title is taken for it.

use chrono::Datelike as _;
use uroboros_shared::{MediaKind, MediaSource};

use super::{
    media::{self, Input as _, Media},
    media_search::Works,
    search_panel::Finds as _,
};
use crate::{
    edit::Edit,
    format,
    state::{Search, flatten},
};

pub fn game(id: i64) -> Search {
    Box::new(move |api, cx| {
        let request = api.spawn(move |api| async move { api.match_game(id).await });
        cx.spawn(async move |_, _| {
            let game = flatten(request.await).ok()?.game?;
            Some(Edit::Game(Box::new(game)))
        })
    })
}

pub fn media(kind: MediaKind, id: i64) -> Search {
    media::of_kind!(kind, M => of::<M>(id))
}

fn of<M: Media>(id: i64) -> Search {
    Box::new(move |api, cx| {
        let api = api.clone();
        cx.spawn(async move |this, cx| {
            let (mine, source) = this
                .read_with(cx, |state, _| {
                    let mine = M::find(state, id)?.data().clone();
                    Some((mine, Works::<M>::usual(state)))
                })
                .ok()??;
            let is_linked = mine.fields().is_linked();
            let request = api.spawn(move |api| async move {
                if is_linked {
                    return M::look_up(api, mine.fields().on_sites()).await.map(Some);
                }
                let title = mine.fields().title.clone();
                let results = M::search(api.clone(), source, title).await?;
                Ok(match the_one::<M>(&mine, results) {
                    Some(found) => Some(M::complete(api, found).await),
                    None => None,
                })
            });
            let found = flatten(request.await).ok()??;
            let input = this
                .update(cx, |state, _| {
                    // As it is now: looking it up took seconds, in which the user went on.
                    let mine = M::find(state, id)?.data().clone();
                    let is_another = !mine.fields().is_linked()
                        && media::known::<M>(state, found.fields().on_sites()).is_some();
                    let input = completed::<M>(&mine, found);
                    (!is_another && input != mine && state.start_saving(M::KIND, id))
                        .then_some(input)
                })
                .ok()??;
            let saved = flatten(api.spawn(move |api| M::update(api, id, input)).await);
            this.update(cx, |state, _| state.done_saving(M::KIND, id))
                .ok();
            saved.ok().map(Into::into)
        })
    })
}

/// What a site says of `mine`, under what `mine` already says.
fn completed<M: Media>(mine: &M::Input, mut found: M::Input) -> M::Input {
    let counts: Vec<Option<u32>> = (M::counts(mine).into_iter())
        .zip(M::counts(&found))
        .map(|((_, mine), (_, found))| mine.or(found))
        .collect();
    M::set_counts(&mut found, &counts);
    let total = M::total(&found);
    found.keep(mine, total);
    let kept = mine.fields();
    let fields = found.fields_mut();
    fields.title.clone_from(kept.title);
    if let Some(cover) = kept.cover_url {
        *fields.cover_url = Some(cover.clone());
        *fields.cover_explicit = kept.cover_explicit;
    }
    if let Some(banner) = kept.banner_url {
        *fields.banner_url = Some(banner.clone());
    }
    if let Some(summary) = kept.summary {
        *fields.summary = Some(summary.clone());
    }
    found
}

/// The only one of `results` with the title of `mine` and, when both say it, the same year. `None` with more than one: which it is, only the user knows.
fn the_one<M: Media>(mine: &M::Input, results: Vec<(MediaSource, M::Input)>) -> Option<M::Input> {
    let title = format::fold(mine.fields().title);
    let year = |input: &M::Input| M::released_on(input).map(|date| date.year());
    let mut same = results.into_iter().map(|(_, input)| input).filter(|input| {
        let fields = input.fields();
        let titles = [Some(fields.title), fields.title_romaji, fields.title_native];
        (titles.into_iter().flatten()).any(|other| format::fold(other) == title)
            && (year(input).is_none() || year(mine).is_none() || year(input) == year(mine))
    });
    let found = same.next()?;
    same.next().is_none().then_some(found)
}

#[cfg(test)]
mod tests {
    use uroboros_shared::{Anime, AnimeInput, AnimeStatus, MediaSource};

    use super::{completed, the_one};

    fn anime(title: &str) -> AnimeInput {
        AnimeInput {
            title: title.into(),
            ..AnimeInput::default()
        }
    }

    #[test]
    fn fills_only_what_is_missing() {
        let mine = AnimeInput {
            cover_url: Some("mine".into()),
            episodes: Some(12),
            progress: 5,
            status: Some(AnimeStatus::Watching),
            notes: "bom".into(),
            ..anime("Do meu jeito")
        };
        let site = AnimeInput {
            cover_url: Some("site".into()),
            banner_url: Some("banner".into()),
            summary: Some("about".into()),
            episodes: Some(24),
            mal_id: Some(1),
            genres: vec!["Drama".into()],
            ..anime("As the site calls it")
        };
        let filled = completed::<Anime>(&mine, site.clone());
        assert_eq!(filled.title, "Do meu jeito");
        assert_eq!(filled.cover_url.as_deref(), Some("mine"));
        assert_eq!(filled.banner_url.as_deref(), Some("banner"));
        assert_eq!(filled.summary.as_deref(), Some("about"));
        assert_eq!((filled.episodes, filled.progress), (Some(12), 5));
        assert_eq!(filled.status, Some(AnimeStatus::Watching));
        assert_eq!(filled.notes, "bom");
        assert_eq!(filled.mal_id, Some(1));
        // Looked up again, there is nothing else to save.
        assert_eq!(completed::<Anime>(&filled, site), filled);
    }

    #[test]
    fn takes_only_the_one_of_that_title() {
        let on = |input| (MediaSource::Mal, input);
        let mine = anime("Mushishi");
        let romaji = AnimeInput {
            title_romaji: Some("MUSHISHI".into()),
            mal_id: Some(457),
            ..anime("Mushi-Shi")
        };
        let results = vec![on(romaji.clone()), on(anime("Mushishi Zoku Shou"))];
        assert_eq!(the_one::<Anime>(&mine, results), Some(romaji.clone()));
        let two = vec![on(romaji.clone()), on(anime("Mushishi"))];
        assert_eq!(the_one::<Anime>(&mine, two), None);
        assert_eq!(the_one::<Anime>(&mine, vec![]), None);
    }
}
