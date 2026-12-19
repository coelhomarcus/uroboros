//! Games of the catalogue added more than once, and folding them into one. Two games are taken for
//! the same when they have the same title, as titles are compared everywhere, or the same game on
//! IGDB or Steam. The user decides: a group can be merged, or told apart for good.

use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Game, Library};

use super::{configure, section, setting_row};
use crate::{
    format,
    state::{AppState, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::link::{names, result_row},
    widgets::{self, Button, Glassy as _},
};

/// The groups of games that look like the same one, each by its ids in order, but those the user
/// told apart. Remakes share a title with the game they remake, hence the asking.
pub(super) fn groups(library: &Library, distinct: &[Vec<i64>]) -> Vec<Vec<i64>> {
    let games = &library.games;
    // Each game points to another of its group, up to the first of them.
    let mut parent: Vec<usize> = (0..games.len()).collect();
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        let data = &game.data;
        let keys = [Some(format!("t:{}", format::fold(&data.title)))]
            .into_iter()
            .chain([
                data.igdb_id.map(|id| format!("i:{id}")),
                data.steam_app_id.map(|id| format!("s:{id}")),
            ])
            .flatten();
        for key in keys {
            match seen.get(&key) {
                Some(&other) => {
                    let (a, b) = (root(&mut parent, index), root(&mut parent, other));
                    parent[a.max(b)] = a.min(b);
                }
                None => {
                    seen.insert(key, index);
                }
            }
        }
    }
    let mut grouped: HashMap<usize, Vec<i64>> = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        let first = root(&mut parent, index);
        grouped.entry(first).or_default().push(game.id);
    }
    let mut groups: Vec<Vec<i64>> = (grouped.into_values())
        .filter(|ids| ids.len() > 1)
        .map(|mut ids| {
            ids.sort_unstable();
            ids
        })
        .filter(|ids| !distinct.contains(ids))
        .collect();
    groups.sort();
    groups
}

/// The game a merge keeps unless the user picks another: the one with the most playthroughs, else
/// the first added.
fn first_choice(ids: &[i64], state: &AppState) -> Option<i64> {
    (ids.iter().copied()).max_by_key(|&id| {
        let finished = state.finished_of(id).count();
        let added = state.game(id).map(|game| game.created_at);
        (finished, std::cmp::Reverse(added))
    })
}

