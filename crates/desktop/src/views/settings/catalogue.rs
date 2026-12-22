//! The catalogue tab: what its games are missing, art and information, and the way to look it all
//! up at once. A search only fills what it finds without doubt, as for one game.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::Game;

use super::{Section, section, setting_row};
use crate::{
    format,
    state::{AppState, Phase, submit},
    theme::{self, TypeScale as _, color},
    toast,
    widgets::{self, Button, Glassy as _},
};

/// The games a list opens to show; the rest are a search away in the diary.
const LISTED: usize = 60;

/// What a game of the catalogue can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    Cover,
    /// Not found on IGDB nor VNDB, where the rest of what a page shows comes from.
    Information,
    Genres,
    Release,
    /// A scan of its box, which only LaunchBox has: nothing to search for.
    Box,
    /// Neither chosen nor found on Steam or SteamGridDB, once its page was looked for.
    Banner,
    Logo,
}

impl Missing {
    const ALL: [Self; 7] = [
        Self::Cover,
        Self::Information,
        Self::Genres,
        Self::Release,
        Self::Banner,
        Self::Logo,
        Self::Box,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Cover => "Sem capa",
            Self::Information => "Sem informações",
            Self::Genres => "Sem gêneros",
            Self::Release => "Sem data de lançamento",
            Self::Box => "Sem caixa 3D",
            Self::Banner => "Sem banner",
            Self::Logo => "Sem logotipo",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Cover => "A busca procura a capa no IGDB e no VNDB.",
            Self::Information => {
                "Sem ligação com o IGDB ou o VNDB, de onde vêm a descrição, a data e o resto."
            }
            Self::Genres => "Os gêneros vêm do IGDB e alimentam o gráfico do perfil.",
            Self::Release => "A data vem do IGDB, do VNDB ou da loja.",
            Self::Box => {
                "Só o LaunchBox tem scans de caixas: o índice dele já traz as que existem."
            }
            Self::Banner | Self::Logo => {
                "Nem a Steam nem o SteamGridDB têm, entre os jogos já verificados. Dá para escolher \
                 um em Personalizar."
            }
        }
    }

    fn holds(self, game: &Game, state: &AppState) -> bool {
        let data = &game.data;
        match self {
            Self::Cover => data.cover_url.is_none(),
            Self::Information => data.igdb_id.is_none() && data.vndb_id.is_none(),
            Self::Genres => data.genres.is_empty(),
            Self::Release => data.release_date.is_none(),
            Self::Box => state.config.show_3d_boxes && state.box_of(game.id).is_none(),
            Self::Banner => {
                data.hero_url.is_none()
                    && state
                        .page_art_found(game.id)
                        .is_some_and(|art| art.hero_url.is_none())
            }
            Self::Logo => {
                data.logo_url.is_none()
                    && state
                        .page_art_found(game.id)
                        .is_some_and(|art| art.logo_url.is_none())
            }
        }
    }

    fn can_search(self) -> bool {
        !matches!(self, Self::Box | Self::Banner | Self::Logo)
    }
}

