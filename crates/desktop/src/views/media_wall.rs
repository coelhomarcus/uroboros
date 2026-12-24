//! The anime, or the manga: the whole catalogue of them on one page, as a wall of covers, laid out as
//! the diary of the games. Its tabs are the shelves.

use std::{cmp::Reverse, collections::HashMap, marker::PhantomData};

use chrono::Datelike as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, VirtualListScrollHandle, h_flex,
    input::{Input as InputField, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

use super::media::{Input as _, Media, Sort};
use crate::{
    format,
    nav::{MediaShelf, Route},
    state::{AppState, Phase},
    views::{
        add_media::AddMedia,
        game_form::text_input,
        page_head,
        tiles::{self, Group, Head, PAGE_PADDING, Tile},
    },
    widgets::{Button, Glassy as _, empty_state, layout_toggle, sort_menu, tab, tab_bar},
};

/// The shelf in sight, when the page of the anime or the manga is on one.
pub fn shelf_in_sight(cx: &App) -> Option<MediaShelf> {
    match AppState::get(cx).route {
        Route::AnimeShelf(shelf) | Route::MangaShelf(shelf) => Some(shelf),
        _ => None,
    }
}

pub struct MediaWall<M> {
    search: Entity<InputState>,
    /// The order chosen for each shelf.
    sorts: Vec<(Option<MediaShelf>, Sort)>,
    scroll: VirtualListScrollHandle,
    /// The shelf on screen, to start each one at its top.
    shown: Option<MediaShelf>,
    _search_changed: Subscription,
    _of: PhantomData<M>,
}

impl<M: Media> MediaWall<M> {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = text_input("", M::TEXT.search, window, cx);
        Self {
            _search_changed: cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }),
            search,
            sorts: Vec::new(),
            scroll: crate::nav::scroll_of(M::HOME, cx).into(),
            shown: None,
            _of: PhantomData,
        }
    }

    fn sort_of(&self, shelf: Option<MediaShelf>) -> Sort {
        let sorts = M::TEXT.sorts.of(shelf);
        (self.sorts.iter())
            .find(|(other, _)| *other == shelf)
            .map(|(_, sort)| *sort)
            .filter(|sort| sorts.iter().any(|(other, _, _)| other == sort))
            .unwrap_or(sorts[0].0)
    }

    fn set_sort(&mut self, shelf: Option<MediaShelf>, sort: Sort, cx: &mut Context<Self>) {
        self.sorts.retain(|(other, _)| *other != shelf);
        self.sorts.push((shelf, sort));
        cx.notify();
    }

    /// What is on screen, and how many each shelf has with the search, "Todos" first.
    fn shelve(
        &self,
        shelf: Option<MediaShelf>,
        cx: &App,
    ) -> (Vec<Group>, Vec<(Option<MediaShelf>, usize)>) {
        let state = AppState::get(cx);
        let query = self.search.read(cx).value();
        let found: Vec<&M> = (M::all(&state.library).iter())
            .filter(|work| is_found(*work, &query))
            .collect();
        let entries = M::entries(&state.library);
        let records = Records::<M>::of(entries);
        let holds = |shelf: MediaShelf, work: &M| {
            shelf.holds(work.data().shelf(), records.latest.contains_key(&work.id()))
        };
        let by_id: HashMap<i64, &M> = found.iter().map(|work| (work.id(), *work)).collect();
        let done: Vec<(&M::Entry, &M)> = (entries.iter())
            .filter_map(|entry| Some((entry, *by_id.get(&M::seen(entry).work)?)))
            .collect();

        let mut counts = vec![(None, found.len())];
        counts.extend(MediaShelf::ALL.map(|shelf| {
            let count = match shelf {
                // Each time counts here, as it has a cover of its own.
                MediaShelf::Done => done.len(),
                _ => found.iter().filter(|work| holds(shelf, work)).count(),
            };
            (Some(shelf), count)
        }));

        let sort = self.sort_of(shelf);
        let groups = if shelf == Some(MediaShelf::Done) {
            done_groups(done, sort, &records)
        } else {
            let mut shown: Vec<&M> = match shelf {
                None => found,
                Some(shelf) => found
                    .into_iter()
                    .filter(|work| holds(shelf, work))
                    .collect(),
            };
            sort_works(&mut shown, sort, &records);
            let tiles = (shown.into_iter())
                .map(|work| {
                    let latest = records.latest.get(&work.id()).copied();
                    Tile::media(work, latest, shelf.is_none())
                })
                .collect();
            vec![Group::untitled(tiles)]
        };
        let groups = (groups.into_iter())
            .filter(|group| !group.tiles.is_empty())
            .collect();
        (groups, counts)
    }

    /// The shelves and what orders them.
    fn head(
        &self,
        shelf: Option<MediaShelf>,
        counts: &[(Option<MediaShelf>, usize)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let left = h_flex().flex_none().gap_2().child(
            div().w(px(230.)).child(
                InputField::new(&self.search)
                    .prefix(Icon::new(IconName::Search).size_4())
                    .cleanable(true),
            ),
        );
        let view = cx.entity().downgrade();
        let right = h_flex()
            .flex_none()
            .gap_2()
            .child(sort_menu(
                M::TEXT.sorts.of(shelf),
                self.sort_of(shelf),
                move |sort, cx| {
                    view.update(cx, |view, cx| view.set_sort(shelf, sort, cx))
                        .ok();
                },
            ))
            .child(layout_toggle(cx));
        page_head::layout(
            shelves::<M>(shelf, counts),
            Some(action::<M>(cx)),
            page_head::filters(left, right),
        )
    }

    fn nothing(&self, shelf: Option<MediaShelf>, cx: &mut Context<Self>) -> Div {
        let state = AppState::get(cx);
        let name = M::GROUP.names().0;
        if M::all(&state.library).is_empty() {
            return empty_state(
                M::GROUP.icon(),
                format!("Nenhum {name} ainda"),
                M::TEXT.no_catalogue,
            )
            .child(
                Button::new("add-first")
                    .accented()
                    .mt_2()
                    .icon(IconName::Plus)
                    .label(format!("Adicionar {name}"))
                    .on_click(|_, window, cx| AddMedia::<M>::open(None, window, cx)),
            );
        }
        if !self.search.read(cx).value().trim().is_empty() {
            return empty_state(
                IconName::Search,
                "Nada encontrado",
                format!("Nenhum {name} daqui tem esse nome."),
            )
            .child(
                Button::new("clear-search")
                    .glassy()
                    .mt_2()
                    .label("Limpar busca")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    })),
            );
        }
        let (title, text) = match shelf {
            Some(MediaShelf::Done) => (
                format!("Nenhum {name} {}", M::GROUP.done().0),
                M::TEXT.how_done.to_owned(),
            ),
            Some(shelf) => (
                shelf.title(M::KIND).to_owned(),
                format!(
                    "Nenhum {name} está aqui agora. A situação de um {name} muda na página dele."
                ),
            ),
            None => ("Nada aqui".to_owned(), String::new()),
        };
        empty_state(M::GROUP.icon(), title, text)
    }
}

