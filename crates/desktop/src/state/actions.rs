//! What the user changes in the catalogue and the accounts, with its toasts.

use gpui_kit::{App, Window};
use uroboros_shared::{
    AddPlatformGame, GalleryOwner, GameInput, GameLink, HidePlatformGame, LogoPlace, MediaKind,
    Platform, PlatformGame, RemovedAnime, RemovedComic, RemovedFilm, RemovedGame, RemovedManga,
    RemovedSeries,
};

use super::{AppState, flatten, notify_error};
use crate::{
    api::{Api, ApiError, ApiResult, Subject},
    edit::{Edit, IntoEdits},
    format,
    nav::Route,
    toast,
};

/// Sends a request, then runs `done` in the window. Failures become a notification.
pub fn submit<T, F>(
    window: &mut Window,
    cx: &mut App,
    request: impl FnOnce(Api) -> F,
    done: impl FnOnce(ApiResult<T>, &mut Window, &mut App) + 'static,
) where
    T: Send + 'static,
    F: Future<Output = ApiResult<T>> + Send + 'static,
{
    let Some(api) = AppState::get(cx).api() else {
        notify_error("O catálogo ainda não abriu.", window, cx);
        return;
    };
    let request = api.spawn(request);
    window
        .spawn(cx, async move |cx| {
            let result = flatten(request.await);
            cx.update(|window, cx| {
                if let Err(error) = &result {
                    notify_error(error.to_string(), window, cx);
                }
                done(result, window, cx);
            })
            .ok();
        })
        .detach();
}

/// [`submit`] for a change to an anime, a manga or a comic, one at a time: one sent while another is on its
/// way would be built from what it was before that one, and undo it. A second one is dropped.
pub fn save_media<T, F>(
    kind: MediaKind,
    id: i64,
    window: &mut Window,
    cx: &mut App,
    request: impl FnOnce(Api) -> F,
    done: impl FnOnce(ApiResult<T>, &mut Window, &mut App) + 'static,
) where
    T: Send + 'static,
    F: Future<Output = ApiResult<T>> + Send + 'static,
{
    let started = AppState::global(cx).update(cx, |state, cx| {
        let started = state.start_saving(kind, id);
        cx.notify();
        started
    });
    if !started {
        return;
    }
    submit(window, cx, request, move |result, window, cx| {
        AppState::global(cx).update(cx, |state, cx| {
            state.done_saving(kind, id);
            cx.notify();
        });
        done(result, window, cx);
    });
}

/// [`submit`] for changes to the library: applies what the server answered to the copy in memory
/// and shows `message` on success.
pub fn change<T, F>(
    window: &mut Window,
    cx: &mut App,
    message: impl Into<toast::Message>,
    request: impl FnOnce(Api) -> F,
) where
    T: IntoEdits + Send + 'static,
    F: Future<Output = ApiResult<T>> + Send + 'static,
{
    let message = message.into();
    submit(window, cx, request, move |result, window, cx| {
        if let Ok(changed) = result {
            toast::success(message, window, cx);
            AppState::global(cx).update(cx, |state, cx| state.apply(changed.into_edits(), cx));
        }
    });
}

/// Changes a game and lets the user take it back while the toast is there: the undo puts back what
/// the game was just before.
pub fn change_game(
    id: i64,
    input: GameInput,
    message: impl Into<toast::Message>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(before) = AppState::get(cx).game(id).map(|game| game.data.clone()) else {
        return;
    };
    let message = message.into();
    submit(
        window,
        cx,
        move |api| async move { api.update_game(id, input).await },
        move |result, window, cx| {
            let Ok(game) = result else { return };
            AppState::global(cx).update(cx, |state, cx| state.apply(game.into_edits(), cx));
            toast::success_with_undo(message, undo_game(id, before), window, cx);
        },
    );
}

/// What a toast runs to put a game back as `before`, the undo of a change to it.
pub fn undo_game(id: i64, before: GameInput) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        let before = before.clone();
        change(window, cx, "Alteração desfeita", move |api| async move {
            api.update_game(id, before).await
        });
    }
}

/// What removing a game takes along, read from the library before it goes, for the undo.
fn removed_game(id: i64, state: &AppState) -> Option<RemovedGame> {
    let library = &state.library;
    Some(RemovedGame {
        game: state.game(id)?.clone(),
        finished: state.finished_of(id).cloned().collect(),
        accounts: (library.platform_games.iter())
            .filter(|game| game.game_id == Some(id))
            .map(|game| GameLink {
                platform: game.platform,
                external_id: game.external_id.clone(),
                finished_id: game.finished_id,
            })
            .collect(),
        collections: (library.collections.iter())
            .filter(|collection| collection.game_ids.contains(&id))
            .cloned()
            .collect(),
        up_next: match library.up_next.contains(&id) {
            true => library.up_next.clone(),
            false => Vec::new(),
        },
        gallery: state.images_of(GalleryOwner::Game(id)),
    })
}

