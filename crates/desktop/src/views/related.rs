//! What is tied to an anime or a manga, on its page, as MyAnimeList shows it: what it was made from,
//! what was made from it, what comes before and after, and the rest by what it is. One enters the
//! catalogue only with a click.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{MediaKind, MediaStage, RelatedWork, Relation, Release, WorkFormat};

use super::media::{self, Input as _, Media, of_kind, stand};
use crate::{
    api::OnSites,
    format,
    nav::MediaShelf,
    state::{AppState, Loaded, RelationsOf, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::tiles::{Shelf, Tile},
    widgets::{Button, Glassy as _, panel, section_heading, section_row, section_title},
};

const TITLE: &str = "Obras relacionadas";
const NARROWEST: Pixels = px(126.);
const GAP: Pixels = px(16.);
const LINE_GAP: Pixels = px(20.);

/// None while AniList does not answer, and when nothing is tied to it.
pub fn section(of: RelationsOf, width: Pixels, window: &mut Window, cx: &mut App) -> Option<Div> {
    let (_, anilist_id, mal_id) = of;
    if anilist_id.is_none() && mal_id.is_none() {
        return None;
    }
    let ask = move |cx: &mut App| {
        AppState::global(cx).update(cx, |state, cx| state.load_relations(of, cx));
    };
    let works = match AppState::get(cx)
        .relations
        .get(&of)
        .map(|known| &known.works)
    {
        // Not asked yet, such as when it was linked with the page open.
        None => {
            cx.defer(ask);
            return None;
        }
        Some(Loaded::Pending) => return None,
        Some(Loaded::Failed(why)) => return Some(failed(why.clone(), ask)),
        Some(Loaded::Ready(works)) if works.is_empty() => return None,
        Some(Loaded::Ready(works)) => works.clone(),
    };
    let key = SharedString::from(format!("related-{of:?}"));
    let open = window.use_keyed_state(key, cx, |_, _| false);
    let is_open = *open.read(cx);

    let columns = ((width + GAP) / (NARROWEST + GAP)).floor().max(2.);
    let cover = ((width + GAP) / columns - GAP).floor();
    let few = few(&works, columns as usize);
    let count = works.len();
    let shown = if is_open { count } else { few };
    let tiles: Vec<AnyElement> = (works.into_iter().take(shown))
        .map(|work| {
            let state = AppState::get(cx);
            let mine = in_catalogue(&work, state);
            let is_adding = state.adding_media.contains(&work.anilist_id);
            Tile::related(work, mine, is_adding).cover(cover, cx)
        })
        .collect();
    let all = (count > few).then(|| {
        Button::new("related-all")
            .glassy()
            .label(match is_open {
                true => "Mostrar menos",
                false => "Ver todas",
            })
            .on_click(move |_, _, cx| {
                open.update(cx, |open, cx| {
                    *open = !*open;
                    cx.notify();
                });
            })
            .into_any_element()
    });
    let title = section_heading(TITLE, Some(count.to_string()));
    Some(
        v_flex().gap_3().child(section_row(title, all)).child(
            h_flex()
                .items_start()
                .flex_wrap()
                .gap_x(GAP)
                .gap_y(LINE_GAP)
                .children(tiles),
        ),
    )
}

/// How many are shown until all are asked for: whole lines, enough for those everyone looks for, up to
/// two. The others come after them.
fn few(works: &[RelatedWork], columns: usize) -> usize {
    let close = (works.iter())
        .filter(|work| work.relation <= Relation::Parent)
        .count();
    columns * close.div_ceil(columns).clamp(1, 2)
}

fn failed(why: SharedString, ask: impl Fn(&mut App) + 'static) -> Div {
    v_flex().gap_3().child(section_title(TITLE)).child(
        panel().p_3().child(
            h_flex()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(why),
                )
                .child(
                    Button::new("related-again")
                        .glassy()
                        .label("Tentar de novo")
                        .on_click(move |_, _, cx| ask(cx)),
                ),
        ),
    )
}

/// The one of the catalogue it is, by its id, and where the user stands with it.
fn in_catalogue(work: &RelatedWork, state: &AppState) -> Option<(i64, Shelf)> {
    fn of<M: Media>(work: &RelatedWork, state: &AppState) -> Option<(i64, Shelf)> {
        let mine = media::known::<M>(state, on_sites(work.anilist_id, work.mal_id))?;
        let shelf = match mine.data().shelf() {
            // On no shelf since it was seen.
            MediaShelf::NoStatus if !M::entries_of(state, mine.id()).is_empty() => MediaShelf::Done,
            shelf => shelf,
        };
        Some((mine.id(), stand::<M>(shelf)))
    }
    of_kind!(work.work.kind(), M => of::<M>(work, state))
}