/// Whether it goes by a name like the one searched for, in any of its titles.
fn is_found<M: Media>(work: &M, query: &str) -> bool {
    let data = work.data().fields();
    query.trim().is_empty()
        || [Some(data.title), data.title_romaji, data.title_native]
            .into_iter()
            .flatten()
            .any(|title| format::matches(title, query))
}

/// The times those of the catalogue were seen to their end: the latest of each, and which time each
/// one was.
struct Records<'a, M: Media> {
    latest: HashMap<i64, &'a M::Entry>,
    /// 2 for the second time something was seen, and so on, by the id of the record.
    times: HashMap<i64, usize>,
}

impl<'a, M: Media> Records<'a, M> {
    /// `entries` come the latest first.
    fn of(entries: &'a [M::Entry]) -> Self {
        let mut latest = HashMap::new();
        for entry in entries {
            latest.entry(M::seen(entry).work).or_insert(entry);
        }
        let mut seen: HashMap<i64, usize> = HashMap::new();
        let times = (entries.iter().rev())
            .map(|entry| {
                let entry = M::seen(entry);
                let time = seen.entry(entry.work).or_default();
                *time += 1;
                (entry.id, *time)
            })
            .collect();
        Self { latest, times }
    }
}

fn sort_works<M: Media>(works: &mut [&M], sort: Sort, records: &Records<M>) {
    let name = |work: &&M| format::fold(work.data().fields().title);
    let latest = |work: &&M| records.latest.get(&work.id()).map(|entry| M::seen(entry));
    match sort {
        Sort::Added => works.sort_by_key(|work| Reverse(work.created_at())),
        Sort::Updated => works.sort_by_key(|work| Reverse(work.updated_at())),
        Sort::Title => works.sort_by_cached_key(name),
        Sort::Released => works.sort_by_key(|work| Reverse(M::released_on(work.data()))),
        Sort::Rating => works.sort_by_key(|work| Reverse(latest(work).and_then(|e| e.rating))),
        Sort::Done => works.sort_by_cached_key(|work| {
            let on = latest(work).and_then(|entry| entry.finished_on);
            (on.is_none(), Reverse(on), name(work))
        }),
    }
}

