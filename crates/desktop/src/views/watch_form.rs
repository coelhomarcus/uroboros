//! Dialog to record or edit one time an anime was watched, or a manga read, to its end. Only the user
//! writes these.

use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaKind;

use super::media::{self, Input as _, Media, Record};
use crate::{
    state::{AppState, notify_error, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        date_field::DateField,
        game_form::{COVER_WIDTH, date_input},
        playthrough_fields::{RatingPicker, playthrough_dates},
        sequels,
    },
    widgets::{dialog_title, field, form_footer, open_form_dialog, poster},
};

/// Everything the user can change in the form.
type Fields = ([SharedString; 3], Option<u8>);

/// What was seen to its end: one of the catalogue, or one added with this record, which saving the
/// form creates first. Until then nothing is in the catalogue, so giving up leaves nothing behind.
#[derive(Clone)]
enum Work<I> {
    Known(i64),
    New(Box<I>),
}

pub struct WatchForm<M: Media> {
    work: Work<M::Input>,
    entry_id: Option<i64>,
    started_on: Entity<DateField>,
    finished_on: Entity<DateField>,
    notes: Entity<TextareaState>,
    rating: Entity<RatingPicker>,
    saving: bool,
    /// The fields as the form opened, to tell whether anything was changed.
    opened: Option<Fields>,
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
        Self::open(Work::Known(work.id()), title, None, record, window, cx);
    }

    /// Adds one the user has seen already, with the record of it, in one go.
    pub fn open_to_add(input: M::Input, window: &mut Window, cx: &mut App) {
        let title = input.fields().title.clone();
        let work = Work::New(Box::new(input));
        Self::open(work, title, None, Record::default(), window, cx);
    }

    /// Changes `record`, the time `entry` that `work` was seen.
    pub fn open_edit(entry: i64, work: i64, record: Record, window: &mut Window, cx: &mut App) {
        let Some(found) = M::find(AppState::get(cx), work) else {
            return;
        };
        let title = found.data().fields().title.clone();
        Self::open(Work::Known(work), title, Some(entry), record, window, cx);
    }

    /// What was seen, as the catalogue has it now.
    fn shown<'a>(&'a self, cx: &'a App) -> Option<&'a M::Input> {
        match &self.work {
            Work::New(input) => Some(input),
            Work::Known(id) => M::find(AppState::get(cx), *id).map(M::data),
        }
    }

    fn open(
        work: Work<M::Input>,
        title: String,
        entry_id: Option<i64>,
        record: Record,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name: SharedString = title.into();
        let action: SharedString = match entry_id {
            Some(_) => "Editar registro".into(),
            None => format!("Registrar {}", M::GROUP.done().0).into(),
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
        work: Work<M::Input>,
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
        let (entry_id, work) = (self.entry_id, self.work.clone());
        self.saving = true;
        cx.notify();
        let form = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| async move {
                // What is new is added first, then its record: the one is no use without the other.
                let mut edits = Vec::new();
                let mut opened = None;
                let id = match work {
                    Work::Known(id) => id,
                    Work::New(input) => {
                        let added = M::create(api.clone(), *input).await?;
                        let id = added.id();
                        opened = Some(M::page(id));
                        edits.push(added.into());
                        id
                    }
                };
                let recorded = M::record(api, entry_id, id, record).await;
                // Added but not recorded: what was added is kept, and the form stays open on it
                // with the error, to be saved again.
                let failed = match recorded {
                    Ok(edit) => {
                        edits.push(edit);
                        None
                    }
                    Err(error) if edits.is_empty() => return Err(error),
                    Err(error) => Some((error, id)),
                };
                Ok((edits, id, opened, failed))
            },
            move |result, window, cx| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    cx.notify();
                })
                .ok();
                let Ok((edits, id, opened, failed)) = result else {
                    return;
                };
                AppState::global(cx).update(cx, |state, cx| state.apply(edits, cx));
                let work = M::find(AppState::get(cx), id);
                let shown = work.map(|work| {
                    let fields = work.data().fields();
                    toast::Message::new(fields.title.clone()).covers([media::toast_cover(&fields)])
                });
                if let Some((error, added)) = failed {
                    notify_error(error.to_string(), window, cx);
                    form.update(cx, |form, cx| {
                        form.work = Work::Known(added);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                window.close_dialog(cx);
                match entry_id {
                    None => {
                        let message = shown.unwrap_or_else(|| M::TEXT.name.into());
                        let message = message.label(M::TEXT.done).rating(rating);
                        toast::finished(message, window, cx);
                        if M::KIND == MediaKind::Anime {
                            sequels::offer(id, cx);
                        }
                    }
                    Some(_) => toast::success("Registro atualizado", window, cx),
                }
                if let Some(route) = opened {
                    AppState::navigate(route, cx);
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

impl<M: Media> Render for WatchForm<M> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown(cx).cloned();
        let subject = v_flex()
            .flex_none()
            .w(COVER_WIDTH)
            .gap_3()
            .children(shown.as_ref().map(|input| {
                let data = input.fields();
                let cover = data.cover_url.map(String::as_str);
                poster(data.title, cover, data.cover_explicit, COVER_WIDTH, cx)
            }))
            .children(shown.as_ref().and_then(M::by).cloned().map(|by| {
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(by)
            }));
        let controls = v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            .child(self.rating.clone())
            .child(playthrough_dates(&self.started_on, &self.finished_on))
            .child(field("Avaliação", Textarea::new(&self.notes)));
        h_flex()
            .pt_2()
            .items_start()
            .gap_6()
            .child(subject)
            .child(controls)
    }
}
