//! Dialog to record or edit one time an anime was watched to its end. Only the user writes these.

use chrono::Local;
use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Anime, WatchEntry, WatchInput};

use crate::{
    edit::Edit,
    state::{AppState, notify_error, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{
        date_field::DateField,
        game_form::{COVER_WIDTH, date_input},
        playthrough_fields::{RatingPicker, playthrough_dates},
    },
    widgets::{cover_image, dialog_title, field, form_footer, open_form_dialog},
};

/// Everything the user can change in the form.
type Fields = ([SharedString; 3], Option<u8>);

pub struct WatchForm {
    anime_id: i64,
    entry_id: Option<i64>,
    started_on: Entity<DateField>,
    finished_on: Entity<DateField>,
    notes: Entity<TextareaState>,
    rating: Entity<RatingPicker>,
    saving: bool,
    /// The fields as the form opened, to tell whether anything was changed.
    opened: Option<Fields>,
}

impl WatchForm {
    /// Records that the user watched `anime` to its end, today unless they say otherwise.
    pub fn open_new(anime: &Anime, window: &mut Window, cx: &mut App) {
        let input = WatchInput {
            anime_id: anime.id,
            started_on: anime.data.started_on,
            finished_on: Some(Local::now().date_naive()),
            ..WatchInput::default()
        };
        Self::open("Registrar assistido", anime, None, input, window, cx);
    }

    pub fn open_edit(entry: &WatchEntry, window: &mut Window, cx: &mut App) {
        let Some(anime) = AppState::get(cx).anime(entry.data.anime_id).cloned() else {
            return;
        };
        let input = entry.data.clone();
        Self::open("Editar registro", &anime, Some(entry.id), input, window, cx);
    }

    fn open(
        action: &'static str,
        anime: &Anime,
        entry_id: Option<i64>,
        input: WatchInput,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name: SharedString = anime.data.title.clone().into();
        let form = cx.new(|cx| Self::new(entry_id, input, window, cx));
        let edited = form.clone();
        let is_dirty = move |cx: &App| edited.read(cx).is_dirty(cx);
        open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
            let on_enter = form.clone();
            dialog
                .title(dialog_title(action, Some(name.clone())))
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
        entry_id: Option<i64>,
        input: WatchInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut form = Self {
            anime_id: input.anime_id,
            entry_id,
            started_on: date_input(input.started_on, window, cx),
            finished_on: date_input(input.finished_on, window, cx),
            notes: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(5)
                    .placeholder("O que achou? O final, os personagens, com quem assistiu...")
                    .default_value(input.notes)
            }),
            rating: cx.new(|_| RatingPicker::new(input.rating)),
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
        let input = WatchInput {
            anime_id: self.anime_id,
            started_on,
            finished_on,
            notes: self.notes.read(cx).value().trim().to_owned(),
            rating: self.rating.read(cx).rating,
        };
        let entry_id = self.entry_id;
        self.saving = true;
        cx.notify();
        let form = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| async move {
                Ok(match entry_id {
                    Some(id) => Edit::Watch(api.update_watch(id, input).await?),
                    None => Edit::WatchCreated(api.create_watch(input).await?),
                })
            },
            move |result, window, cx| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    cx.notify();
                })
                .ok();
                let Ok(edit) = result else {
                    return;
                };
                window.close_dialog(cx);
                match entry_id {
                    None => toast::finished("Assistido registrado", window, cx),
                    Some(_) => toast::success("Registro atualizado", window, cx),
                }
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
            },
        );
    }

    fn footer(form: &Entity<Self>, cx: &App) -> Div {
        let this = form.read(cx);
        let label = match this.entry_id {
            Some(_) => "Salvar",
            None => "Registrar assistido",
        };
        let saving = this.saving;
        let form = form.clone();
        form_footer(None, label, saving, move |window, cx| {
            form.update(cx, |form, cx| form.save(window, cx));
        })
    }
}

impl Render for WatchForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let anime = AppState::get(cx).anime(self.anime_id).cloned();
        let subject = v_flex()
            .flex_none()
            .w(COVER_WIDTH)
            .gap_3()
            .children(anime.as_ref().map(|anime| {
                cover_image(
                    &anime.data.title,
                    anime.data.cover_url.as_deref(),
                    anime.data.cover_explicit,
                    COVER_WIDTH,
                    cx,
                )
            }))
            .children(anime.and_then(|anime| anime.data.studio).map(|studio| {
                div()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::MUTED))
                    .child(studio)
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
