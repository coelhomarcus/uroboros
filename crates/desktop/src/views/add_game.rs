//! What the dialog that adds ([`super::add`]) needs to add a game: found in a search, which fills
//! everything in, or typed by hand.

use std::{cmp::Reverse, rc::Rc};

use gpui_kit::{prelude::*, *};
use uroboros_shared::{Game, GameInput, GameStatus, SearchResult};

use crate::{
    format,
    nav::{Group, MediaShelf},
    state::{AppState, change_game},
    systems, toast,
    views::{
        add::{Adds, Mine},
        finished_form::FinishedForm,
        game_form::{GameForm, Standing, standings},
        link::times_finished,
        search_panel::Games,
    },
    widgets::cover,
};

impl Adds for Games {
    type Standing = Standing;
    type New = GameInput;
    type Form = GameForm;

    const GROUP: Group = Group::Games;
    const NAME_IT: &'static str = "Nome do jogo";

    fn standing(shelf: MediaShelf) -> Standing {
        Standing::On(match shelf {
            MediaShelf::Done => return Standing::Finished,
            MediaShelf::Current => GameStatus::Playing,
            MediaShelf::Planning | MediaShelf::NoStatus => GameStatus::Backlog,
            MediaShelf::Paused => GameStatus::Paused,
            MediaShelf::Dropped => GameStatus::Dropped,
        })
    }

    fn shelf(standing: Standing) -> MediaShelf {
        match standing {
            Standing::Finished => MediaShelf::Done,
            Standing::On(GameStatus::Playing | GameStatus::Ongoing) => MediaShelf::Current,
            Standing::On(GameStatus::Backlog | GameStatus::Wishlist) => MediaShelf::Planning,
            Standing::On(GameStatus::Paused) => MediaShelf::Paused,
            Standing::On(GameStatus::Dropped) => MediaShelf::Dropped,
        }
    }

    fn cards(
        chosen: Standing,
        pick: impl Fn(Standing, &mut Window, &mut App) + Clone + 'static,
    ) -> Div {
        standings(chosen, pick)
    }

    fn mine(
        standing: Standing,
        query: &str,
        known: &[i64],
        most: usize,
        cx: &mut App,
    ) -> Vec<Mine> {
        let state = AppState::get(cx);
        // One can be finished again, but not put where it already is.
        let is_there = |game: &Game| match standing {
            Standing::Finished => false,
            Standing::On(status) => game.data.status == Some(status),
        };
        let mut games: Vec<&Game> = (state.library.games.iter())
            .filter(|game| known.contains(&game.id) || format::matches(&game.data.title, query))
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
        let games: Vec<(Game, usize)> = (games.into_iter().take(most))
            .map(|game| (game.clone(), state.finished_of(game.id).count()))
            .collect();
        (games.into_iter())
            .map(|(game, times)| {
                let action = match standing {
                    Standing::Finished => Some("Marcar como zerado".into()),
                    Standing::On(_) if is_there(&game) => None,
                    Standing::On(status) => Some(format!("Mover para {}", place(status))),
                };
                Mine {
                    id: game.id,
                    details: match game.data.status {
                        Some(status) => {
                            format!("{} · {}", format::status(status), times_finished(times))
                        }
                        None => times_finished(times),
                    },
                    cover: cover(&game.data, px(32.), cx).into_any_element(),
                    title: game.data.title,
                    action,
                }
            })
            .collect()
    }

    fn put(id: i64, standing: Standing, window: &mut Window, cx: &mut App) {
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
        let message =
            toast::Message::about(input.title.clone(), format!("Agora em {}", place(status)))
                .covers([toast::Cover::of(&input)]);
        change_game(id, input, message, window, cx);
    }

    fn found(result: &SearchResult) -> GameInput {
        found_game(result)
    }

    fn typed(title: &str) -> GameInput {
        GameInput {
            title: title.to_owned(),
            ..Default::default()
        }
    }

    fn form(
        new: GameInput,
        standing: Standing,
        on_back: Rc<dyn Fn(&mut App)>,
        window: &mut Window,
        cx: &mut Context<GameForm>,
    ) -> GameForm {
        GameForm::add(new, standing, on_back, window, cx)
    }

    fn stand(
        form: &mut GameForm,
        standing: Standing,
        window: &mut Window,
        cx: &mut Context<GameForm>,
    ) {
        form.stand(standing, window, cx);
    }

    fn is_dirty(form: &GameForm, cx: &App) -> bool {
        form.is_dirty(cx)
    }

    fn save(form: &mut GameForm, window: &mut Window, cx: &mut Context<GameForm>) {
        form.save(window, cx);
    }

    fn name(form: &GameForm) -> Option<SharedString> {
        form.name()
    }

    fn footer(form: &Entity<GameForm>, cx: &App) -> Div {
        GameForm::footer(form, cx)
    }
}

/// A shelf, as the place a game goes to.
fn place(status: GameStatus) -> &'static str {
    match status {
        GameStatus::Wishlist => "Lista de desejos",
        status => format::status_group(status),
    }
}

/// A new game with everything the provider knows about it.
fn found_game(result: &SearchResult) -> GameInput {
    let mut game = GameInput {
        title: result.title.clone(),
        // Where there is more than one system, only the user knows which one is theirs.
        platform: match result.platforms.as_slice() {
            [only] => systems::find(only).map(|system| system.code.to_owned()),
            _ => None,
        },
        ..Default::default()
    };
    result.apply_to(&mut game);
    game
}

#[cfg(test)]
mod tests {
    use uroboros_shared::{GameStatus, Provider, SearchResult};

    use super::found_game;
    use crate::{
        nav::MediaShelf,
        views::{add::Adds as _, game_form::Standing, search_panel::Games},
    };

    #[test]
    fn fills_in_the_system_only_when_there_is_one() {
        let on = |platforms: &[&str]| {
            let result = SearchResult {
                provider: Provider::Igdb,
                external_id: "7".into(),
                title: "Ys".into(),
                alternative_titles: vec![],
                summary: None,
                cover_url: None,
                cover_explicit: false,
                hero_url: None,
                release_date: None,
                developer: None,
                genres: vec![],
                platforms: platforms.iter().map(|name| name.to_string()).collect(),
            };
            found_game(&result)
        };
        assert_eq!(on(&["Wii"]).platform.as_deref(), Some("WII"));
        assert_eq!(on(&["Wii"]).igdb_id, Some(7));
        assert_eq!(on(&["PS4", "PC"]).platform, None);
        assert_eq!(on(&["Dreamcast"]).platform, None);
    }

    #[test]
    fn where_it_goes_is_kept_when_the_kind_changes() {
        for shelf in (MediaShelf::CHOSEN.into_iter()).chain([MediaShelf::Done]) {
            assert_eq!(Games::shelf(Games::standing(shelf)), shelf);
        }
        // Of what the other kinds have no word for, the nearest.
        let wish = Games::shelf(Standing::On(GameStatus::Wishlist));
        assert_eq!(wish, MediaShelf::Planning);
    }
}
