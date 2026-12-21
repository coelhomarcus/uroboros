//! The tab of the games hidden from their accounts: a search to hide one, and those hidden.

use crate::widgets::Button;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, input::Input};
use gpui_kit::{prelude::*, *};
use uroboros_shared::PlatformGame;

use super::{Section, SettingsView, line, section, setting_note};
use crate::{
    format,
    state::{AppState, set_hidden, show_all_hidden},
    theme::{self, TypeScale as _, color},
    widgets::{Glassy as _, platform_logo},
};

impl SettingsView {
    /// Account games kept out of the account pages, and a search to hide more.
    pub(super) fn hidden_games(&self, cx: &mut Context<Self>) -> [Section; 2] {
        const MAX_MATCHES: usize = 6;
        let state = AppState::get(cx);
        let query = self.hide_search.read(cx).value();
        let mut hidden: Vec<PlatformGame> = state
            .library
            .platform_games
            .iter()
            .filter(|game| game.hidden)
            .cloned()
            .collect();
        hidden.sort_by_key(|game| format::fold(&game.name));
        let matches: Vec<PlatformGame> = if query.trim().is_empty() {
            vec![]
        } else {
            state
                .library
                .platform_games
                .iter()
                .filter(|game| !game.hidden && format::matches(&game.name, &query))
                .take(MAX_MATCHES)
                .cloned()
                .collect()
        };
        let row = |id: (&'static str, usize), game: PlatformGame, hide: bool| {
            let label = if hide { "Ocultar" } else { "Mostrar" };
            line()
                .id(id)
                .py_2p5()
                .min_h(px(52.))
                .gap_3()
                .child(platform_logo((id.0, id.1 + 50_000), game.platform, px(16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(crate::widgets::highlight(
                            game.name.clone(),
                            if hide { &query } else { "" },
                        )),
                )
                .child(
                    Button::new(id)
                        .glassy()
                        .icon(if hide {
                            IconName::EyeOff
                        } else {
                            IconName::Eye
                        })
                        .label(label)
                        .on_click(move |_, window, cx| set_hidden(&game, hide, window, cx)),
                )
        };
        let searching = !query.trim().is_empty();
        let found = matches.len();
        let all = hidden.clone();
        let show_all = Button::new("show-all-hidden")
            .glassy()
            .icon(IconName::Eye)
            .label("Mostrar todos")
            .disabled(hidden.is_empty())
            .on_click(move |_, window, cx| show_all_hidden(all.clone(), window, cx));
        let search = section("Ocultar um jogo")
            .about(
                "Para o que você não quer ver de jeito nenhum, como demos, ferramentas e jogos de \
                 graça que nunca vai jogar.",
            )
            .child(
                line().child(
                    Input::new(&self.hide_search)
                        .prefix(Icon::new(IconName::Search).size_4())
                        .cleanable(true),
                ),
            )
            .children(
                matches
                    .into_iter()
                    .enumerate()
                    .map(|(index, game)| row(("hide-match", index), game, true)),
            )
            .when(searching && found == 0, |this| {
                this.child(setting_note(
                    "Nenhum jogo visível das contas tem esse nome.",
                ))
            })
            .footnote(
                "Um jogo oculto some da página da conta e das contagens, como se você não o \
                 tivesse. Ele continua sincronizado e vinculado ao catálogo.",
            );
        let count = hidden.len();
        let list = section("Ocultos")
            .aside(
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .when(count > 0, |this| this.child(count.to_string())),
            )
            .action(show_all)
            .when(hidden.is_empty(), |this| {
                this.child(setting_note("Nenhum jogo oculto."))
            })
            .children(
                hidden
                    .into_iter()
                    .enumerate()
                    .map(|(index, game)| row(("show-hidden", index), game, false)),
            );
        [search, list]
    }
}
