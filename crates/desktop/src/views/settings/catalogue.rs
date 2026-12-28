//! The catalogue tab: what the games, the anime, the manga, the comics and the shows are missing, one
//! kind at a time, and the way to look it all up at once. A search only fills in what it finds
//! without doubt; the rest is settled one by one, a click away.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Game, Library};

use super::{Section, muted, section, setting_row};
use crate::{
    format,
    hint::Hint as _,
    nav::Group,
    state::{AppState, Phase, Search, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        complete,
        edit_game::{self, EditGame},
        edit_media::EditMedia,
        media::{self, Input as _, Media},
    },
    widgets::{self, Button, Glassy as _, Shape, block_title, glass, section_title},
};

/// The covers a list opens to show; the rest come as these are settled.
const LISTED: usize = 48;
const COVER: Pixels = px(76.);
const GAP: Pixels = px(10.);

/// What something of the catalogue can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    Cover,
    /// No site or store describes it: it is only what was typed.
    Information,
    Summary,
    Genres,
    Release,
    /// Of a game, neither chosen nor found on Steam or SteamGridDB, once its page was looked for.
    Banner,
    Logo,
    /// A scan of its box, which only LaunchBox has: nothing to search for.
    Box,
}

impl Missing {
    /// What can be looked up, and what one is not whole without.
    fn told(group: Group) -> &'static [Self] {
        match group {
            // The page of a game reads what it is about from the store each time.
            Group::Games => &[Self::Cover, Self::Information, Self::Genres, Self::Release],
            // Comic Vine tells no genres.
            Group::Comics => &[Self::Cover, Self::Information, Self::Summary, Self::Release],
            Group::Anime | Group::Manga | Group::Films | Group::Series => &[
                Self::Cover,
                Self::Information,
                Self::Summary,
                Self::Genres,
                Self::Release,
            ],
        }
    }

    /// What only makes a page prettier, and that many have nowhere.
    fn art(group: Group) -> &'static [Self] {
        match group {
            Group::Games => &[Self::Banner, Self::Logo, Self::Box],
            Group::Comics => &[],
            Group::Anime | Group::Manga | Group::Films | Group::Series => &[Self::Banner],
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Cover => IconName::Image,
            Self::Information => IconName::Database,
            Self::Summary => IconName::FileText,
            Self::Genres => IconName::Tag,
            Self::Release => IconName::CalendarDays,
            Self::Banner => IconName::Monitor,
            Self::Logo => IconName::Sparkles,
            Self::Box => IconName::Box,
        }
    }

    /// What it is, on its card.
    fn name(self) -> &'static str {
        match self {
            Self::Cover => "Capa",
            Self::Information => "Informações",
            Self::Summary => "Sinopse",
            Self::Genres => "Gêneros",
            Self::Release => "Lançamento",
            Self::Banner => "Banner",
            Self::Logo => "Logotipo",
            Self::Box => "Caixa 3D",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Cover => "Sem capa",
            Self::Information => "Sem informações",
            Self::Summary => "Sem sinopse",
            Self::Genres => "Sem gêneros",
            Self::Release => "Sem data de lançamento",
            Self::Banner => "Sem banner",
            Self::Logo => "Sem logotipo",
            Self::Box => "Sem caixa 3D",
        }
    }

    fn about(self, group: Group) -> String {
        let sites = match group.kind() {
            None => "Steam, no IGDB ou no VNDB".to_owned(),
            Some(kind) => media::of_kind!(kind, M => media::sites::<M>()),
        };
        match (self, group) {
            (Self::Information, Group::Games) => {
                "Sem ligação com a Steam, o IGDB ou o VNDB. A busca procura pelo título.".into()
            }
            (Self::Information, _) => {
                let typed = group.agree("Digitados", "Digitadas");
                format!("{typed} à mão. A busca procura no {sites}.")
            }
            (Self::Banner | Self::Logo, Group::Games) => {
                "Nem a Steam nem o SteamGridDB têm, entre os já verificados.".into()
            }
            (Self::Box, _) => "Ninguém digitalizou, ou não está no índice do LaunchBox.".into(),
            (_, Group::Games) => "A busca procura na Steam, no IGDB e no VNDB.".into(),
            _ => format!("A busca procura no {sites}."),
        }
    }

    /// Where a click on one settles it.
    fn tab(self) -> edit_game::Tab {
        match self {
            Self::Cover | Self::Banner | Self::Logo | Self::Box => edit_game::Tab::Art,
            _ => edit_game::Tab::Search,
        }
    }

    fn of_game(self, game: &Game, state: &AppState) -> bool {
        let data = &game.data;
        let page_lacks = |has: fn(&uroboros_shared::PageArt) -> bool| {
            state.page_art_found(game.id).is_some_and(|art| !has(art))
        };
        match self {
            Self::Cover => data.cover_url.is_none(),
            // The account game linked to one says which it is too.
            Self::Information => {
                data.igdb_id.is_none()
                    && state.steam_app_of(game.id).is_none()
                    && state.novel_of(game.id).is_none()
            }
            Self::Summary => data.summary.is_none(),
            Self::Genres => data.genres.is_empty(),
            Self::Release => data.release_date.is_none(),
            Self::Banner => data.hero_url.is_none() && page_lacks(|art| art.hero_url.is_some()),
            Self::Logo => data.logo_url.is_none() && page_lacks(|art| art.logo_url.is_some()),
            Self::Box => state.box_of(game.id).is_none(),
        }
    }

    fn of_media<M: Media>(self, data: &M::Input) -> bool {
        let fields = data.fields();
        match self {
            Self::Cover => fields.cover_url.is_none(),
            Self::Information => !fields.is_linked(),
            Self::Summary => fields.summary.is_none(),
            Self::Genres => fields.genres.is_empty(),
            Self::Release => M::released_on(data).is_none(),
            Self::Banner => fields.banner_url.is_none(),
            Self::Logo | Self::Box => false,
        }
    }
}

