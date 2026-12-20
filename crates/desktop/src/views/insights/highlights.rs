//! What the user makes of a year: the games they chose as its best and the genres they played.
use super::{CARD, Stats, card, change, charts::heading, detail, stats::rating};
use crate::{
    format,
    hint::Hint as _,
    state::AppState,
    systems,
    theme::{self, TypeScale as _, color},
    views::link::{names, result_list, result_row},
    widgets::{self, Button, Glassy as _},
};
use chrono::Datelike as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::Game;

/// Of the cover of the game of the year, which takes the height of its card.
const COVER: Pixels = px(96.);
/// Genres listed; the rest are counted.
const GENRES: usize = 3;

/// The two games a year is remembered by.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Choice {
    /// "Jogo do ano": among the games finished in the year, one that also came out in it.
    Released,
    /// "Meu jogo do ano": any game finished in the year, whenever it came out.
    Mine,
}

impl Choice {
    fn title(self) -> &'static str {
        match self {
            Self::Released => "Jogo do ano",
            Self::Mine => "Meu jogo do ano",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Released => IconName::Award,
            Self::Mine => IconName::Heart,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Released => "goty",
            Self::Mine => "my-goty",
        }
    }

    fn choices(self, profile: &mut crate::profile::Profile) -> &mut crate::profile::Choices {
        match self {
            Self::Released => &mut profile.game_of_the_year,
            Self::Mine => &mut profile.my_game_of_the_year,
        }
    }

    /// The games of `year` it may be, the best rated first.
    fn candidates(self, s: &Stats, year: i32, cx: &App) -> Vec<(i64, Option<u8>)> {
        let state = AppState::get(cx);
        (s.finished_games.iter().copied())
            .filter(|(id, _)| {
                self == Self::Mine
                    || (state.game(*id))
                        .and_then(|game| game.data.release_date)
                        .is_some_and(|date| date.year() == year)
            })
            .collect()
    }

    fn none_yet(self, year: i32) -> String {
        match self {
            Self::Released => format!("Nenhum jogo lançado em {year} foi zerado ainda."),
            Self::Mine => format!("Nenhum zerado em {year} ainda."),
        }
    }

    fn invitation(self, year: i32) -> String {
        match self {
            Self::Released => format!("Escolha o melhor jogo de {year} que você zerou."),
            Self::Mine => format!("Escolha o melhor jogo que você zerou em {year}."),
        }
    }

    fn about(self, year: i32) -> String {
        match self {
            Self::Released => {
                format!(
                    "Os jogos lançados em {year} que você zerou, os de nota mais alta primeiro."
                )
            }
            Self::Mine => format!(
                "Todos os jogos que você zerou em {year}, de qualquer ano, os de nota mais alta \
                 primeiro."
            ),
        }
    }
}

/// The game chosen for `year`, while the catalogue still has it.
fn chosen(choice: Choice, year: i32, cx: &App) -> Option<Game> {
    let state = AppState::get(cx);
    let mut profile = profile_of(cx);
    let (id, added) = *choice.choices(&mut profile).get(&year)?;
    state
        .game(id)
        .filter(|game| game.created_at == added)
        .cloned()
}

fn profile_of(cx: &App) -> crate::profile::Profile {
    crate::profile::current(&AppState::get(cx).config)
}

pub(super) fn game_of_the_year(
    choice: Choice,
    s: &Stats,
    year: i32,
    width: Pixels,
    cx: &mut App,
) -> Div {
    let tint = color(theme::GOLD);
    let game = chosen(choice, year, cx);
    let has_choice = game.is_some();
    let finished = choice.candidates(s, year, cx);
    let can_choose = !finished.is_empty() || game.is_some();
    let rating = game.as_ref().and_then(|game| {
        (s.finished_games.iter())
            .find(|(id, _)| *id == game.id)
            .and_then(|(_, rating)| *rating)
    });
    let body = match game {
        Some(game) => {
            let id = game.id;
            let cover = widgets::cover(&game.data, COVER, cx);
            h_flex()
                .id(choice.key())
                .flex_1()
                .min_h_0()
                .gap_4()
                .rounded(theme::RADIUS)
                .cursor_pointer()
                .hover(|el| el.bg(widgets::sheen()))
                .on_click(move |_, _, cx| AppState::open_game(id, cx))
                .child(cover)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_step(theme::LEAD)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(theme::STRONG))
                                .line_clamp(2)
                                .child(game.data.title.clone()),
                        )
                        .children(game.data.developer.clone().map(|d| detail(d).truncate()))
                        .children(rating.map(|r| widgets::stars(r, px(14.)))),
                )
                .into_any_element()
        }
        None => v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(choice.icon()).size(px(30.)).text_color(tint))
            .child(
                detail(if finished.is_empty() {
                    choice.none_yet(year)
                } else {
                    choice.invitation(year)
                })
                .text_center(),
            )
            .into_any_element(),
    };
    card(width, CARD)
        .child(
            h_flex()
                .justify_between()
                .child(heading(choice.icon(), choice.title(), tint))
                .child(
                    Button::new(SharedString::from(format!("choose-{}", choice.key())))
                        .glassy()
                        .icon(if has_choice {
                            IconName::Pencil
                        } else {
                            IconName::Plus
                        })
                        .label(if has_choice { "Trocar" } else { "Escolher" })
                        .disabled(!can_choose)
                        .on_click(move |_, w, cx| picker(choice, year, finished.clone(), w, cx)),
                ),
        )
        .child(body)
}