pub(super) fn duplicates(cx: &mut App) -> Div {
    let state = AppState::get(cx);
    let groups = groups(&state.library, &state.config.distinct_games);
    let rows: Vec<Div> = (groups.into_iter())
        .filter_map(|ids| {
            let state = AppState::get(cx);
            let title = state.game(ids[0])?.data.title.clone();
            let about = (ids.iter())
                .filter_map(|id| state.game(*id))
                .map(|game| {
                    let status = game
                        .data
                        .status
                        .map(|status| format::status(status).to_owned());
                    let on = (game.data.platform.clone())
                        .map(|code| crate::systems::label(&code.into()).to_string());
                    let finished = state.finished_of(game.id).count();
                    let finished =
                        (finished > 0).then(|| format::count(finished, "zerado", "zerados"));
                    let parts: Vec<String> = status.into_iter().chain(on).chain(finished).collect();
                    match parts.is_empty() {
                        true => "sem plataforma".to_owned(),
                        false => parts.join(", "),
                    }
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let group = ids.clone();
            let apart = ids.clone();
            let key = ids[0] as usize;
            Some(setting_row(
                title,
                format!("{} · {about}", format::count(ids.len(), "cópia", "cópias")),
                h_flex()
                    .gap_2()
                    .child(
                        Button::new(("tell-apart", key))
                            .glassy()
                            .label("Não são o mesmo")
                            .on_click(move |_, window, cx| {
                                let apart = apart.clone();
                                configure(window, cx, |config| config.distinct_games.push(apart));
                            }),
                    )
                    .child(
                        Button::new(("merge", key))
                            .glassy()
                            .icon(IconName::Layers)
                            .label("Juntar…")
                            .on_click(move |_, window, cx| {
                                MergeDialog::open(group.clone(), window, cx)
                            }),
                    ),
            ))
        })
        .collect();
    let count = rows.len();
    section("Duplicados")
        .when(count == 0, |el| {
            el.child(
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child("Nenhum jogo parece estar duas vezes no catálogo."),
            )
        })
        .children(rows)
}

/// Which of the copies to keep, the others folding into it.
struct MergeDialog {
    ids: Vec<i64>,
    keep: Option<i64>,
}

impl MergeDialog {
    fn open(ids: Vec<i64>, window: &mut Window, cx: &mut App) {
        let keep = first_choice(&ids, AppState::get(cx));
        let view = cx.new(|_| Self { ids, keep });
        widgets::open_dialog(window, cx, move |dialog, _, _| {
            dialog
                .title(widgets::dialog_title("Juntar cópias", None))
                .centered()
                .w(theme::DIALOG_SM)
                .child(view.clone())
        });
    }

    fn merge(&self, window: &mut Window, cx: &mut App) {
        let Some(keep) = self.keep else { return };
        let from: Vec<i64> = self.ids.iter().copied().filter(|id| *id != keep).collect();
        window.close_dialog(cx);
        submit(
            window,
            cx,
            move |api| api.merge_games(keep, from),
            |result, window, cx| {
                if result.is_ok() {
                    // Playthroughs, links, collections and images moved: the whole library changed.
                    AppState::global(cx).update(cx, |state, cx| state.reload(cx));
                    toast::success("Cópias juntadas", window, cx);
                }
            },
        );
    }
}

impl Render for MergeDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::get(cx);
        let games: Vec<Game> = (self.ids.iter())
            .filter_map(|id| state.game(*id).cloned())
            .collect();
        let rows: Vec<AnyElement> = (games.into_iter())
            .map(|game| {
                let id = game.id;
                let chosen = self.keep == Some(id);
                let finished = AppState::get(cx).finished_of(id).count();
                let details = (game
                    .data
                    .status
                    .map(|status| format::status(status).to_owned()))
                .into_iter()
                .chain(
                    (game.data.platform.clone())
                        .map(|code| crate::systems::label(&code.into()).to_string()),
                )
                .chain((finished > 0).then(|| format::count(finished, "zerado", "zerados")))
                .chain([format!(
                    "adicionado em {}",
                    format::date(game.created_at.date_naive())
                )])
                .collect::<Vec<_>>()
                .join(" · ");
                result_row(("keep-choice", id as u64))
                    .when(chosen, |row| row.bg(widgets::sheen()))
                    .child(widgets::cover(&game.data, px(32.), cx))
                    .child(names(game.data.title.clone(), details))
                    .child(
                        Icon::new(if chosen {
                            IconName::CircleCheck
                        } else {
                            IconName::Circle
                        })
                        .size_5()
                        .text_color(color(if chosen {
                            theme::ACCENT
                        } else {
                            theme::MUTED
                        })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.keep = Some(id);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .gap_3()
            .child(
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(
                        "Escolha a cópia que fica. As outras saem do catálogo, e os zerados, as \
                         contas, as coleções, a fila e as screenshots delas passam para essa, que \
                         fica com o que faltava nela. Não dá para desfazer.",
                    ),
            )
            .child(v_flex().gap_0p5().children(rows))
            .child(
                h_flex().justify_end().child(
                    Button::new("merge-now")
                        .accented()
                        .label("Juntar")
                        .on_click(cx.listener(|this, _, window, cx| this.merge(window, cx))),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use uroboros_shared::{Game, GameInput, Library};

    use super::groups;

    fn game(id: i64, title: &str, igdb: Option<i64>, steam: Option<i64>) -> Game {
        Game {
            id,
            data: GameInput {
                title: title.into(),
                igdb_id: igdb,
                steam_app_id: steam,
                ..GameInput::default()
            },
            time_to_beat: None,
            created_at: DateTime::UNIX_EPOCH,
            updated_at: DateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn finds_copies_by_title_or_by_the_same_game_elsewhere() {
        let library = Library {
            games: vec![
                game(1, "Hollow Knight", None, None),
                game(2, "hollow knight", None, Some(367520)),
                game(3, "Hollow Knight: Voidheart", None, Some(367520)),
                game(4, "Celeste", Some(9), None),
                game(5, "Celeste (2018)", Some(9), None),
                game(6, "Hades", None, None),
            ],
            ..Library::default()
        };
        // 1 and 2 by title, 3 joins them by Steam; 4 and 5 by IGDB.
        assert_eq!(groups(&library, &[]), vec![vec![1, 2, 3], vec![4, 5]]);
        // A group told apart stays apart, until a new copy changes it.
        assert_eq!(groups(&library, &[vec![4, 5]]), vec![vec![1, 2, 3]]);
    }
}