/// How many games nobody knows yet to miss it: art is only known missing once it was looked for.
fn unknown(missing: Missing, group: Group, state: &AppState) -> usize {
    let has_own: fn(&Game) -> bool = match (group, missing) {
        (Group::Games, Missing::Banner) => |game| game.data.hero_url.is_some(),
        (Group::Games, Missing::Logo) => |game| game.data.logo_url.is_some(),
        _ => return 0,
    };
    (state.library.games.iter())
        .filter(|game| !has_own(game) && state.page_art_found(game.id).is_none())
        .count()
}

/// How many of a kind there are, and which of them miss each thing.
struct Census {
    total: usize,
    told: Vec<(Missing, Vec<i64>)>,
    art: Vec<(Missing, Vec<i64>)>,
    /// Those that miss something that can be looked up.
    lacking: Vec<i64>,
}

impl Census {
    fn of(group: Group, state: &AppState) -> Self {
        match group.kind() {
            None => {
                let games = &state.library.games;
                // Without the 3D boxes there is nothing to say of them.
                let boxes = state.config.show_3d_boxes;
                Self::take(
                    group,
                    games,
                    |game| game.id,
                    |missing, game| {
                        (missing != Missing::Box || boxes) && missing.of_game(game, state)
                    },
                )
            }
            Some(kind) => media::of_kind!(kind, M => Self::take(
                group,
                M::all(&state.library),
                M::id,
                |missing, work| missing.of_media::<M>(work.data()),
            )),
        }
    }

    fn take<T>(
        group: Group,
        all: &[T],
        id: impl Fn(&T) -> i64,
        lacks: impl Fn(Missing, &T) -> bool,
    ) -> Self {
        let count = |kinds: &[Missing]| -> Vec<(Missing, Vec<i64>)> {
            (kinds.iter())
                .map(|&missing| {
                    let lacking = all.iter().filter(|one| lacks(missing, one));
                    (missing, lacking.map(&id).collect())
                })
                .collect()
        };
        let told = Missing::told(group);
        let lacking = (all.iter())
            .filter(|one| told.iter().any(|&missing| lacks(missing, one)))
            .map(&id)
            .collect();
        Self {
            total: all.len(),
            told: count(told),
            art: count(Missing::art(group)),
            lacking,
        }
    }

    /// The share that misses nothing, rounded down: 100% is only said of all of them.
    fn percent(&self) -> usize {
        match self.total {
            0 => 100,
            total => (total - self.lacking.len()) * 100 / total,
        }
    }
}