fn on_sites(anilist_id: i64, mal_id: Option<i64>) -> OnSites {
    OnSites {
        anilist_id: Some(anilist_id),
        mal_id,
        ..OnSites::default()
    }
}

/// "TV · 2023", "Light novel · Em publicação".
pub fn details(work: &RelatedWork) -> String {
    let format = match work.work {
        WorkFormat::Anime(format) => format.map_or("Anime", format::anime_format),
        WorkFormat::Manga(format) => format.map_or("Mangá", |f| {
            format::manga_format(f, work.country.as_deref())
        }),
    };
    let stands = stands(work.work.kind(), work.stage, work.starts);
    format!("{format} · {stands}")
}

/// How far a work is, for everyone: "Estreia em abr 2027".
pub fn stands(kind: MediaKind, stage: Option<MediaStage>, starts: Option<Release>) -> String {
    let starts = starts.filter(|starts| starts.date.is_some());
    match (stage, starts) {
        (None, _) => "Cancelado".into(),
        (Some(MediaStage::Announced), Some(starts)) => {
            format!("Estreia em {}", format::release(starts))
        }
        (Some(MediaStage::Announced), None) => "Anunciado, sem data".into(),
        (Some(MediaStage::Airing), _) => match kind {
            MediaKind::Anime | MediaKind::Film | MediaKind::Series => "No ar".into(),
            MediaKind::Manga | MediaKind::Comic => "Em publicação".into(),
        },
        (Some(MediaStage::Finished), starts) => (starts.and_then(|starts| starts.date))
            .map_or_else(
                || "Completo".into(),
                |date| chrono::Datelike::year(&date).to_string(),
            ),
    }
}

/// [`add`], for a work whose kind is only known now.
pub fn add_one(
    kind: MediaKind,
    anilist_id: i64,
    mal_id: Option<i64>,
    window: &mut Window,
    cx: &mut App,
) {
    of_kind!(kind, M => add::<M>(anilist_id, mal_id, window, cx));
}

/// Puts a work among those the user means to watch or read, as AniList describes it.
pub fn add<M: Media>(anilist_id: i64, mal_id: Option<i64>, window: &mut Window, cx: &mut App) {
    let started = AppState::global(cx).update(cx, |state, cx| {
        cx.notify();
        media::known::<M>(state, on_sites(anilist_id, mal_id)).is_none()
            && state.adding_media.insert(anilist_id)
    });
    if !started {
        return;
    }
    submit(
        window,
        cx,
        move |api| async move {
            let mut input = M::look_up(api.clone(), on_sites(anilist_id, mal_id)).await?;
            input.put_on(MediaShelf::Planning);
            M::create(api, input).await
        },
        move |result, window, cx| {
            let added = result.ok();
            if let Some(added) = &added {
                let fields = added.data().fields();
                let shelf = MediaShelf::Planning.title(M::KIND);
                let message =
                    toast::Message::about(fields.title.clone(), format!("Está em {shelf}"))
                        .covers([media::toast_cover(&fields)]);
                toast::success(message, window, cx);
            }
            AppState::global(cx).update(cx, |state, cx| {
                state.adding_media.remove(&anilist_id);
                state.apply(added.into_iter().map(Into::into).collect(), cx);
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use uroboros_shared::{RelatedWork, Relation, WorkFormat};

    use super::few;

    #[test]
    fn whole_lines_are_shown_for_those_everyone_looks_for() {
        let works = |close: usize, others: usize| -> Vec<RelatedWork> {
            let relations = std::iter::repeat_n(Relation::Sequel, close)
                .chain(std::iter::repeat_n(Relation::Other, others));
            relations
                .map(|relation| RelatedWork {
                    relation,
                    anilist_id: 1,
                    mal_id: None,
                    title: String::new(),
                    work: WorkFormat::Anime(None),
                    country: None,
                    stage: None,
                    starts: None,
                    cover_url: None,
                    cover_explicit: false,
                })
                .collect()
        };
        assert_eq!(few(&works(0, 9), 6), 6);
        assert_eq!(few(&works(3, 9), 6), 6);
        assert_eq!(few(&works(7, 1), 6), 12);
        assert_eq!(few(&works(40, 1), 6), 12);
    }
}