/// Every time one was seen, under its year while they are in order of time.
fn done_groups<M: Media>(
    mut done: Vec<(&M::Entry, &M)>,
    sort: Sort,
    records: &Records<M>,
) -> Vec<Group> {
    let name = |work: &M| format::fold(work.data().fields().title);
    match sort {
        Sort::Rating => done.sort_by_key(|(entry, _)| Reverse(M::seen(entry).rating)),
        Sort::Title => done.sort_by_cached_key(|(_, work)| name(work)),
        // The latest first, as they come; those with no date, by name.
        Sort::Done => done.sort_by_cached_key(|(entry, work)| {
            let on = M::seen(entry).finished_on;
            let name = match on {
                Some(_) => String::new(),
                None => name(work),
            };
            (on.is_none(), Reverse(on), name)
        }),
        _ => {}
    }
    let tile = |(entry, work): (&M::Entry, &M)| {
        let time = records.times.get(&M::seen(entry).id).copied().unwrap_or(1);
        Tile::seen(work, entry, time)
    };
    if sort != Sort::Done {
        return vec![Group::untitled(done.into_iter().map(tile).collect())];
    }
    let mut years: Vec<(Option<i32>, Vec<Tile>)> = Vec::new();
    for pair in done {
        let year = M::seen(pair.0).finished_on.map(|on| on.year());
        match years.iter_mut().find(|(other, _)| *other == year) {
            Some((_, tiles)) => tiles.push(tile(pair)),
            None => years.push((year, vec![tile(pair)])),
        }
    }
    // Nobody remembers when, last.
    years.sort_by_key(|(year, _)| year.is_none());
    (years.into_iter())
        .map(|(year, tiles)| Group {
            title: Some(year.map_or("Sem data".into(), |year| year.to_string().into())),
            tiles,
        })
        .collect()
}

/// What the page leads with, at the right of its tabs: adding one.
fn action<M: Media>(cx: &App) -> AnyElement {
    let is_ready = AppState::get(cx).phase == Phase::Ready;
    Button::new("add-media")
        .accented()
        .icon(IconName::Plus)
        .label(format!("Adicionar {}", M::GROUP.names().0))
        .disabled(!is_ready)
        .on_click(|_, window, cx| {
            AddMedia::<M>::open(shelf_in_sight(cx), window, cx);
        })
        .into_any_element()
}

/// A tab for each shelf. Those few use are only there with something on them.
fn shelves<M: Media>(current: Option<MediaShelf>, counts: &[(Option<MediaShelf>, usize)]) -> Div {
    let mut active = None;
    let mut index = 0;
    let tabs: Vec<_> = (counts.iter())
        .filter_map(|&(shelf, count)| {
            let is_current = shelf == current;
            let is_rare = matches!(
                shelf,
                Some(MediaShelf::Paused | MediaShelf::Dropped | MediaShelf::NoStatus)
            );
            if !is_current && is_rare && count == 0 {
                return None;
            }
            if is_current {
                active = Some(index);
            }
            index += 1;
            let title = shelf.map_or("Todos", |shelf| shelf.title(M::KIND));
            let target = shelf.map_or(M::HOME, M::on_shelf);
            Some(
                tab(title, None, title, Some(count.to_string()), is_current)
                    .on_click(move |_, _, cx| AppState::navigate(target, cx)),
            )
        })
        .collect();
    tab_bar(active, tabs)
}