fn searches(group: Group, ids: &[i64]) -> Vec<Search> {
    (ids.iter())
        .map(|&id| match group.kind() {
            None => complete::game(id),
            Some(kind) => complete::media(kind, id),
        })
        .collect()
}

fn look_up(group: Group, ids: &[i64], cx: &mut App) {
    let searches = searches(group, ids);
    AppState::global(cx).update(cx, |state, cx| state.complete(searches, cx));
}

pub(super) fn catalogue(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let shown = window.use_keyed_state("catalogue-of", cx, |_, _| Group::Games);
    let group = *shown.read(cx);
    // Which of its lists is open, forgotten on going to another kind.
    let open = window.use_keyed_state(
        ("catalogue-open", group as usize),
        cx,
        |_, _| None::<Missing>,
    );
    let census = Census::of(group, AppState::get(cx));
    let cards = |of: &[(Missing, Vec<i64>)], cx: &mut App| -> Vec<AnyElement> {
        (of.iter())
            .filter(|(missing, _)| {
                *missing != Missing::Box || AppState::get(cx).config.show_3d_boxes
            })
            .map(|(missing, ids)| {
                let unknown = unknown(*missing, group, AppState::get(cx));
                card(*missing, ids.len(), unknown, census.total, &open, cx).into_any_element()
            })
            .collect()
    };
    let told = cards(&census.told, cx);
    let art = cards(&census.art, cx);
    let opened = *open.read(cx);
    let list = |of: &[(Missing, Vec<i64>)], cx: &mut App| {
        let (missing, ids) = of.iter().find(|(missing, _)| Some(*missing) == opened)?;
        // The last one may just have been settled.
        (!ids.is_empty()).then(|| self::list(group, *missing, ids, &open, cx))
    };
    let told_list = list(&census.told, cx);
    let art_list = list(&census.art, cx);
    let (one, many) = group.names();

    let mut parts = vec![
        v_flex()
            .gap_4()
            .child(kinds(&shown, group, cx))
            .child(overview(group, &census, cx))
            .when(census.total > 0, |el| {
                el.child(grid(told)).children(told_list).child(muted(format!(
                    "A busca só completa o que falta, e só quando não há dúvida de qual {one} é: \
                     nada do que você escolheu é trocado."
                )))
            })
            .into_any_element(),
    ];
    if census.total > 0 && !art.is_empty() {
        let check = (group == Group::Games).then(|| art_check(cx));
        parts.push(
            v_flex()
                .gap_3()
                .child(
                    h_flex()
                        .justify_between()
                        .gap_4()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(section_title("Arte da página"))
                                .child(muted(match group {
                                    Group::Games => art_status(cx),
                                    _ => format!(
                                        "Nem {} {many} têm um banner nos sites.",
                                        group.agree("todos os", "todas as")
                                    ),
                                })),
                        )
                        .children(check),
                )
                .child(grid(art))
                .children(art_list)
                .into_any_element(),
        );
    }
    if matches!(group, Group::Anime | Group::Manga) {
        parts.push(media_covers(window, cx).into_any_element());
    }
    if group == Group::Games {
        parts.push(super::duplicates::duplicates(cx).into_any_element());
    }
    parts
}

/// Whose catalogue the cards under it tell of, with how many there are.
fn kinds(shown: &Entity<Group>, current: Group, cx: &App) -> Div {
    let library = &AppState::get(cx).library;
    let count = |group: Group, library: &Library| match group.kind() {
        None => library.games.len(),
        Some(kind) => media::of_kind!(kind, M => M::all(library).len()),
    };
    let tabs = Group::ALL.map(|group| {
        let shown = shown.clone();
        widgets::tab(
            ("catalogue-kind", group as usize),
            None,
            group.label(),
            Some(count(group, library).to_string()),
            group == current,
        )
        .on_click(move |_, _, cx| {
            shown.update(cx, |shown, cx| {
                *shown = group;
                cx.notify();
            })
        })
    });
    let active = Group::ALL.iter().position(|group| *group == current);
    widgets::tab_bar(active, tabs)
}

