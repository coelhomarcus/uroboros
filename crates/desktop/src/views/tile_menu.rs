//! The right-click menu of a tile: the quick changes that do not need the page of the game.

use gpui_kit::assets::IconName;
use gpui_kit::{prelude::*, *};
use uroboros_shared::{AddPlatformGame, GameStatus, MediaKind, Platform, PlatformGame};

use crate::{
    format,
    menu::{Menu, MenuItem, context_menu},
    state::{AppState, add_to_catalogue, change, change_game, set_hidden},
    views::{
        collections, finished_form::FinishedForm, game_page::status_icon, link::LinkDialog, manage,
        media::of_kind, media_menu,
    },
};

/// What a tile stands for, by id. The menu reads the rest from the state when it opens, so that
/// tiles stay cheap to build and the menu never acts on an old copy.
#[derive(Clone, Default)]
pub struct TileMenu {
    /// The catalogue game, whose status the menu changes.
    game: Option<i64>,
    /// The playthrough of "Zerados" the tile shows, whose rating the menu changes.
    playthrough: Option<i64>,
    /// The account game the tile shows, which the menu hides.
    account: Option<(Platform, String)>,
    /// The tile is on the page of its account, where the user says which game of the catalogue it is.
    can_link: bool,
    /// The same game in other accounts, to hide there too.
    others: Vec<(Platform, String)>,
    /// The collection the tile is shown in, whose order and tiers the menu changes.
    collection: Option<i64>,
    /// The anime, the manga or the comic the tile shows, and the time it was seen when the tile is of one.
    media: Option<(MediaKind, i64, Option<i64>)>,
}

impl TileMenu {
    pub fn game(id: i64) -> Self {
        Self {
            game: Some(id),
            ..Self::default()
        }
    }

    pub fn media(kind: MediaKind, id: i64, entry: Option<i64>) -> Self {
        Self {
            media: Some((kind, id, entry)),
            ..Self::default()
        }
    }

    pub fn playthrough(game: i64, entry: i64) -> Self {
        Self {
            playthrough: Some(entry),
            ..Self::game(game)
        }
    }

    /// A wished game and what it is on each wishlist.
    pub fn wished(game: Option<i64>, copies: &[&PlatformGame]) -> Self {
        let mut copies = (copies.iter()).map(|copy| (copy.platform, copy.external_id.clone()));
        Self {
            game,
            account: copies.next(),
            others: copies.collect(),
            ..Self::default()
        }
    }

    /// A game on the page of its account, and the one of the catalogue it is.
    pub fn account(game: Option<i64>, account: (Platform, String)) -> Self {
        Self {
            game,
            account: Some(account),
            can_link: true,
            ..Self::default()
        }
    }

    /// The tile is shown among the games of a collection.
    pub fn in_collection(self, collection: i64) -> Self {
        Self {
            collection: Some(collection),
            ..self
        }
    }

    fn is_empty(&self) -> bool {
        self.game.is_none() && self.account.is_none() && self.media.is_none()
    }

    /// Gives the menu to an element, if there is anything to offer. `build` is told whether the menu
    /// is open, to light the element as the pointer does: that is what the menu is about, once the
    /// pointer is on the menu and no longer on it.
    pub fn on(
        self,
        id: ElementId,
        build: impl FnOnce(bool) -> Stateful<Div> + 'static,
    ) -> AnyElement {
        if self.is_empty() {
            return build(false).into_any_element();
        }
        context_menu(id, build, move |_, cx| self.build(cx))
    }

