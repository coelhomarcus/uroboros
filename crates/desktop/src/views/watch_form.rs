//! Dialog to record or edit one time an anime was watched, or a manga read, to its end. Only the user
//! writes these.

use chrono::Local;
use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{
    Anime, AnimeInput, Manga, MangaInput, ReadEntry, ReadInput, WatchEntry, WatchInput,
};

use crate::{
    edit::Edit,
    nav::Route,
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

/// What was seen to its end: one of the catalogue, or one added with this record, which saving the
/// form creates first. Until then nothing is in the catalogue, so giving up leaves nothing behind.
#[derive(Clone)]
enum Work {
    Anime(i64),
    Manga(i64),
    NewAnime(Box<AnimeInput>),
    NewManga(Box<MangaInput>),
}

impl Work {
    fn is_manga(&self) -> bool {
        matches!(self, Self::Manga(_) | Self::NewManga(_))
    }

    /// Its title, cover and who made it, as the catalogue has them now.
    fn shown(&self, cx: &App) -> Option<(String, Option<String>, bool, Option<String>)> {
        let state = AppState::get(cx);
        match self {
            Self::NewAnime(data) => Some((
                data.title.clone(),
                data.cover_url.clone(),
                data.cover_explicit,
                data.studio.clone(),
            )),
            Self::NewManga(data) => Some((
                data.title.clone(),
                data.cover_url.clone(),
                data.cover_explicit,
                data.authors.clone(),
            )),
            Self::Anime(id) => state.anime(*id).map(|anime| {
                let data = &anime.data;
                (
                    data.title.clone(),
                    data.cover_url.clone(),
                    data.cover_explicit,
                    data.studio.clone(),
                )
            }),
            Self::Manga(id) => state.manga(*id).map(|manga| {
                let data = &manga.data;
                (
                    data.title.clone(),
                    data.cover_url.clone(),
                    data.cover_explicit,
                    data.authors.clone(),
                )
            }),
        }
    }
}

pub struct WatchForm {
    work: Work,
    entry_id: Option<i64>,
    started_on: Entity<DateField>,
    finished_on: Entity<DateField>,
    notes: Entity<TextareaState>,
    rating: Entity<RatingPicker>,
    saving: bool,
    /// The fields as the form opened, to tell whether anything was changed.
    opened: Option<Fields>,
}

/// When it was seen and how it went, as both kinds of record have it.
struct Record {
    started_on: Option<chrono::NaiveDate>,
    finished_on: Option<chrono::NaiveDate>,
    notes: String,
    rating: Option<u8>,
}

impl WatchForm {
    /// Records that the user watched `anime` to its end, today unless they say otherwise.
    pub fn open_new(anime: &Anime, window: &mut Window, cx: &mut App) {
        let record = Record {
            started_on: anime.data.started_on,
            finished_on: Some(Local::now().date_naive()),
            notes: String::new(),
            rating: None,
        };
        let title = anime.data.title.clone();
        Self::open(
            "Registrar assistido",
            Work::Anime(anime.id),
            title,
            None,
            record,
            window,
            cx,
        );
    }

    /// Adds an anime the user has watched already, with the record of it, in one go.
    pub fn open_new_anime(anime: AnimeInput, window: &mut Window, cx: &mut App) {
        let title = anime.title.clone();
        let work = Work::NewAnime(Box::new(anime));
        let record = Self::today();
        Self::open("Registrar assistido", work, title, None, record, window, cx);
    }

    /// Adds a manga the user has read already, with the record of it, in one go.
    pub fn open_new_manga(manga: MangaInput, window: &mut Window, cx: &mut App) {
        let title = manga.title.clone();
        let work = Work::NewManga(Box::new(manga));
        let record = Self::today();
        Self::open("Registrar lido", work, title, None, record, window, cx);
    }

    fn today() -> Record {
        Record {
            started_on: None,
            finished_on: Some(Local::now().date_naive()),
            notes: String::new(),
            rating: None,
        }
    }

    pub fn open_edit(entry: &WatchEntry, window: &mut Window, cx: &mut App) {
        let Some(anime) = AppState::get(cx).anime(entry.data.anime_id) else {
            return;
        };
        let title = anime.data.title.clone();
        let data = entry.data.clone();
        let record = Record {
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: data.notes,
            rating: data.rating,
        };
        let work = Work::Anime(data.anime_id);
        Self::open(
            "Editar registro",
            work,
            title,
            Some(entry.id),
            record,
            window,
            cx,
        );
    }

    /// Records that the user read `manga` to its end, today unless they say otherwise.
    pub fn open_new_read(manga: &Manga, window: &mut Window, cx: &mut App) {
        let record = Record {
            started_on: manga.data.started_on,
            finished_on: Some(Local::now().date_naive()),
            notes: String::new(),
            rating: None,
        };
        let title = manga.data.title.clone();
        Self::open(
            "Registrar lido",
            Work::Manga(manga.id),
            title,
            None,
            record,
            window,
            cx,
        );
    }

    pub fn open_edit_read(entry: &ReadEntry, window: &mut Window, cx: &mut App) {
        let Some(manga) = AppState::get(cx).manga(entry.data.manga_id) else {
            return;
        };
        let title = manga.data.title.clone();
        let data = entry.data.clone();
        let record = Record {
            started_on: data.started_on,
            finished_on: data.finished_on,
            notes: data.notes,
            rating: data.rating,
        };
        let work = Work::Manga(data.manga_id);
        Self::open(
            "Editar registro",
            work,
            title,
            Some(entry.id),
            record,
            window,
            cx,
        );
    }

    fn open(
        action: &'static str,
        work: Work,
        title: String,
        entry_id: Option<i64>,
        record: Record,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name: SharedString = title.into();
        let form = cx.new(|cx| Self::new(work, entry_id, record, window, cx));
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
        work: Work,
        entry_id: Option<i64>,
        record: Record,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = match work.is_manga() {
            false => "O que achou? O final, os personagens, com quem assistiu...",
            true => "O que achou? O final, os personagens, a arte...",
        };
        let mut form = Self {
            work,
            entry_id,
            started_on: date_input(record.started_on, window, cx),
            finished_on: date_input(record.finished_on, window, cx),
            notes: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(5)
                    .placeholder(placeholder)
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
        let notes = self.notes.read(cx).value().trim().to_owned();
        let rating = self.rating.read(cx).rating;
        let (entry_id, work) = (self.entry_id, self.work.clone());
        let is_manga = work.is_manga();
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
                    Work::Anime(id) | Work::Manga(id) => id,
                    Work::NewAnime(input) => {
                        let anime = api.create_anime(*input).await?;
                        opened = Some(Route::AnimePage(anime.id));
                        let id = anime.id;
                        edits.push(Edit::from(anime));
                        id
                    }
                    Work::NewManga(input) => {
                        let manga = api.create_manga(*input).await?;
                        opened = Some(Route::MangaPage(manga.id));
                        let id = manga.id;
                        edits.push(Edit::from(manga));
                        id
                    }
                };
                let recorded = if is_manga {
                    let input = ReadInput {
                        manga_id: id,
                        started_on,
                        finished_on,
                        notes,
                        rating,
                    };
                    match entry_id {
                        Some(id) => api.update_read(id, input).await.map(Edit::Read),
                        None => api.create_read(input).await.map(Edit::ReadCreated),
                    }
                } else {
                    let input = WatchInput {
                        anime_id: id,
                        started_on,
                        finished_on,
                        notes,
                        rating,
                    };
                    match entry_id {
                        Some(id) => api.update_watch(id, input).await.map(Edit::Watch),
                        None => api.create_watch(input).await.map(Edit::WatchCreated),
                    }
                };
                // Added but not recorded: what was added is kept, and the form stays open on it
                // with the error, to be saved again.
                let failed = match recorded {
                    Ok(edit) => {
                        edits.push(edit);
                        None
                    }
                    Err(error) if edits.is_empty() => return Err(error),
                    Err(error) => {
                        let added = match is_manga {
                            true => Work::Manga(id),
                            false => Work::Anime(id),
                        };
                        Some((error, added))
                    }
                };
                Ok((edits, opened, failed))
            },
            move |result, window, cx| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    cx.notify();
                })
                .ok();
                let Ok((edits, opened, failed)) = result else {
                    return;
                };
                AppState::global(cx).update(cx, |state, cx| state.apply(edits, cx));
                if let Some((error, added)) = failed {
                    notify_error(error.to_string(), window, cx);
                    form.update(cx, |form, cx| {
                        form.work = added;
                        cx.notify();
                    })
                    .ok();
                    return;
                }
                window.close_dialog(cx);
                match (entry_id, is_manga) {
                    (None, false) => toast::finished("Assistido registrado", window, cx),
                    (None, true) => toast::finished("Lido registrado", window, cx),
                    (Some(_), _) => toast::success("Registro atualizado", window, cx),
                }
                if let Some(route) = opened {
                    AppState::navigate(route, cx);
                }
            },
        );
    }

    fn footer(form: &Entity<Self>, cx: &App) -> Div {
        let this = form.read(cx);
        let label = match (this.entry_id, this.work.is_manga()) {
            (Some(_), _) => "Salvar",
            (None, false) => "Registrar assistido",
            (None, true) => "Registrar lido",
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
        let shown = self.work.shown(cx);
        let subject = v_flex()
            .flex_none()
            .w(COVER_WIDTH)
            .gap_3()
            .children(shown.clone().map(|(title, cover, explicit, _)| {
                cover_image(&title, cover.as_deref(), explicit, COVER_WIDTH, cx)
            }))
            .children(shown.and_then(|(_, _, _, by)| by).map(|by| {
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