/// How whole the catalogue is, and the button that looks for all it is missing, which says how the
/// search goes while there is one.
fn overview(group: Group, census: &Census, cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let (one, many) = group.names();
    let ready = state.phase == Phase::Ready;
    let lacking = census.lacking.len();
    let share = census.percent();
    let whole = lacking == 0;
    let tint = color(if whole { theme::SUCCESS } else { theme::ACCENT });
    let panel = || {
        glass(v_flex())
            .rounded(theme::RADIUS_XL)
            .p_5()
            .gap_3p5()
            .h(px(118.))
            .justify_center()
    };
    if census.total == 0 {
        return panel().child(muted(format!(
            "Sem {many} no catálogo ainda. O que faltar a {} aparece aqui.",
            group.agree("eles", "elas")
        )));
    }
    let (title, about, meter, button) = match state.matching {
        Some(progress) => (
            format!("Verificando {} de {}", progress.done + 1, progress.total),
            match progress.matched {
                0 => "Nada completado até agora".to_owned(),
                found => format!("{found} completados até agora"),
            },
            progress.done as f32 / progress.total.max(1) as f32,
            Button::new("stop-matching")
                .glassy()
                .icon(IconName::Square)
                .label("Parar")
                .on_click(|_, _, cx| {
                    AppState::global(cx).update(cx, |state, cx| state.stop_matching(cx));
                }),
        ),
        None => {
            let ids = census.lacking.clone();
            (
                match whole {
                    true => "Tudo completo".to_owned(),
                    false => format!(
                        "{} de {} completos",
                        census.total - lacking,
                        format::count(census.total, one, many)
                    ),
                },
                match whole {
                    true => format!(
                        "{} com tudo no lugar",
                        format::count(census.total, one, many)
                    ),
                    false => format!("Falta alguma coisa em {lacking}"),
                },
                share as f32 / 100.,
                Button::new("complete-all")
                    .accented()
                    .icon(IconName::Search)
                    .label("Buscar o que falta")
                    .disabled(!ready || whole)
                    .on_click(move |_, _, cx| look_up(group, &ids, cx)),
            )
        }
    };
    panel()
        .child(
            h_flex()
                .gap_4()
                .child(
                    div()
                        .flex_none()
                        .text_step(theme::HEADING)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(theme::STRONG))
                        .child(crate::motion::counter(format!("{share}%"))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(block_title(title))
                        .child(muted(about).truncate()),
                )
                .child(div().flex_none().child(button)),
        )
        .child(widgets::meter(meter, tint))
}

/// Three to a row, but four of them, which would leave one alone.
fn grid(cards: Vec<AnyElement>) -> Div {
    let columns = if cards.len() == 4 { 2 } else { 3 };
    div().grid().grid_cols(columns).gap(GAP).children(cards)
}