    pub fn build(&self, cx: &App) -> Menu {
        if let Some((kind, id, entry)) = self.media {
            return of_kind!(kind, M => media_menu::tile_menu::<M>(id, entry, cx));
        }
        let state = AppState::get(cx);
        let game = self.game.and_then(|id| state.game(id)).cloned();
        let entry = self
            .playthrough
            .and_then(|id| state.library.finished.iter().find(|entry| entry.id == id))
            .cloned();
        let in_account = |(platform, id): &(Platform, String)| {
            (state.library.platform_games.iter())
                .find(|game| game.platform == *platform && game.external_id == *id)
                .cloned()
        };
        let account = self.account.as_ref().and_then(in_account);
        let others = self.others.iter().filter_map(in_account);
        let hideable: Vec<_> = account.clone().into_iter().chain(others).collect();

        let mut menu = Menu::new().min_w(px(220.));
        let managed = game.clone();
        if let Some(game) = game {
            let current = game.data.status;
            menu = menu.submenu(IconName::Layers, "Situação", {
                let id = game.id;
                let menu = Menu::new().item(
                    MenuItem::new("Zerado", IconName::Trophy)
                        .on_click(move |window, cx| FinishedForm::open_new(id, window, cx)),
                );
                let item = |status: Option<GameStatus>| {
                    let label = status.map_or("Sem situação", format::status);
                    let id = game.id;
                    let mut input = game.data.clone();
                    input.status = status;
                    MenuItem::new(label, status.map_or(IconName::CircleDashed, status_icon))
                        .checked(current == status)
                        .on_click(move |window, cx| {
                            let input = input.clone();
                            change_game(id, input, "Situação atualizada", window, cx);
                        })
                };
                GameStatus::ALL
                    .into_iter()
                    .fold(menu, |menu, status| menu.item(item(Some(status))))
                    .separator()
                    .item(item(None))
            });
        } else if let Some(account) = account.clone() {
            // Not in the catalogue yet: a status is what it enters with.
            menu = menu.submenu(IconName::Plus, "Adicionar ao catálogo", {
                let item = |status: Option<GameStatus>| {
                    let request = AddPlatformGame {
                        platform: account.platform,
                        external_id: account.external_id.clone(),
                        game_id: None,
                        status,
                    };
                    MenuItem::new(
                        status.map_or("Sem situação", format::status),
                        status.map_or(IconName::CircleDashed, status_icon),
                    )
                    .on_click(move |window, cx| add_to_catalogue(request.clone(), window, cx))
                };
                let source = account.clone();
                let finished =
                    MenuItem::new("Zerado", IconName::Trophy).on_click(move |window, cx| {
                        FinishedForm::open_from_account(&source, window, cx)
                    });
                (GameStatus::ALL.into_iter())
                    .fold(Menu::new().item(finished), |menu, status| {
                        menu.item(item(Some(status)))
                    })
                    .separator()
                    .item(item(None))
            });
        }
        if let Some(account) = account.clone().filter(|_| self.can_link) {
            let label = match account.game_id {
                Some(_) => "Mudar o vínculo…",
                None => "Já está na Biblioteca…",
            };
            menu = menu.item(
                MenuItem::new(label, IconName::Link)
                    .on_click(move |window, cx| LinkDialog::open(account.clone(), window, cx)),
            );
        }

        // A rating belongs to a playthrough, so only the tile of one offers it. It changes that
        // playthrough because the user asked; no other entry is made or touched.
        if let Some(entry) = entry {
            let current = entry.data.rating;
            menu = menu.submenu(IconName::Star, "Nota", {
                let menu = Menu::new();
                let item = |rating: Option<u8>| {
                    let label = rating.map_or("Sem nota".to_owned(), |r| format!("{r} de 10"));
                    let id = entry.id;
                    let mut input = entry.data.clone();
                    input.rating = rating;
                    MenuItem::new(
                        label,
                        if rating.is_some() {
                            IconName::Star
                        } else {
                            IconName::CircleDashed
                        },
                    )
                    .checked(current == rating)
                    .on_click(move |window, cx| {
                        let input = input.clone();
                        change(window, cx, "Nota atualizada", move |api| async move {
                            api.update_finished(id, input).await
                        });
                    })
                };
                (1..=10)
                    .rev()
                    .fold(menu, |menu, rating| menu.item(item(Some(rating))))
                    .separator()
                    .item(item(None))
            });
        }

        let collection = (self.collection)
            .and_then(|id| (state.library.collections.iter()).find(|c| c.id == id))
            .zip(self.game)
            .filter(|(collection, game)| collection.game_ids.contains(game));
        if let Some((collection, game)) = collection {
            menu = menu.submenu(
                IconName::Award,
                "Nível na coleção",
                collections::tier_menu(collection, game),
            );
            if let Some(positions) = collections::position_menu(collection, game) {
                menu = menu.submenu(IconName::ArrowUpDown, "Posição na coleção", positions);
            }
        }

        if let Some(game) = managed {
            menu = menu.submenu(
                IconName::Settings,
                "Gerenciar",
                manage::game_items(Menu::new().min_w(px(240.)), &game, cx),
            );
        }

        if !hideable.is_empty() {
            menu = menu.separator();
        }
        // The account forgets the game: it leaves every list of that account.
        hideable.into_iter().fold(menu, |menu, account| {
            let label = format!("Ocultar da conta {}", format::platform(account.platform));
            menu.item(
                MenuItem::new(label, IconName::EyeOff)
                    .on_click(move |window, cx| set_hidden(&account, true, window, cx)),
            )
        })
    }
}
