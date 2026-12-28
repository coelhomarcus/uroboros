//! Dialog to record or edit one time an anime was watched, or a manga or a comic read, to its end, laid
//! out as that of a finished game. Only the user writes these.

use std::marker::PhantomData;

use gpui_kit::component::{
    WindowExt as _,
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaKind;

use super::media::{self, Input as _, Media, Record};
use crate::{
    state::{AppState, notify_error, submit},
    theme, toast,
    views::{
        date_field::DateField,
        game_form::date_input,
        media_form::form_body,
        playthrough_fields::{RatingPicker, playthrough_dates},
        sequels,
    },
    widgets::{dialog_title, field, form_footer, open_form_dialog},
};

/// Everything the user can change in the form.
type Fields = ([SharedString; 3], Option<u8>);

pub struct WatchForm<M: Media> {
    /// What was seen, by its id in the catalogue.
    work: i64,
    entry_id: Option<i64>,
    started_on: Entity<DateField>,
    finished_on: Entity<DateField>,
    notes: Entity<TextareaState>,
    rating: Entity<RatingPicker>,
    saving: bool,
    /// The fields as the form opened, to tell whether anything was changed.
    opened: Option<Fields>,
    _of: PhantomData<M>,
}

impl<M: Media> WatchForm<M> {
    /// Records that the user saw `work` to its end. When is theirs to say: nothing is filled in but
    /// the start they gave it.
    pub fn open_new(work: &M, window: &mut Window, cx: &mut App) {
        let data = work.data().fields();
        let record = Record {
            started_on: data.started_on,
            ..Record::default()
        };
        let title = data.title.clone();
        Self::open(work.id(), title, None, record, window, cx);
    }

    /// Changes `record`, the time `entry` that `work` was seen.
    pub fn open_edit(entry: i64, work: i64, record: Record, window: &mut Window, cx: &mut App) {
        let Some(found) = M::find(AppState::get(cx), work) else {
            return;
        };
        let title = found.data().fields().title.clone();
        Self::open(work, title, Some(entry), record, window, cx);
    }

    fn open(
        work: i64,
        title: String,
        entry_id: Option<i64>,
        record: Record,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name: SharedString = title.into();
        let action: SharedString = match entry_id {
            Some(_) => "Editar registro".into(),
            None => {
                let (one, _) = M::GROUP.names();
                format!("Registrar {one} {}", M::GROUP.done().0).into()
            }
        };
        let form = cx.new(|cx| Self::new(work, entry_id, record, window, cx));
        let edited = form.clone();
        let is_dirty = move |cx: &App| edited.read(cx).is_dirty(cx);
        open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
            let on_enter = form.clone();
            dialog
                .title(dialog_title(action.clone(), Some(name.clone())))
                .w(theme::DIALOG_MD)
                .centered()
                .footer(Self::footer(&form, cx))
                .on_ok(move |_, window, cx| {
                    on_enter.update(cx, |form, cx| form.save(window, cx));
                    false
                })
                .child(form.clone())
        });
    }

    fn new(
        work: i64,
        entry_id: Option<i64>,
        record: Record,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut form = Self {
            work,
            entry_id,
            started_on: date_input(record.started_on, window, cx),
            finished_on: date_input(record.finished_on, window, cx),
            notes: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(5)
                    .placeholder(M::TEXT.thoughts)
                    .default_value(record.notes)
            }),
            rating: cx.new(|_| RatingPicker::new(record.rating)),
            saving: false,
            opened: None,
            _of: PhantomData,
        };
        form.opened = Some(form.fields(cx));
        form
    }

    fn fields(&self, cx: &App) -> Fields {
        (
            [
                self.started_on.read(cx).text(cx),
                self.finished_on.read(cx).text(cx),
                self.notes.read(cx).value(),
            ],
            self.rating.read(cx).rating,
        )
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.opened.as_ref() != Some(&self.fields(cx))
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let dates = (
            self.started_on.read(cx).date(cx),
            self.finished_on.read(cx).date(cx),
        );
        let (Ok(started_on), Ok(finished_on)) = dates else {
            return notify_error("Use datas no formato dd/mm/aaaa.", window, cx);
        };
        if let (Some(start), Some(finish)) = (started_on, finished_on)
            && finish < start
        {
            return notify_error("O término está antes do início.", window, cx);
        }
        let record = Record {
            started_on,
            finished_on,
            notes: self.notes.read(cx).value().trim().to_owned(),
            rating: self.rating.read(cx).rating,
        };
        let rating = record.rating;
        let (entry_id, work) = (self.entry_id, self.work);
        self.saving = true;
        cx.notify();
        let form = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| M::record(api, entry_id, work, record),
            move |result, window, cx| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    cx.notify();
                })
                .ok();
                let Ok(edit) = result else { return };
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                window.close_dialog(cx);
                match entry_id {
                    None => tell_done::<M>(work, rating, window, cx),
                    Some(_) => toast::success("Registro atualizado", window, cx),
                }
            },
        );
    }

    fn footer(form: &Entity<Self>, cx: &App) -> Div {
        let this = form.read(cx);
        let label = match this.entry_id {
            Some(_) => "Salvar".to_owned(),
            None => format!("Registrar {}", M::GROUP.done().0),
        };
        let saving = this.saving;
        let form = form.clone();
        form_footer(None, label, saving, move |window, cx| {
            form.update(cx, |form, cx| form.save(window, cx));
        })
    }
}

/// Celebrates the one just seen to its end, and offers what goes on from it.
pub fn tell_done<M: Media>(id: i64, rating: Option<u8>, window: &mut Window, cx: &mut App) {
    let Some(work) = M::find(AppState::get(cx), id) else {
        return;
    };
    let fields = work.data().fields();
    let message = toast::Message::new(fields.title.clone())
        .label(M::TEXT.done)
        .covers([media::toast_cover(&fields)])
        .rating(rating);
    toast::finished(message, window, cx);
    if M::KIND == MediaKind::Anime {
        sequels::offer(id, cx);
    }
}

impl<M: Media> Render for WatchForm<M> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            .child(self.rating.clone())
            .child(playthrough_dates(&self.started_on, &self.finished_on))
            .child(field("Avaliação", Textarea::new(&self.notes)));
        let shown = M::find(AppState::get(cx), self.work).map(|work| work.data().clone());
        match shown {
            Some(input) => form_body::<M>(&input, controls, cx),
            None => div().child(controls),
        }
    }
}