/// One thing they can be missing: how many do, and how far the rest goes. A click opens which.
fn card(
    missing: Missing,
    count: usize,
    unknown: usize,
    total: usize,
    open: &Entity<Option<Missing>>,
    cx: &App,
) -> Stateful<Div> {
    let is_open = count > 0 && *open.read(cx) == Some(missing);
    let whole = count == 0 && unknown == 0;
    let tint = color(if whole { theme::SUCCESS } else { theme::ACCENT });
    let share = total.saturating_sub(count + unknown) as f32 / total.max(1) as f32;
    let open = open.clone();
    let (figure, said) = match count {
        0 => (unknown, "sem verificar"),
        _ => (count, "faltando"),
    };
    let figure = match whole {
        true => h_flex()
            .gap_1p5()
            .text_step(theme::CAPTION)
            .text_color(color(theme::MUTED))
            .child(Icon::new(IconName::Check).size_4().text_color(tint))
            .child("Completo"),
        false => h_flex()
            .gap_1p5()
            .items_baseline()
            .text_step(theme::CAPTION)
            .text_color(color(theme::MUTED))
            .child(
                div()
                    .text_step(theme::SUBHEADING)
                    .font_weight(FontWeight::BOLD)
                    .text_color(color(theme::STRONG))
                    .child(crate::motion::counter(figure.to_string())),
            )
            .child(said),
    };
    glass(v_flex().id(("missing", missing as usize)))
        .rounded(theme::RADIUS_LG)
        .p_3p5()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .child(
                    Icon::new(missing.icon())
                        .size_4()
                        .flex_none()
                        .text_color(color(if is_open { theme::ACCENT } else { theme::MUTED })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(theme::STRONG))
                        .child(missing.name()),
                )
                .when(count > 0, |el| {
                    el.child(
                        Icon::new(if is_open {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .size_3p5()
                        .text_color(color(theme::MUTED)),
                    )
                }),
        )
        // The two are not of a height.
        .child(h_flex().h(px(28.)).child(figure))
        .child(widgets::meter(share, tint.opacity(0.75)))
        .when(is_open, |el| el.border_color(widgets::accent_outline()))
        .when(count > 0, |el| {
            el.cursor_pointer()
                .hover(widgets::lit)
                .on_click(move |_, _, cx| {
                    open.update(cx, |open, cx| {
                        *open = (!is_open).then_some(missing);
                        cx.notify();
                    })
                })
        })
}

/// Those that miss one thing, as a wall of covers: a click on one opens where it is settled.
fn list(
    group: Group,
    missing: Missing,
    ids: &[i64],
    open: &Entity<Option<Missing>>,
    cx: &mut App,
) -> Div {
    let state = AppState::get(cx);
    let can_search = Missing::told(group).contains(&missing) || group != Group::Games;
    let busy = state.phase != Phase::Ready || state.matching.is_some();
    let search = can_search.then(|| {
        let ids = ids.to_vec();
        Button::new("search-these")
            .glassy()
            .icon(IconName::Search)
            .label("Buscar estes")
            .disabled(busy)
            .on_click(move |_, _, cx| look_up(group, &ids, cx))
    });
    let open = open.clone();
    let close = widgets::icon_only(Button::new("close-list").glassy(), IconName::X, 28.)
        .tooltip("Fechar")
        .on_click(move |_, _, cx| {
            open.update(cx, |open, cx| {
                *open = None;
                cx.notify();
            })
        });
    let (one, many) = group.names();
    let covers: Vec<AnyElement> = (ids.iter().take(LISTED))
        .filter_map(|&id| cover(group, missing, id, cx))
        .collect();
    let more = ids.len().saturating_sub(LISTED);
    glass(v_flex())
        .rounded(theme::RADIUS_XL)
        .p_4()
        .gap_3p5()
        .child(
            h_flex()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(block_title(format!(
                            "{} · {}",
                            missing.title(),
                            format::count(ids.len(), one, many)
                        )))
                        .child(muted(format!(
                            "{} Clique em {} para resolver.",
                            missing.about(group),
                            group.agree("um", "uma")
                        ))),
                )
                .children(search)
                .child(close),
        )
        .child(h_flex().flex_wrap().items_start().gap(GAP).children(covers))
        .when(more > 0, |el| el.child(muted(format!("E mais {more}."))))
}

fn cover(group: Group, missing: Missing, id: i64, cx: &mut App) -> Option<AnyElement> {
    let state = AppState::get(cx);
    let (title, url, explicit, shape) = match group.kind() {
        None => {
            let data = &state.game(id)?.data;
            let url = data.cover_url.clone();
            (
                data.title.clone(),
                url,
                data.cover_explicit,
                Shape::Portrait,
            )
        }
        Some(kind) => media::of_kind!(kind, M => {
            let fields = M::find(state, id)?.data().fields();
            let url = fields.cover_url.cloned();
            (fields.title.clone(), url, fields.cover_explicit, Shape::Poster)
        }),
    };
    let art = match shape {
        Shape::Poster => widgets::poster(&title, url.as_deref(), explicit, COVER, cx),
        _ => widgets::cover_image(&title, url.as_deref(), explicit, COVER, cx),
    };
    let tile = v_flex()
        .id(("lacking", id as u64))
        .w(COVER)
        .gap_1()
        .cursor_pointer()
        .hover(|el| el.opacity(0.88))
        .hint(title.clone())
        .child(art)
        // Without a cover its name is all there is, and it does not fit on one this small.
        .child(
            div()
                .w_full()
                .truncate()
                .text_step(theme::LABEL)
                .text_color(color(theme::MUTED))
                .child(title),
        )
        .on_click(move |_, window, cx| settle(group, missing, id, window, cx));
    Some(tile.into_any_element())
}