/// The games it may be for `year`, the best rated first, to choose one from.
fn picker(
    choice: Choice,
    year: i32,
    finished: Vec<(i64, Option<u8>)>,
    w: &mut Window,
    cx: &mut App,
) {
    widgets::open_dialog(w, cx, move |dialog, _, cx| {
        let current = chosen(choice, year, cx).map(|game| game.id);
        let rows = (finished.iter())
            .filter_map(|&(id, rating)| {
                let game = AppState::get(cx).game(id)?.clone();
                let added = game.created_at;
                let system = game
                    .data
                    .platform
                    .clone()
                    .map(|s| systems::label(&s.into()));
                let released = game.data.release_date.map(|date| date.year().to_string());
                let details = (rating.map(|r| format!("Nota {r}")).into_iter())
                    .chain(system.map(|s| s.to_string()))
                    .chain(released.filter(|_| choice == Choice::Mine))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let is_current = current == Some(id);
                Some(
                    result_row((choice.key(), id as u64))
                        .child(widgets::cover(&game.data, px(32.), cx))
                        .child(names(game.data.title.clone(), details))
                        .when(is_current, |row| {
                            row.child(
                                Icon::new(choice.icon())
                                    .size_5()
                                    .text_color(color(theme::GOLD)),
                            )
                        })
                        .on_click(move |_, w, cx| {
                            change(w, cx, |p| {
                                choice.choices(p).insert(year, (id, added));
                            });
                            w.close_dialog(cx);
                        })
                        .into_any_element(),
                )
            })
            .collect();
        dialog
            .title(widgets::dialog_title(
                format!("{} de {year}", choice.title()),
                None,
            ))
            .centered()
            .w(theme::DIALOG_SM)
            .child(
                v_flex()
                    .gap_3()
                    .child(detail(choice.about(year)))
                    .child(result_list(rows, false))
                    .when(current.is_some(), |el| {
                        el.child(
                            h_flex().justify_end().child(
                                Button::new("clear-choice")
                                    .glassy()
                                    .label("Remover escolha")
                                    .on_click(move |_, w, cx| {
                                        change(w, cx, |p| {
                                            choice.choices(p).remove(&year);
                                        });
                                        w.close_dialog(cx);
                                    }),
                            ),
                        )
                    }),
            )
    });
}

pub(super) fn genres(s: &Stats, width: Pixels) -> Div {
    let tint = color(theme::ACCENT);
    let most = s.genres.first().map_or(1, |g| g.finished).max(1);
    let best = s
        .best_genre()
        .and_then(|g| Some((g.name.clone(), g.average()?)));
    let rows = s.genres.iter().take(GENRES).enumerate().map(|(i, genre)| {
        let line = match genre.average() {
            Some(average) => format!("{} · média {}", genre.finished, rating(average)),
            None => genre.finished.to_string(),
        };
        v_flex()
            .id(("genre", i))
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .text_step(theme::CAPTION)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(genre.name.clone()),
                    )
                    .child(detail(line)),
            )
            .child(widgets::meter(
                genre.finished as f32 / most as f32,
                tint.opacity(0.65),
            ))
            .hint(format!(
                "{} · {}",
                genre.name,
                format::count(genre.finished, "zerado", "zerados")
            ))
    });
    card(width, CARD)
        .child(
            h_flex()
                .justify_between()
                .child(heading(IconName::Tag, "Gêneros", tint))
                .child(detail(format::count(s.genres.len(), "gênero", "gêneros"))),
        )
        .when(s.genres.is_empty(), |el| {
            el.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(detail("Os zerados do ano não dizem seus gêneros.")),
            )
        })
        .child(v_flex().gap_1p5().children(rows))
        .child(div().flex_1())
        .children(best.map(|(name, average)| {
            detail(format!("Mais bem avaliado: {name} · {}", rating(average))).truncate()
        }))
}
