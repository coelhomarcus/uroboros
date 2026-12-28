//! Dialog that records where an anime, a manga or a comic stands away from its page, as that of the
//! games ([`super::record_game`]): the standing first, then which one it is of.

use std::{cmp::Reverse, marker::PhantomData};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, WindowExt as _,
    input::{Input as InputField, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

use super::media::{self, Input as _, Media, stand};
use crate::{
    format,
    nav::MediaShelf,
    state::AppState,
    theme, toast,
    views::{
        add_media::AddMedia,
        game_form::text_input,
        link::{MAX_RESULTS, names, on_typing, result_list, result_row},
        media_form::standings,
        record_game::elsewhere_footer,
        watch_form::WatchForm,
    },
    widgets::{dialog_title, poster},
};

pub struct RecordMedia<M> {
    shelf: MediaShelf,
    search: Entity<InputState>,
    _search_changed: Subscription,
    _of: PhantomData<M>,
}

impl<M: Media> RecordMedia<M> {
    /// Starts on the shelf in sight, and on those seen to their end where there is none.
    pub fn open(shelf: Option<MediaShelf>, window: &mut Window, cx: &mut App) {
        let shelf =
            (shelf.filter(|shelf| *shelf != MediaShelf::NoStatus)).unwrap_or(MediaShelf::Done);
        let (one, _) = M::GROUP.names();
        let search = text_input("", M::TEXT.search, window, cx);
        let focus = search.clone();
        let view = cx.new(|cx| Self {
            shelf,
            _search_changed: on_typing(&search, cx),
            search,
            _of: PhantomData,
        });
        crate::widgets::open_dialog(window, cx, move |dialog, _, _| {
            let chosen = view.clone();
            // One the catalogue does not have is added where it stands in one go.
            let footer = elsewhere_footer(one, move |window, cx| {
                let this = chosen.read(cx);
                let (shelf, name) = (this.shelf, this.search.read(cx).value());
                window.close_dialog(cx);
                AddMedia::<M>::open_named(&name, shelf, window, cx);
            });
            dialog
                .title(dialog_title(format!("Registrar {one}"), None))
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

/// Puts one of the catalogue where the user said. One seen to its end still has its form to save.
fn record<M: Media>(id: i64, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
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

impl<M: Media> Render for RecordMedia<M> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shelf = self.shelf;
        let query = self.search.read(cx).value();
        let state = AppState::get(cx);
        // One can be seen again, but not put where it already is.
        let is_there = |work: &M| shelf != MediaShelf::Done && work.data().shelf() == shelf;
        let mut works: Vec<&M> = (M::all(&state.library).iter())
            .filter(|work| media::is_found(*work, &query))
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
        let is_cut = works.len() > MAX_RESULTS;
        let works: Vec<(M, usize)> = (works.into_iter().take(MAX_RESULTS))
            .map(|work| (work.clone(), M::entries_of(state, work.id()).len()))
            .collect();
        let rows = (works.into_iter())
            .map(|(work, times)| {
                let id = work.id();
                let is_there = is_there(&work);
                let stands = work.data().shelf();
                let times = times_done::<M>(times);
                let details = match stands {
                    MediaShelf::NoStatus => times,
                    _ if is_there => format!("Já em {}", stands.title(M::KIND)),
                    _ => format!("{} · {times}", stand::<M>(stands).label),
                };
                let data = work.data().fields();
                let cover = data.cover_url.map(String::as_str);
                result_row(("recorded-media", id as u64))
                    .child(poster(data.title, cover, data.cover_explicit, px(32.), cx))
                    .child(names(
                        crate::widgets::highlight(data.title.clone(), &query),
                        details,
                    ))
                    .map(|row| match is_there {
                        true => row.opacity(0.5).cursor_default(),
                        false => row.on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            record::<M>(id, shelf, window, cx);
                        }),
                    })
                    .into_any_element()
            })
            .collect();
        let view = cx.entity().downgrade();
        let pick = move |shelf: MediaShelf, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.shelf = shelf;
                cx.notify();
            })
            .ok();
        };
        v_flex()
            .pt_2()
            .gap_3()
            .child(standings::<M>(shelf, pick))
            .child(
                InputField::new(&self.search)
                    .prefix(Icon::new(IconName::Search).size_4())
                    .cleanable(true),
            )
            .child(result_list(rows, is_cut))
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
