//! Dialog that records where a game stands away from its page: finished, being played, in the
//! backlog. The standing first, then which game it is of.

use std::cmp::Reverse;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, WindowExt as _, h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Game, GameStatus};

use crate::{
    format,
    state::{AppState, change_game},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        add_game::AddGame,
        finished_form::FinishedForm,
        game_form::{Standing, standings, text_input},
        link::{MAX_RESULTS, names, on_typing, result_list, result_row, times_finished},
    },
    widgets::{Button, Glassy as _, cover, dialog_title},
};

pub struct RecordGame {
    standing: Standing,
    search: Entity<InputState>,
    _search_changed: Subscription,
}

impl RecordGame {
    pub fn open(standing: Standing, window: &mut Window, cx: &mut App) {
        let search = text_input("", "Qual é o jogo?", window, cx);
        let focus = search.clone();
        let view = cx.new(|cx| Self {
            standing,
            _search_changed: on_typing(&search, cx),
            search,
        });
        crate::widgets::open_dialog(window, cx, move |dialog, _, _| {
            let chosen = view.clone();
            // One the catalogue does not have is added where it stands in one go.
            let footer = elsewhere_footer("jogo", move |window, cx| {
                let this = chosen.read(cx);
                let (standing, name) = (this.standing, this.search.read(cx).value());
                window.close_dialog(cx);
                match standing {
                    Standing::Finished => AddGame::open_finished(&name, window, cx),
                    Standing::On(status) => AddGame::open_named(&name, status, window, cx),
                }
            });
            dialog
                .title(dialog_title("Registrar jogo", None))
                .w(theme::DIALOG_SM)
                .centered()
                .footer(footer)
                .child(view.clone())
        });
        // The dialog takes the focus when it opens.
        window.defer(cx, move |window, cx| {
            focus.update(cx, |input, cx| input.focus(window, cx));
        });
    }
}

/// The way on for a game, or another `thing`, the catalogue does not have.
pub fn elsewhere_footer(thing: &str, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .child(
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child(format!("O {thing} ainda não está no catálogo?")),
        )
        .child(
            Button::new("add-first")
                .glassy()
                .icon(IconName::Search)
                .label(format!("Procurar outro {thing}"))
                .on_click(move |_, window, cx| on_click(window, cx)),
        )
}

/// Puts a game of the catalogue where the user said. A finished one still has its form to save.
fn record(id: i64, standing: Standing, window: &mut Window, cx: &mut App) {
    let status = match standing {
        Standing::Finished => return FinishedForm::open_new(id, window, cx),
        Standing::On(status) => status,
    };
    let state = AppState::get(cx);
    let Some(mut input) = state.game(id).map(|game| game.data.clone()) else {
        return;
    };
    // Back to one that was finished: this playthrough starts now.
    let is_replay = input.status.is_none() && state.finished_of(id).next().is_some();
    if status == GameStatus::Playing && is_replay {
        input.started_on = Some(chrono::Local::now().date_naive());
    }
    input.status = Some(status);
    let message = toast::Message::about(
        input.title.clone(),
        format!("Agora em {}", format::status_group(status)),
    )
    .covers([toast::Cover::of(&input)]);
    change_game(id, input, message, window, cx);
}

impl Render for RecordGame {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let standing = self.standing;
        let query = self.search.read(cx).value();
        let state = AppState::get(cx);
        // One can be finished again, but not put where it already is.
        let is_there = |game: &Game| match standing {
            Standing::Finished => false,
            Standing::On(status) => game.data.status == Some(status),
        };
        let mut games: Vec<&Game> = (state.library.games.iter())
            .filter(|game| format::matches(&game.data.title, &query))
            .collect();
        // Somebody who finished a game was most likely playing it, and touched it lately.
        games.sort_by_cached_key(|game| {
            (
                is_there(game),
                standing == Standing::Finished && game.data.status != Some(GameStatus::Playing),
                Reverse(game.updated_at),
                format::fold(&game.data.title),
            )
        });
        let is_cut = games.len() > MAX_RESULTS;
        let games: Vec<(Game, usize)> = games
            .into_iter()
            .take(MAX_RESULTS)
            .map(|game| (game.clone(), state.finished_of(game.id).count()))
            .collect();
        let rows = games
            .into_iter()
            .map(|(game, times)| {
                let id = game.id;
                let is_there = is_there(&game);
                let details = match game.data.status {
                    Some(status) if is_there => format!("Já em {}", format::status_group(status)),
                    Some(status) => {
                        format!("{} · {}", format::status(status), times_finished(times))
                    }
                    None => times_finished(times),
                };
                result_row(("recorded-game", id as u64))
                    .child(cover(&game.data, px(32.), cx))
                    .child(names(
                        crate::widgets::highlight(game.data.title, &query),
                        details,
                    ))
                    .map(|row| match is_there {
                        true => row.opacity(0.5).cursor_default(),
                        false => row.on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            record(id, standing, window, cx);
                        }),
                    })
                    .into_any_element()
            })
            .collect();
        let view = cx.entity().downgrade();
        let pick = move |standing: Standing, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.standing = standing;
                cx.notify();
            })
            .ok();
        };
        v_flex()
            .pt_2()
            .gap_3()
            .child(standings(Some(standing), pick))
            .child(
                Input::new(&self.search)
                    .prefix(Icon::new(IconName::Search).size_4())
                    .cleanable(true),
            )
            .child(result_list(rows, is_cut))
    }
}
