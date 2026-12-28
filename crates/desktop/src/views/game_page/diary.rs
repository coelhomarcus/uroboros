//! Where a game stands in the diary: the action its page leads with. Two things apart, so neither
//! reads as the other: the shelf, which says where the game is now, and recording a playthrough,
//! which adds a new one to "Histórico" each time. How each one went, its rating with it, is there and
//! not here.

use crate::widgets::Button;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Selectable as _, h_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{FinishedEntry, Game, GameStatus};

use super::status_icon;
use crate::{
    format,
    menu::{Dropdown, Menu, MenuItem},
    state::change_game,
    views::finished_form::FinishedForm,
    widgets::{Glassy as _, action_button},
};

/// The shelf of the game, which changes it, and the button that records it finished. A game finished
/// and on no shelf now has only the way back to playing it: the shelf would say "Sem situação" and
/// the button would ask for another playthrough nobody is having.
pub fn action(game: &Game, finished: &[FinishedEntry]) -> Div {
    let id = game.id;
    let current = game.data.status;
    let data = game.data.clone();
    if current.is_none() && !finished.is_empty() {
        let mut input = data;
        input.status = Some(GameStatus::Playing);
        input.started_on = Some(chrono::Local::now().date_naive());
        return h_flex().child(
            action_button(Button::new("play-again").accented())
                .icon(IconName::Play)
                .label("Jogar novamente")
                .on_click(move |_, window, cx| {
                    let input = input.clone();
                    change_game(id, input, "De volta a Jogando", window, cx);
                }),
        );
    }
    let shelf = Dropdown::new(
        "shelf",
        move |is_open| {
            let tint = current.map_or(
                crate::theme::color(crate::theme::MUTED),
                crate::theme::status_color,
            );
            action_button(Button::new("shelf").tinted_glass(tint))
                .child(crate::widgets::status_label(current, false))
                .dropdown_caret(true)
                .selected(is_open)
        },
        move |_, _| {
            let item = |status: Option<GameStatus>| {
                let mut input = data.clone();
                input.status = status;
                MenuItem::new(
                    status.map_or("Sem situação", format::status),
                    status.map_or(IconName::Layers, status_icon),
                )
                .checked(current == status)
                .on_click(move |window, cx| {
                    if input.status == current {
                        return;
                    }
                    let input = input.clone();
                    change_game(id, input, "Situação atualizada", window, cx);
                })
            };
            // Not a status but a playthrough, which has a form to save.
            let finished = MenuItem::new("Zerado", IconName::Trophy)
                .on_click(move |window, cx| FinishedForm::open_new(id, window, cx));
            (GameStatus::ALL.into_iter())
                .fold(Menu::new().item(finished), |menu, status| {
                    menu.item(item(Some(status)))
                })
                .separator()
                .item(item(None))
        },
    );
    let finish = action_button(Button::new("finish").glassy())
        .icon(IconName::Trophy)
        .label(match finished.len() {
            0 => "Marcar como zerado",
            _ => "Zerou de novo",
        })
        .on_click(move |_, window, cx| FinishedForm::open_new(id, window, cx));
    h_flex().gap_2().child(shelf).child(finish)
}