pub(super) fn catalogue(window: &mut Window, cx: &mut App) -> Section {
    let open = window.use_keyed_state("catalogue-open", cx, |_, _| None::<Missing>);
    let shown = *open.read(cx);
    let state = AppState::get(cx);
    let ready = state.phase == Phase::Ready;
    let searching = state.matching;
    let art_check = state.page_art_check;
    let unchecked = (state.library.games.iter())
        .filter(|game| game.data.hero_url.is_none() || game.data.logo_url.is_none())
        .filter(|game| state.page_art_found(game.id).is_none())
        .count();
    let missing: Vec<(Missing, Vec<i64>)> = (Missing::ALL.into_iter())
        // Without the 3D boxes there is nothing to say of them.
        .filter(|missing| *missing != Missing::Box || state.config.show_3d_boxes)
        .map(|missing| {
            let ids = (state.library.games.iter())
                .filter(|game| missing.holds(game, state))
                .map(|game| game.id)
                .collect();
            (missing, ids)
        })
        .collect();
    let rows = missing.into_iter().map(|(missing, ids)| {
        let count = ids.len();
        let is_open = shown == Some(missing);
        let toggle = {
            let open = open.clone();
            Button::new(("catalogue-show", missing as usize))
                .glassy()
                .label(if is_open { "Ocultar" } else { "Ver" })
                .disabled(count == 0)
                .on_click(move |_, _, cx| {
                    open.update(cx, |shown, cx| {
                        *shown = if is_open { None } else { Some(missing) };
                        cx.notify();
                    })
                })
        };
        let search = missing.can_search().then(|| {
            let ids = ids.clone();
            Button::new(("catalogue-search", missing as usize))
                .glassy()
                .icon(IconName::Search)
                .label("Buscar")
                .disabled(!ready || count == 0 || searching.is_some())
                .on_click(move |_, _, cx| {
                    let ids = ids.clone();
                    AppState::global(cx).update(cx, |state, cx| state.match_games(ids, cx));
                })
        });
        let description = format!(
            "{} · {}",
            format::count(count, "jogo", "jogos"),
            missing.about()
        );
        v_flex()
            .child(setting_row(
                missing.title(),
                description,
                h_flex().gap_2().children(search).child(toggle),
            ))
            .when(is_open, |el| el.child(games(&ids, cx).px_3().pb_3()))
    });
    let progress = searching.map(|progress| {
        setting_row(
            "Buscando informações",
            format!(
                "{} de {} verificados, {} encontrados",
                progress.done, progress.total, progress.matched
            ),
            Button::new("stop-matching")
                .glassy()
                .label("Parar")
                .on_click(|_, _, cx| {
                    AppState::global(cx).update(cx, |state, cx| state.stop_matching(cx));
                }),
        )
    });
    let art = match art_check {
        Some((done, total)) => setting_row(
            "Verificando banners e logotipos",
            format!("{done} de {total} verificados"),
            Button::new("stop-art-check")
                .glassy()
                .label("Parar")
                .on_click(|_, _, cx| {
                    AppState::global(cx).update(cx, |state, cx| state.stop_page_art_check(cx));
                }),
        ),
        None => setting_row(
            "Banners e logotipos",
            format!(
                "{} ainda sem verificar. A verificação busca a arte da página de cada um, como \
                 abrir a página faria.",
                format::count(unchecked, "jogo", "jogos")
            ),
            Button::new("check-art")
                .glassy()
                .icon(IconName::Search)
                .label("Verificar")
                .disabled(!ready || unchecked == 0)
                .on_click(|_, _, cx| {
                    AppState::global(cx).update(cx, |state, cx| state.check_page_art(cx));
                }),
        ),
    };
    section("O que falta")
        .children(progress)
        .child(art)
        .children(rows)
        .footnote(
            "A busca só preenche quando o título bate sem dúvida. Os outros ficam para \
             \"Buscar informações\", na engrenagem da página de cada jogo.",
        )
}

/// The games of a list, each opening its page.
fn games(ids: &[i64], cx: &mut App) -> Div {
    let listed: Vec<Game> = (ids.iter().take(LISTED))
        .filter_map(|&id| AppState::get(cx).game(id).cloned())
        .collect();
    let rows = (listed.into_iter())
        .map(|game| {
            let id = game.id;
            let system = (game.data.platform.clone())
                .map(|code| crate::systems::label(&code.into()).to_string())
                .unwrap_or_default();
            h_flex()
                .id(("catalogue-game", id as u64))
                .gap_3()
                .px_2()
                .py_1()
                .rounded(theme::RADIUS)
                .cursor_pointer()
                .hover(|el| el.bg(widgets::sheen()))
                .on_click(move |_, _, cx| AppState::open_game(id, cx))
                .child(widgets::cover(&game.data, px(24.), cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(game.data.title.clone()),
                )
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(system),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(14.))
                        .text_color(color(theme::MUTED)),
                )
        })
        .collect::<Vec<_>>();
    let more = ids.len().saturating_sub(LISTED);
    v_flex().gap_0p5().children(rows).when(more > 0, |el| {
        el.child(
            div()
                .px_2()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child(format!("E mais {more}.")),
        )
    })
}

/// Whether a cover is one of AniList's, which crops and tints them its own way.
fn is_anilist(cover: Option<&str>) -> bool {
    cover.is_some_and(|url| url.contains("anilist.co/"))
}

/// The anime and manga that still have the cover of AniList, and the button that gives them the one
/// MyAnimeList has, as published.
pub(super) fn media_covers(window: &mut Window, cx: &mut App) -> Section {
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
    section("Animes e mangás").child(setting_row(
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