impl<M: Media> Render for MediaWall<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shelf = shelf_in_sight(cx);
        if std::mem::replace(&mut self.shown, shelf) != shelf {
            self.scroll.set_offset(Point::default());
        }
        let (groups, counts) = self.shelve(shelf, cx);
        if groups.is_empty() {
            let head = self.head(shelf, &counts, cx);
            return v_flex()
                .size_full()
                .child(div().flex_none().px(PAGE_PADDING).child(head))
                .child(self.nothing(shelf, cx))
                .into_any_element();
        }
        let head = Head {
            query: self.search.read(cx).value(),
            height: page_head::height(1),
            gap: page_head::END,
            draw: Box::new(move |this: &mut Self, cx| this.head(shelf, &counts, cx)),
        };
        tiles::wall(cx.entity(), head, groups, &self.scroll, window, cx).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, NaiveDate};
    use uroboros_shared::{
        Anime, AnimeInput, Manga, MangaInput, ReadEntry, ReadInput, WatchEntry, WatchInput,
    };

    use super::{Media, Records, Sort, is_found, sort_works};

    fn anime(id: i64, title: &str, romaji: Option<&str>) -> Anime {
        Anime {
            id,
            data: AnimeInput {
                title: title.into(),
                title_romaji: romaji.map(str::to_owned),
                ..AnimeInput::default()
            },
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        }
    }

    fn manga(id: i64, title: &str, romaji: Option<&str>) -> Manga {
        Manga {
            id,
            data: MangaInput {
                title: title.into(),
                title_romaji: romaji.map(str::to_owned),
                ..MangaInput::default()
            },
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        }
    }

    fn watch(id: i64, anime_id: i64, day: u32) -> WatchEntry {
        WatchEntry {
            id,
            data: WatchInput {
                anime_id,
                finished_on: NaiveDate::from_ymd_opt(2026, 1, day),
                ..WatchInput::default()
            },
        }
    }

    fn read(id: i64, manga_id: i64, day: u32) -> ReadEntry {
        ReadEntry {
            id,
            data: ReadInput {
                manga_id,
                finished_on: NaiveDate::from_ymd_opt(2026, 1, day),
                ..ReadInput::default()
            },
        }
    }

    /// Of three records, the latest first as the library has them: the first and the last are of 1.
    fn each_record_knows_which_time_it_was<M: Media>(entries: &[M::Entry]) {
        let records = Records::<M>::of(entries);
        assert_eq!(M::seen(records.latest[&1]).id, 3);
        let time = |id: i64| records.times[&id];
        assert_eq!((time(1), time(3), time(2)), (1, 2, 1));
    }

    #[test]
    fn each_time_seen_knows_which_it_was() {
        each_record_knows_which_time_it_was::<Anime>(&[
            watch(3, 1, 20),
            watch(2, 2, 10),
            watch(1, 1, 5),
        ]);
        each_record_knows_which_time_it_was::<Manga>(&[
            read(3, 1, 20),
            read(2, 2, 10),
            read(1, 1, 5),
        ]);
    }

    #[test]
    fn each_is_found_by_any_of_its_titles() {
        let frieren = anime(
            1,
            "Frieren: Beyond Journey's End",
            Some("Sousou no Frieren"),
        );
        assert!(is_found(&frieren, "sousou") && is_found(&frieren, "journey"));
        assert!(is_found(&frieren, " ") && !is_found(&frieren, "naruto"));
        let gluttony = manga(1, "Berserk of Gluttony", Some("Boushoku no Berserk"));
        assert!(is_found(&gluttony, "boushoku") && is_found(&gluttony, "gluttony"));
        assert!(is_found(&gluttony, " ") && !is_found(&gluttony, "naruto"));
    }

    fn sorted<M: Media>(works: &[M], entries: &[M::Entry]) -> Vec<String> {
        let mut sorted: Vec<&M> = works.iter().collect();
        sort_works(&mut sorted, Sort::Done, &Records::of(entries));
        (sorted.iter())
            .map(|work| {
                super::super::media::Input::fields(work.data())
                    .title
                    .clone()
            })
            .collect()
    }

    #[test]
    fn the_latest_seen_come_first_and_the_rest_by_name() {
        let titles = [(1, "Zetman"), (2, "Bebop"), (3, "Akira"), (4, "Monster")];
        let expected = ["Monster", "Bebop", "Akira", "Zetman"];
        // Monster on the 20th, Bebop on the 5th; Zetman and Akira never.
        let all = titles.map(|(id, title)| anime(id, title, None));
        assert_eq!(sorted(&all, &[watch(10, 4, 20), watch(11, 2, 5)]), expected);
        let all = titles.map(|(id, title)| manga(id, title, None));
        assert_eq!(sorted(&all, &[read(10, 4, 20), read(11, 2, 5)]), expected);
    }
}