/// Removes a game from the catalogue, and lets the user take it back while the toast is there,
/// with its playthroughs, links, collections, place in the queue and images.
pub fn remove_game(id: i64, window: &mut Window, cx: &mut App) {
    let Some(removed) = removed_game(id, AppState::get(cx)) else {
        return;
    };
    let told = toast::Message::about(removed.game.data.title.clone(), "Jogo removido");
    AppState::leave_game(id, cx);
    submit(
        window,
        cx,
        move |api| async move { api.delete_game(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::global(cx)
                .update(cx, |state, cx| state.apply(vec![Edit::GameRemoved(id)], cx));
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                submit(
                    window,
                    cx,
                    move |api| api.restore_game(removed),
                    |result, window, cx| {
                        if result.is_ok() {
                            AppState::global(cx).update(cx, |state, cx| state.reload(cx));
                            toast::success("Jogo de volta ao catálogo", window, cx);
                        }
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Removes an anime from the catalogue, and lets the user take it back while the toast is there, with its
/// watches and images.
pub fn remove_anime(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(anime) = state.anime(id).cloned() else {
        return;
    };
    let watched = state.watches_of(id).cloned().collect();
    let gallery = state.images_of(GalleryOwner::Anime(id));
    let told = toast::Message::about(anime.data.title.clone(), "Anime removido");
    let removed = RemovedAnime {
        anime,
        watched,
        gallery,
    };
    submit(
        window,
        cx,
        move |api| async move { api.delete_anime(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::leave_media(Route::AnimePage(id), cx);
            AppState::global(cx).update(cx, |state, cx| {
                state.apply(vec![Edit::AnimeRemoved(id)], cx)
            });
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                change(
                    window,
                    cx,
                    "Anime de volta ao catálogo",
                    move |api| async move {
                        api.restore_anime(&removed).await?;
                        let watched = removed.watched.into_iter().map(Edit::Watch);
                        let gallery = removed.gallery.into_iter().map(Edit::from);
                        Ok(std::iter::once(Edit::from(removed.anime))
                            .chain(watched)
                            .chain(gallery)
                            .collect::<Vec<_>>())
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Removes a manga from the catalogue, and lets the user take it back while the toast is there, with its
/// reads and images.
pub fn remove_manga(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(manga) = state.manga(id).cloned() else {
        return;
    };
    let read = state.reads_of(id).cloned().collect();
    let gallery = state.images_of(GalleryOwner::Manga(id));
    let told = toast::Message::about(manga.data.title.clone(), "Mangá removido");
    let removed = RemovedManga {
        manga,
        read,
        gallery,
    };
    submit(
        window,
        cx,
        move |api| async move { api.delete_manga(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::leave_media(Route::MangaPage(id), cx);
            AppState::global(cx).update(cx, |state, cx| {
                state.apply(vec![Edit::MangaRemoved(id)], cx)
            });
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                change(
                    window,
                    cx,
                    "Mangá de volta ao catálogo",
                    move |api| async move {
                        api.restore_manga(&removed).await?;
                        let read = removed.read.into_iter().map(Edit::Read);
                        let gallery = removed.gallery.into_iter().map(Edit::from);
                        Ok(std::iter::once(Edit::from(removed.manga))
                            .chain(read)
                            .chain(gallery)
                            .collect::<Vec<_>>())
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Removes a comic from the catalogue, and lets the user take it back while the toast is there, with its
/// reads and images.
pub fn remove_comic(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(comic) = state.comic(id).cloned() else {
        return;
    };
    let read = state.comic_reads_of(id).cloned().collect();
    let gallery = state.images_of(GalleryOwner::Comic(id));
    let told = toast::Message::about(comic.data.title.clone(), "Quadrinho removido");
    let removed = RemovedComic {
        comic,
        read,
        gallery,
    };
    submit(
        window,
        cx,
        move |api| async move { api.delete_comic(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::leave_media(Route::ComicPage(id), cx);
            AppState::global(cx).update(cx, |state, cx| {
                state.apply(vec![Edit::ComicRemoved(id)], cx)
            });
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                change(
                    window,
                    cx,
                    "Quadrinho de volta ao catálogo",
                    move |api| async move {
                        api.restore_comic(&removed).await?;
                        let read = removed.read.into_iter().map(Edit::ComicRead);
                        let gallery = removed.gallery.into_iter().map(Edit::from);
                        Ok(std::iter::once(Edit::from(removed.comic))
                            .chain(read)
                            .chain(gallery)
                            .collect::<Vec<_>>())
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Removes a film from the catalogue, and lets the user take it back while the toast is there, with
/// its watches and images.
pub fn remove_film(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(film) = state.film(id).cloned() else {
        return;
    };
    let watched = state.film_watches_of(id).cloned().collect();
    let gallery = state.images_of(GalleryOwner::Film(id));
    let told = toast::Message::about(film.data.title.clone(), "Filme removido");
    let removed = RemovedFilm {
        film,
        watched,
        gallery,
    };
    submit(
        window,
        cx,
        move |api| async move { api.delete_film(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::leave_media(Route::FilmPage(id), cx);
            AppState::global(cx)
                .update(cx, |state, cx| state.apply(vec![Edit::FilmRemoved(id)], cx));
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                change(
                    window,
                    cx,
                    "Filme de volta ao catálogo",
                    move |api| async move {
                        api.restore_film(&removed).await?;
                        let watched = removed.watched.into_iter().map(Edit::FilmWatch);
                        let gallery = removed.gallery.into_iter().map(Edit::from);
                        Ok(std::iter::once(Edit::from(removed.film))
                            .chain(watched)
                            .chain(gallery)
                            .collect::<Vec<_>>())
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Removes a series from the catalogue, and lets the user take it back while the toast is there, with
/// its watches and images.
pub fn remove_series(id: i64, window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let Some(series) = state.series(id).cloned() else {
        return;
    };
    let watched = state.series_watches_of(id).cloned().collect();
    let gallery = state.images_of(GalleryOwner::Series(id));
    let told = toast::Message::about(series.data.title.clone(), "Série removida");
    let removed = RemovedSeries {
        series,
        watched,
        gallery,
    };
    submit(
        window,
        cx,
        move |api| async move { api.delete_series(id).await },
        move |result, window, cx| {
            if result.is_err() {
                return;
            }
            AppState::leave_media(Route::SeriesPage(id), cx);
            AppState::global(cx).update(cx, |state, cx| {
                state.apply(vec![Edit::SeriesRemoved(id)], cx)
            });
            let undo = move |window: &mut Window, cx: &mut App| {
                let removed = removed.clone();
                change(
                    window,
                    cx,
                    "Série de volta ao catálogo",
                    move |api| async move {
                        api.restore_series(&removed).await?;
                        let watched = removed.watched.into_iter().map(Edit::SeriesWatch);
                        let gallery = removed.gallery.into_iter().map(Edit::from);
                        Ok(std::iter::once(Edit::from(removed.series))
                            .chain(watched)
                            .chain(gallery)
                            .collect::<Vec<_>>())
                    },
                );
            };
            toast::success_with_undo(told, undo, window, cx);
        },
    );
}

/// Keeps where the user put the logo of a game. The page shows it as it was being placed until it
/// is saved, so that it does not jump back for a moment.
pub fn save_logo_place(subject: Subject, place: LogoPlace, window: &mut Window, cx: &mut App) {
    // The usual place is no choice.
    let place = (place != LogoPlace::default()).then_some(place);
    let state = AppState::get(cx);
    let finish = |result: ApiResult<Edit>, window: &mut Window, cx: &mut App| {
        if let Ok(edit) = result {
            toast::success("Logotipo ajustado", window, cx);
            AppState::global(cx).update(cx, |state, cx| {
                state.placing_logo = None;
                state.apply(vec![edit], cx);
            });
        }
    };
    match subject {
        Subject::Game(id) => {
            let Some(mut input) = state.game(id).map(|game| game.data.clone()) else {
                return;
            };
            input.logo_place = place;
            submit(
                window,
                cx,
                move |api| async move { api.update_game(id, input).await.map(Edit::from) },
                finish,
            );
        }
        // Only a game of the catalogue has a page, and a logo to place.
        Subject::Account(..) => {}
    }
}

/// Adds an account game to the catalogue, as a new game linked to it.
pub fn add_to_catalogue(request: AddPlatformGame, window: &mut Window, cx: &mut App) {
    change(window, cx, "Catálogo atualizado", move |api| async move {
        let platform = request.platform;
        let external_id = request.external_id.clone();
        let game = api.add_platform_game(request).await?;
        let linked = Edit::Linked {
            platform,
            external_id,
            game_id: game.id,
        };
        Ok(vec![Edit::from(game), linked])
    });
}

/// Syncs one account, tells how it went and reloads the library. `done` runs either way.
pub fn sync_account(
    platform: Platform,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(&mut App) + 'static,
) {
    AppState::global(cx).update(cx, |state, cx| {
        state.syncing.push(platform);
        cx.notify();
    });
    submit(
        window,
        cx,
        move |api| api.sync_platform(platform),
        move |result, window, cx| {
            AppState::global(cx).update(cx, |state, cx| {
                if let Some(at) = state.syncing.iter().position(|each| *each == platform) {
                    state.syncing.remove(at);
                }
                cx.notify();
            });
            done(cx);
            if let Ok(report) = &result {
                let found = format::count(report.total, "jogo encontrado", "jogos encontrados");
                let updated = format!("{} atualizada", format::platform(platform));
                let message = toast::Message::new(updated).detail(found);
                toast::success(message, window, cx);
                if let Some(error) = &report.wishlist_error {
                    let message = match platform {
                        Platform::Steam => "A lista de desejos da Steam não foi atualizada. Confira se o perfil e os detalhes dos jogos estão públicos.".into(),
                        _ => format!("A lista de desejos não foi atualizada. {error}"),
                    };
                    toast::warning(message, window, cx);
                }
                if let Some(error) = &report.family_error {
                    let message =
                        format!("Os jogos da Família Steam não foram atualizados. {error}");
                    toast::warning(message, window, cx);
                }
                AppState::global(cx).update(cx, |state, cx| state.reload(cx));
            } else if platform == Platform::Playstation
                && matches!(result, Err(ApiError::Upstream(_)))
            {
                // The server may have just learned that the PlayStation sign-in expired.
                AppState::global(cx).update(cx, |state, cx| state.reload(cx));
            }
        },
    );
}

/// [`sync_account`] for every account the server can sync.
pub fn sync_accounts(window: &mut Window, cx: &mut App) {
    let state = AppState::get(cx);
    let platforms: Vec<_> = Platform::ALL
        .into_iter()
        .filter(|&platform| state.is_configured(platform))
        .collect();
    if platforms.is_empty() {
        notify_error("Nenhuma conta está conectada.", window, cx);
        return;
    }
    for platform in platforms {
        sync_account(platform, window, cx, |_| {});
    }
}

/// Hides an account game from its account, or brings it back.
pub fn set_hidden(game: &PlatformGame, hidden: bool, window: &mut Window, cx: &mut App) {
    let request = HidePlatformGame {
        platform: game.platform,
        external_id: game.external_id.clone(),
        hidden,
    };
    let game = game.clone();
    let request = move |api: Api| async move { api.hide_platform_game(request).await };
    submit(window, cx, request, move |result, window, cx| {
        let Ok(changed) = result else { return };
        AppState::global(cx).update(cx, |state, cx| state.apply(changed.into_edits(), cx));
        if !hidden {
            let message = toast::Message::about(game.name, "Voltou a aparecer");
            return toast::success(message, window, cx);
        }
        let message = toast::Message::about(game.name.clone(), "Jogo ocultado da conta");
        // A hidden game leaves the list, so undoing is the quick way to get it back.
        let shown = game.clone();
        let undo = move |window: &mut Window, cx: &mut App| set_hidden(&shown, false, window, cx);
        toast::success_with_undo(message, undo, window, cx);
    });
}

/// Brings back every game hidden from its account, with one message for them all. Should one fail,
/// those shown before it are still shown.
pub fn show_all_hidden(games: Vec<PlatformGame>, window: &mut Window, cx: &mut App) {
    let request = move |api: Api| async move {
        let mut shown = Vec::new();
        for game in games {
            let request = HidePlatformGame {
                platform: game.platform,
                external_id: game.external_id,
                hidden: false,
            };
            match api.hide_platform_game(request).await {
                Ok(game) => shown.push(game),
                Err(error) => return Ok((shown, Some(error.to_string()))),
            }
        }
        Ok((shown, None))
    };
    submit(window, cx, request, move |result, window, cx| {
        let Ok((shown, failed)) = result else { return };
        let count = shown.len();
        AppState::global(cx).update(cx, |state, cx| {
            for game in shown {
                state.apply(game.into_edits(), cx);
            }
        });
        match failed {
            Some(error) => notify_error(error, window, cx),
            None if count == 1 => toast::success("1 jogo voltou a aparecer", window, cx),
            None => toast::success(format!("{count} jogos voltaram a aparecer"), window, cx),
        }
    });
}
