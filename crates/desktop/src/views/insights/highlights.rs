//! What the user makes of a year: the game they chose as its best, the genres they played and how
//! the year compares with the one before it.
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
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::Game;

/// Of the cover of the game of the year, which takes the height of its card.
const COVER: Pixels = px(96.);
/// Genres listed; the rest are counted.
const GENRES: usize = 3;

/// The game chosen for `year`, while the catalogue still has it.
fn chosen(year: i32, cx: &App) -> Option<Game> {
    let state = AppState::get(cx);
    let (id, added) = *profile_of(cx).game_of_the_year.get(&year)?;
    state
        .game(id)
        .filter(|game| game.created_at == added)
        .cloned()
}

fn profile_of(cx: &App) -> crate::profile::Profile {
    crate::profile::current(&AppState::get(cx).config)
}

pub(super) fn game_of_the_year(s: &Stats, year: i32, width: Pixels, cx: &mut App) -> Div {
    let tint = color(theme::GOLD);
    let game = chosen(year, cx);
    let has_choice = game.is_some();
    let finished = s.finished_games.clone();
    let can_choose = !finished.is_empty() || game.is_some();
    let rating = game.as_ref().and_then(|game| {
        (finished.iter())
            .find(|(id, _)| *id == game.id)
            .and_then(|(_, rating)| *rating)
    });
    let body = match game {
        Some(game) => {
            let id = game.id;
            let cover = widgets::cover(&game.data, COVER, cx);
            h_flex()
                .id("game-of-the-year")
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
            .child(Icon::new(IconName::Award).size(px(30.)).text_color(tint))
            .child(detail(if finished.is_empty() {
                format!("Nenhum zerado em {year} ainda.")
            } else {
                format!("Escolha o melhor jogo que você zerou em {year}.")
            }))
            .into_any_element(),
    };
    card(width, CARD)
        .child(
            h_flex()
                .justify_between()
                .child(heading(IconName::Award, "Jogo do ano", tint))
                .child(
                    Button::new("choose-goty")
                        .glassy()
                        .icon(if has_choice {
                            IconName::Pencil
                        } else {
                            IconName::Plus
                        })
                        .label(if has_choice { "Trocar" } else { "Escolher" })
                        .disabled(!can_choose)
                        .on_click(move |_, w, cx| picker(year, finished.clone(), w, cx)),
                ),
        )
        .child(body)
}

/// The games finished in `year`, the best rated first, to choose one from.
fn picker(year: i32, finished: Vec<(i64, Option<u8>)>, w: &mut Window, cx: &mut App) {
    widgets::open_dialog(w, cx, move |dialog, _, cx| {
        let current = chosen(year, cx).map(|game| game.id);
        let rows = (finished.iter())
            .filter_map(|&(id, rating)| {
                let game = AppState::get(cx).game(id)?.clone();
                let added = game.created_at;
                let system = game
                    .data
                    .platform
                    .clone()
                    .map(|s| systems::label(&s.into()));
                let details = (rating.map(|r| format!("Nota {r}")).into_iter())
                    .chain(system.map(|s| s.to_string()))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let is_current = current == Some(id);
                Some(
                    result_row(("goty-choice", id as u64))
                        .child(widgets::cover(&game.data, px(32.), cx))
                        .child(names(game.data.title.clone(), details))
                        .when(is_current, |row| {
                            row.child(
                                Icon::new(IconName::Award)
                                    .size_5()
                                    .text_color(color(theme::GOLD)),
                            )
                        })
                        .on_click(move |_, w, cx| {
                            change(w, cx, |p| {
                                p.game_of_the_year.insert(year, (id, added));
                            });
                            w.close_dialog(cx);
                        })
                        .into_any_element(),
                )
            })
            .collect();
        dialog
            .title(widgets::dialog_title(
                format!("Jogo do ano de {year}"),
                None,
            ))
            .centered()
            .w(theme::DIALOG_SM)
            .child(
                v_flex()
                    .gap_3()
                    .child(detail(format!(
                        "Os jogos que você zerou em {year}, os de nota mais alta primeiro."
                    )))
                    .child(result_list(rows, false))
                    .when(current.is_some(), |el| {
                        el.child(
                            h_flex().justify_end().child(
                                Button::new("clear-goty")
                                    .glassy()
                                    .label("Remover escolha")
                                    .on_click(move |_, w, cx| {
                                        change(w, cx, |p| {
                                            p.game_of_the_year.remove(&year);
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

/// A difference as it is read: with its sign, green when the year went up.
fn delta(text: String, change: f32) -> Div {
    let tone = if change > 0. {
        theme::SUCCESS
    } else if change < 0. {
        theme::DANGER
    } else {
        theme::MUTED
    };
    div()
        .w(px(44.))
        .flex_none()
        .text_right()
        .text_step(theme::LABEL)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(tone))
        .child(text)
}

fn comparison(label: &'static str, before: String, now: String, change: Option<Div>) -> Div {
    h_flex()
        .gap_2()
        .text_step(theme::CAPTION)
        .child(detail(label).flex_1().min_w_0().truncate())
        .child(detail(before).truncate())
        .child(
            Icon::new(IconName::ArrowRight)
                .size(px(12.))
                .text_color(color(theme::MUTED)),
        )
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::STRONG))
                .truncate()
                .child(now),
        )
        .child(change.unwrap_or_else(|| div().w(px(44.)).flex_none()))
}

pub(super) fn compare(s: &Stats, before: &Stats, year: i32, width: Pixels) -> Div {
    let count = |n: usize, m: usize| {
        let d = n as i64 - m as i64;
        (
            m.to_string(),
            n.to_string(),
            Some(delta(format!("{d:+}"), d as f32)),
        )
    };
    let finished = count(s.finished.iter().sum(), before.finished.iter().sum());
    let titles = count(s.titles, before.titles);
    let mean = (
        before.average(),
        s.average(),
        s.mean().zip(before.mean()).map(|(now, then)| {
            // Of the averages as they are shown, so that 8,4 → 8,3 reads −0,1 and not −0,0.
            let tenths = (now * 10.).round() - (then * 10.).round();
            let sign = match tenths {
                t if t > 0. => "+",
                t if t < 0. => "−",
                _ => "",
            };
            delta(format!("{sign}{}", rating(tenths.abs() / 10.)), tenths)
        }),
    );
    let top = |stats: &Stats| {
        (stats.platforms.first()).map_or_else(
            || "—".to_owned(),
            |(code, _)| systems::label(&code.clone().into()).to_string(),
        )
    };
    let card = card(width, CARD).child(heading(
        IconName::ArrowUpDown,
        format!("{year} e {}", year - 1),
        color(theme::TEXT),
    ));
    // Against a year without a single finish every number only goes up, which says nothing.
    if before.finished.iter().sum::<usize>() == 0 {
        return card.child(
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::ArrowUpDown)
                        .size(px(30.))
                        .text_color(color(theme::MUTED)),
                )
                .child(detail(format!(
                    "Nenhum zerado em {} para comparar.",
                    year - 1
                ))),
        );
    }
    card.child(
        v_flex()
            .flex_1()
            .justify_around()
            .child(comparison("Zerados", finished.0, finished.1, finished.2))
            .child(comparison("Jogos diferentes", titles.0, titles.1, titles.2))
            .child(comparison("Média das notas", mean.0, mean.1, mean.2))
            .child(comparison("Sistema mais jogado", top(before), top(s), None)),
    )
}
