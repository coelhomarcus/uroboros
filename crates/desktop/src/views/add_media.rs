//! What the dialog that adds ([`super::add`]) needs to add an anime, a manga, a comic and the rest.

use std::{cmp::Reverse, rc::Rc};

use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaSource;

use super::media::{self, Input as _, Media, stand};
use crate::{
    format,
    nav::{Group, MediaShelf},
    state::AppState,
    toast,
    views::{
        add::{Adds, Mine},
        media_form::{MediaForm, standings},
        media_search::Works,
        watch_form::WatchForm,
    },
    widgets::poster,
};

impl<M: Media> Adds for Works<M> {
    type Standing = MediaShelf;
    type New = M::Input;
    type Form = MediaForm<M>;

    const GROUP: Group = M::GROUP;
    const NAME_IT: &'static str = M::TEXT.name_it;

    fn standing(shelf: MediaShelf) -> MediaShelf {
        shelf
    }

    fn shelf(standing: MediaShelf) -> MediaShelf {
        standing
    }

    fn cards(
        chosen: MediaShelf,
        pick: impl Fn(MediaShelf, &mut Window, &mut App) + Clone + 'static,
    ) -> Div {
        standings::<M>(chosen, pick)
    }

    fn mine(shelf: MediaShelf, query: &str, known: &[i64], most: usize, cx: &mut App) -> Vec<Mine> {
        let state = AppState::get(cx);
        // One can be seen again, but not put where it already is.
        let is_there = |work: &M| shelf != MediaShelf::Done && work.data().shelf() == shelf;
        let mut works: Vec<&M> = (M::all(&state.library).iter())
            .filter(|work| known.contains(&work.id()) || media::is_found(*work, query))
            .collect();
        // Somebody who got to the end of one was most likely at it, and touched it lately.
        works.sort_by_cached_key(|work| {
            (
                is_there(work),
                shelf == MediaShelf::Done && work.data().shelf() != MediaShelf::Current,
                Reverse(work.updated_at()),
                format::fold(work.data().fields().title),
            )
        });
        let works: Vec<(M, usize)> = (works.into_iter().take(most))
            .map(|work| (work.clone(), M::entries_of(state, work.id()).len()))
            .collect();
        (works.into_iter())
            .map(|(work, times)| {
                let stands = work.data().shelf();
                let times = times_done::<M>(times);
                let data = work.data().fields();
                let cover = data.cover_url.map(String::as_str);
                Mine {
                    id: work.id(),
                    title: data.title.clone(),
                    details: match stands {
                        MediaShelf::NoStatus => times,
                        _ => format!("{} · {times}", stand::<M>(stands).label),
                    },
                    cover: poster(data.title, cover, data.cover_explicit, px(32.), cx)
                        .into_any_element(),
                    action: match shelf {
                        MediaShelf::Done => Some(format!("Marcar como {}", M::GROUP.done().0)),
                        _ if is_there(&work) => None,
                        _ => Some(format!("Mover para {}", shelf.title(M::KIND))),
                    },
                }
            })
            .collect()
    }

    fn put(id: i64, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
        let Some(work) = M::find(AppState::get(cx), id).cloned() else {
            return;
        };
        if shelf == MediaShelf::Done {
            return WatchForm::open_new(&work, window, cx);
        }
        let fields = work.data().fields();
        let what = format!("Agora em {}", shelf.title(M::KIND));
        let message =
            toast::Message::about(fields.title.clone(), what).covers([media::toast_cover(&fields)]);
        media::put_on_saying::<M>(id, shelf, message, window, cx);
    }

    fn found((_, found): &(MediaSource, M::Input)) -> M::Input {
        found.clone()
    }

    fn typed(title: &str) -> M::Input {
        let mut typed = M::Input::default();
        *typed.fields_mut().title = title.to_owned();
        typed
    }

    fn form(
        new: M::Input,
        shelf: MediaShelf,
        on_back: Rc<dyn Fn(&mut App)>,
        window: &mut Window,
        cx: &mut Context<MediaForm<M>>,
    ) -> MediaForm<M> {
        MediaForm::add(new, shelf, on_back, window, cx)
    }

    fn stand(
        form: &mut MediaForm<M>,
        shelf: MediaShelf,
        window: &mut Window,
        cx: &mut Context<MediaForm<M>>,
    ) {
        form.stand(shelf, window, cx);
    }

    fn is_dirty(form: &MediaForm<M>, cx: &App) -> bool {
        form.is_dirty(cx)
    }

    fn save(form: &mut MediaForm<M>, window: &mut Window, cx: &mut Context<MediaForm<M>>) {
        form.save(window, cx);
    }

    fn name(form: &MediaForm<M>) -> Option<SharedString> {
        form.name()
    }

    fn footer(form: &Entity<MediaForm<M>>, cx: &App) -> Div {
        MediaForm::footer(form, cx)
    }
}

/// "Ainda não assistido", "Lido 2 vezes".
fn times_done<M: Media>(count: usize) -> String {
    match count {
        0 => format!("Ainda não {}", M::GROUP.done().0),
        1 => format!("{} 1 vez", M::TEXT.done),
        count => format!("{} {count} vezes", M::TEXT.done),
    }
}