fn settle(group: Group, missing: Missing, id: i64, window: &mut Window, cx: &mut App) {
    match group.kind() {
        None => {
            if let Some(game) = AppState::get(cx).game(id).cloned() {
                EditGame::open(&game, missing.tab(), window, cx);
            }
        }
        Some(kind) => {
            media::of_kind!(kind, M => EditMedia::<M>::open(id, missing.tab(), window, cx))
        }
    }
}

/// How many games have their page art still to be looked for.
fn art_status(cx: &App) -> String {
    let state = AppState::get(cx);
    if let Some((done, total)) = state.page_art_check {
        return format!("Verificando a página de cada jogo: {done} de {total}");
    }
    match unchecked(state) {
        0 => "A página de cada jogo já foi verificada".into(),
        1 => "1 jogo ainda sem verificar".into(),
        count => format!("{count} jogos ainda sem verificar"),
    }
}

fn unchecked(state: &AppState) -> usize {
    (state.library.games.iter())
        .filter(|game| game.data.hero_url.is_none() || game.data.logo_url.is_none())
        .filter(|game| state.page_art_found(game.id).is_none())
        .count()
}

/// Looks for the art of every page, as opening each would.
fn art_check(cx: &App) -> Button {
    let state = AppState::get(cx);
    if state.page_art_check.is_some() {
        return Button::new("stop-art-check")
            .glassy()
            .icon(IconName::Square)
            .label("Parar")
            .on_click(|_, _, cx| {
                AppState::global(cx).update(cx, |state, cx| state.stop_page_art_check(cx));
            });
    }
    Button::new("check-art")
        .glassy()
        .icon(IconName::Search)
        .label("Verificar")
        .disabled(state.phase != Phase::Ready || unchecked(state) == 0)
        .on_click(|_, _, cx| {
            AppState::global(cx).update(cx, |state, cx| state.check_page_art(cx));
        })
}

/// Whether a cover is one of AniList's, which crops and tints them its own way.
fn is_anilist(cover: Option<&str>) -> bool {
    cover.is_some_and(|url| url.contains("anilist.co/"))
}

/// The anime and manga that still have the cover of AniList, and the button that gives them the one
/// MyAnimeList has, as published.
fn media_covers(window: &mut Window, cx: &mut App) -> Section {
    let switching = window.use_keyed_state("switching-covers", cx, |_, _| false);
    let is_switching = *switching.read(cx);
    let state = AppState::get(cx);
    let library = &state.library;
    let anime = (library.anime.iter())
        .filter(|anime| anime.data.mal_id.is_some() && is_anilist(anime.data.cover_url.as_deref()))
        .count();
    let manga = (library.manga.iter())
        .filter(|manga| manga.data.mal_id.is_some() && is_anilist(manga.data.cover_url.as_deref()))
        .count();
    let count = anime + manga;
    let has_mal = state.integrations.mal;
    let description = match (has_mal, count) {
        (false, _) => "Precisa do Client ID do MyAnimeList, em Integrações.".to_owned(),
        (true, 0) => "Nenhum anime ou mangá está com a capa do AniList.".to_owned(),
        (true, _) => format!(
            "{} com a capa do AniList. Troca pela que o MyAnimeList tem, como foi publicada; \
             quem não tiver lá fica como está.",
            format::count(count, "item", "itens")
        ),
    };
    section("Capas dos animes e mangás").child(setting_row(
        "Capas do MyAnimeList",
        description,
        Button::new("switch-mal-covers")
            .glassy()
            .icon(IconName::RefreshCw)
            .label("Trocar")
            .loading(is_switching)
            .disabled(!has_mal || count == 0 || is_switching)
            .on_click(move |_, window, cx| {
                switching.update(cx, |switching, cx| {
                    *switching = true;
                    cx.notify();
                });
                let switching = switching.clone();
                submit(
                    window,
                    cx,
                    |api| api.switch_to_mal_covers(),
                    move |result, window, cx| {
                        switching.update(cx, |switching, cx| {
                            *switching = false;
                            cx.notify();
                        });
                        if let Ok(switched) = result {
                            AppState::global(cx).update(cx, |state, cx| state.reload(cx));
                            toast::success(
                                format!(
                                    "{} trocadas",
                                    format::count(switched.changed, "capa", "capas")
                                ),
                                window,
                                cx,
                            );
                        }
                    },
                );
            }),
    ))
}
