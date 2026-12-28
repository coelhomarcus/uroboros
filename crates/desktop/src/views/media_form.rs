//! The form to add or edit an anime, a manga or a comic, laid out as that of a game
//! ([`super::game_form`]): the cover, and beside it only what matters to its [`Purpose`].

use std::rc::Rc;

use chrono::Datelike as _;
use gpui_kit::component::{
    WindowExt as _, h_flex,
    input::{Input as InputField, InputEvent, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

use super::media::{self, Input as _, Media, Record, stand};
use crate::{
    edit::Edit,
    format,
    nav::MediaShelf,
    state::{AppState, notify_error, save_media, submit},
    toast,
    views::{
        date_field::DateField,
        game_form::{
            COVER_WIDTH, back_to_search, beside_cover, date_input, namesake_warning, standing_card,
            text_input,
        },
        one_of::OneOf,
        playthrough_fields::{RatingPicker, playthrough_dates},
        watch_form::{WatchForm, tell_done},
    },
    widgets::{Button, Glassy as _, dialog_title, field, form_footer, poster},
};

type OnBack = Rc<dyn Fn(&mut App)>;

/// Everything the user can change in the form.
type Fields = (
    [SharedString; 5],
    Vec<SharedString>,
    Option<bool>,
    Option<u8>,
    MediaShelf,
);

/// What the form is open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// One of the catalogue, whose shelf changes on its page.
    Edit,
    /// One enters the library: where the user stands with it.
    Library,
    /// One the catalogue does not have was seen to its end: how it went.
    Done,
}

impl Purpose {
    /// Why one would be added to `shelf`.
    pub fn of(shelf: MediaShelf) -> Self {
        match shelf {
            MediaShelf::Done => Self::Done,
            _ => Self::Library,
        }
    }

    /// What the dialog says it does.
    pub fn action<M: Media>(self) -> String {
        let (one, _) = M::GROUP.names();
        match self {
            Self::Edit => format!("Editar {one}"),
            Self::Library => "Adicionar à Biblioteca".into(),
            Self::Done => format!("Registrar {one} {}", M::GROUP.done().0),
        }
    }

    fn save_label<M: Media>(self) -> String {
        match self {
            Self::Edit => "Salvar".into(),
            Self::Library => "Adicionar à Biblioteca".into(),
            Self::Done => format!("Registrar {}", M::GROUP.done().0),
        }
    }
}

pub struct MediaForm<M: Media> {
    purpose: Purpose,
    /// `None` until it is in the catalogue.
    id: Option<i64>,
    /// What is being added. Of one of the catalogue, what it is now counts, not this.
    input: M::Input,
    /// Its name and what it adds up to are typed. One found in a search already has them.
    is_typed: bool,
    /// Where it goes. On that of those seen to their end, saving also records how it went.
    shelf: MediaShelf,
    title: Entity<InputState>,
    /// How many there are of each thing, by its name.
    counts: Vec<(&'static str, Entity<InputState>)>,
    /// Of what may still go on without its site saying so.
    ongoing: Option<Entity<OneOf<bool>>>,
    started_on: Entity<DateField>,
    finished_on: Entity<DateField>,
    rating: Entity<RatingPicker>,
    cover_url: Entity<InputState>,
    notes: Entity<TextareaState>,
    /// Offered beside the other buttons when there is somewhere to go back to.
    on_back: Option<OnBack>,
    saving: bool,
    /// The fields as the form opened, to tell whether anything was changed.
    opened: Option<Fields>,
    _subscriptions: Vec<Subscription>,
}

impl<M: Media> MediaForm<M> {
    /// To change one of the catalogue.
    pub fn edit(work: &M, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shelf = work.data().shelf();
        Self::new(
            Purpose::Edit,
            Some(work.id()),
            work.data().clone(),
            shelf,
            None,
            window,
            cx,
        )
    }

    /// To add `input` to `shelf`, unless the user changes it.
    pub fn add(
        purpose: Purpose,
        input: M::Input,
        shelf: MediaShelf,
        on_back: OnBack,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(purpose, None, input, shelf, Some(on_back), window, cx)
    }

    fn new(
        purpose: Purpose,
        id: Option<i64>,
        input: M::Input,
        shelf: MediaShelf,
        on_back: Option<OnBack>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let data = input.fields();
        let is_typed = id.is_some() || !data.is_linked();
        let title = text_input(data.title, "Título", window, cx);
        let cover_url = text_input(
            data.cover_url.map_or("", String::as_str),
            "https://...",
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&title, |_, _, event, cx| {
                // The warning about one with the same title follows the typing.
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&cover_url, |this: &mut Self, input, event, cx| {
                // Wait until the address is complete before loading the preview.
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    let url = input.read(cx).value().trim().to_owned();
                    this.set_cover(url);
                    cx.notify();
                }
            }),
        ];
        let counts = (M::counts(&input).into_iter())
            .map(|(name, count)| {
                let count = count.map(|n| n.to_string()).unwrap_or_default();
                (name, text_input(&count, "Não se sabe", window, cx))
            })
            .collect();
        let ongoing = M::is_ongoing(&input).map(|is_ongoing| {
            cx.new(|_| {
                let label = |is_ongoing| match is_ongoing {
                    true => "Ainda sai",
                    false => "Já acabou",
                };
                OneOf::new("Publicação", &[true, false], label, Some(is_ongoing))
            })
        });
        let mut form = Self {
            purpose,
            id,
            is_typed,
            shelf,
            title,
            counts,
            ongoing,
            started_on: date_input(data.started_on, window, cx),
            // When is theirs to say: it may have been years ago.
            finished_on: date_input(None, window, cx),
            rating: cx.new(|_| RatingPicker::new(None)),
            cover_url,
            notes: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(3)
                    .placeholder(notes_hint::<M>(shelf == MediaShelf::Done))
                    .default_value(data.notes.clone())
            }),
            input,
            on_back,
            saving: false,
            opened: None,
            _subscriptions: subscriptions,
        };
        form.opened = Some(form.fields(cx));
        form
    }

    fn fields(&self, cx: &App) -> Fields {
        (
            [
                self.title.read(cx).value(),
                self.cover_url.read(cx).value(),
                self.started_on.read(cx).text(cx),
                self.finished_on.read(cx).text(cx),
                self.notes.read(cx).value(),
            ],
            (self.counts.iter())
                .map(|(_, count)| count.read(cx).value())
                .collect(),
            (self.ongoing.as_ref()).and_then(|ongoing| ongoing.read(cx).value),
            self.rating.read(cx).rating,
            self.shelf,
        )
    }

    /// Something was changed since the form opened.
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.opened.as_ref() != Some(&self.fields(cx))
    }

    fn set_cover(&mut self, url: String) {
        let url = (!url.is_empty()).then_some(url);
        let art = self.input.fields_mut();
        if *art.cover_url != url {
            *art.cover_url = url;
            // The flag described the previous image.
            *art.cover_explicit = false;
        }
    }

    /// What it is now: its art may have changed in the tab beside this one.
    fn shown(&self, cx: &App) -> M::Input {
        (self.id)
            .and_then(|id| M::find(AppState::get(cx), id))
            .map_or_else(|| self.input.clone(), |work| work.data().clone())
    }

    /// It is being added with the record of having seen it.
    fn is_done(&self) -> bool {
        self.purpose != Purpose::Edit && self.shelf == MediaShelf::Done
    }

    /// The day the user began it is on screen, so what it says counts. Nobody has begun one that is
    /// still waiting; one being edited shows whatever it has, so that saving never drops a date unseen.
    fn asks_start(&self) -> bool {
        self.purpose == Purpose::Edit || asks_start(self.shelf)
    }

    /// What to save and, when it was already seen, how it went. Fails with what to tell the user.
    fn input(&mut self, cx: &mut Context<Self>) -> Result<(M::Input, Option<Record>), String> {
        let title = self.title.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return Err(format!("O {} precisa de um título.", M::GROUP.names().0));
        }
        let mut counts = Vec::new();
        for (_, count) in &self.counts {
            counts.push(parse_count(&count.read(cx).value())?);
        }
        let parse = |is_asked: bool, date: &Entity<DateField>| match is_asked {
            true => (date.read(cx).date(cx)).map_err(|()| "Use datas no formato dd/mm/aaaa."),
            false => Ok(None),
        };
        let started_on = parse(self.asks_start(), &self.started_on)?;
        let finished_on = parse(self.is_done(), &self.finished_on)?;
        if let (Some(start), Some(finish)) = (started_on, finished_on)
            && finish < start
        {
            return Err("O término está antes do início.".into());
        }
        if self.asks_cover() {
            let url = self.cover_url.read(cx).value().trim().to_owned();
            if !url.is_empty() && !url.starts_with("https://") {
                return Err("O endereço da capa precisa começar com https://".into());
            }
            self.set_cover(url);
        }
        let notes = self.notes.read(cx).value().trim().to_owned();
        let mut input = self.shown(cx);
        if self.is_typed {
            M::set_counts(&mut input, &counts);
            if let Some(is_ongoing) =
                (self.ongoing.as_ref()).and_then(|ongoing| ongoing.read(cx).value)
            {
                M::set_ongoing(&mut input, is_ongoing);
            }
        }
        let total = M::total(&input);
        let fields = input.fields_mut();
        *fields.title = title;
        *fields.progress = total.map_or(*fields.progress, |total| total.min(*fields.progress));
        if !self.is_done() {
            *fields.started_on = started_on;
            *fields.notes = notes;
            if self.purpose != Purpose::Edit {
                input.put_on(self.shelf);
            }
            return Ok((input, None));
        }
        // What was typed is about the time it was seen, and one seen to its end is on no shelf.
        input.put_on(MediaShelf::NoStatus);
        let record = Record {
            started_on,
            finished_on,
            notes,
            rating: self.rating.read(cx).rating,
        };
        Ok((input, Some(record)))
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id;
        // A change on its way would be undone by one built from before it.
        if self.saving || id.is_some_and(|id| AppState::get(cx).is_saving(M::KIND, id)) {
            return;
        }
        let (input, record) = match self.input(cx) {
            Ok(input) => input,
            Err(problem) => return notify_error(problem, window, cx),
        };
        let rating = record.as_ref().and_then(|record| record.rating);
        // What an edit changes, for its undo. A new one has nothing to go back to.
        let before = (id.filter(|_| self.purpose == Purpose::Edit))
            .and_then(|id| M::find(AppState::get(cx), id))
            .map(|work| work.data().clone());
        self.saving = true;
        cx.notify();

        let form = cx.entity().downgrade();
        let request = move |api: crate::api::Api| async move {
            let work = match id {
                Some(id) => M::update(api.clone(), id, input).await?,
                None => {
                    let input = M::complete(api.clone(), input).await;
                    M::create(api.clone(), input).await?
                }
            };
            let Some(record) = record else {
                return Ok((work, Ok(None)));
            };
            let recorded = M::record(api, None, work.id(), record).await.map(Some);
            Ok((work, recorded))
        };
        let done =
            move |result: crate::api::ApiResult<(M, crate::api::ApiResult<Option<Edit>>)>,
                  window: &mut Window,
                  cx: &mut App| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    if let Ok((work, _)) = &result {
                        // If only the record failed, trying again must not add a second one.
                        form.id = Some(work.id());
                    }
                    cx.notify();
                })
                .ok();
                let Ok((work, recorded)) = result else { return };
                let work_id = work.id();
                let message = {
                    let fields = work.data().fields();
                    let what = match before {
                        Some(_) => "Alterações salvas",
                        None => "Entrou na Biblioteca",
                    };
                    toast::Message::about(fields.title.clone(), what)
                        .covers([media::toast_cover(&fields)])
                };
                let mut edits: Vec<Edit> = vec![work.into()];
                let is_recorded = match recorded {
                    Ok(entry) => {
                        let is_recorded = entry.is_some();
                        edits.extend(entry);
                        Some(is_recorded)
                    }
                    Err(error) => {
                        notify_error(error.to_string(), window, cx);
                        None
                    }
                };
                AppState::global(cx).update(cx, |state, cx| state.apply(edits, cx));
                // The dialog stays open while the record is left to save.
                let Some(is_recorded) = is_recorded else {
                    return;
                };
                window.close_dialog(cx);
                match (is_recorded, before) {
                    (true, _) => tell_done::<M>(work_id, rating, window, cx),
                    (false, Some(before)) => {
                        let undo = media::undo::<M>(work_id, before);
                        toast::success_with_undo(message, undo, window, cx);
                    }
                    (false, None) => toast::success(message, window, cx),
                }
            };
        match id {
            Some(id) => save_media(M::KIND, id, window, cx, request, done),
            None => submit(window, cx, request, done),
        }
    }

    /// The warning about the one of the same title, and what to do with that one instead.
    fn namesake_line(&self, cx: &App) -> Option<Div> {
        if self.id.is_some() {
            return None;
        }
        let title = format::fold(self.title.read(cx).value().trim());
        let found = (M::all(&AppState::get(cx).library).iter())
            .find(|work| format::fold(work.data().fields().title) == title)?
            .clone();
        let is_done = self.is_done();
        let button = Button::new("namesake")
            .glassy()
            .label(match is_done {
                true => "Registrar nele".to_owned(),
                false => format!("Ver {}", M::GROUP.names().0),
            })
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                match is_done {
                    true => WatchForm::open_new(&found, window, cx),
                    false => AppState::navigate(M::page(found.id()), cx),
                }
            });
        Some(namesake_warning(M::GROUP.names().0, button))
    }

    /// Where it enters the library. One of the catalogue changes shelf on its page, not here.
    fn standing(&self, cx: &mut Context<Self>) -> Div {
        let form = cx.entity().downgrade();
        let pick = move |shelf: MediaShelf, window: &mut Window, cx: &mut App| {
            form.update(cx, |this, cx| {
                this.shelf = shelf;
                // The same field holds the review of one seen and a note about any other.
                let hint = notes_hint::<M>(shelf == MediaShelf::Done);
                (this.notes).update(cx, |notes, cx| notes.set_placeholder(hint, window, cx));
                cx.notify();
            })
            .ok();
        };
        field(
            "Em que pé você está com ele?",
            standings::<M>(self.shelf, pick),
        )
    }

    /// One of the catalogue changes its art in the tab "Arte", where it is chosen by sight.
    fn asks_cover(&self) -> bool {
        self.is_typed && self.purpose != Purpose::Edit
    }

    /// The title of the dialog that shows `form`. One found in a search has its name there; a typed one
    /// has it in a field.
    pub fn title(form: &Entity<Self>, cx: &App) -> AnyElement {
        let this = form.read(cx);
        let name = (this.id.is_some() || !this.is_typed)
            .then(|| this.shown(cx).fields().title.clone().into());
        dialog_title(this.purpose.action::<M>(), name)
    }

    /// The buttons, for the foot of the dialog that shows `form`.
    pub fn footer(form: &Entity<Self>, cx: &App) -> Div {
        let this = form.read(cx);
        let back = (this.on_back.clone())
            .filter(|_| this.id.is_none())
            .map(|back| back_to_search(this.saving, move |cx| back(cx)));
        let label = this.purpose.save_label::<M>();
        let form = form.clone();
        form_footer(back, label, this.saving, move |window, cx| {
            form.update(cx, |form, cx| form.save(window, cx));
        })
    }
}

impl<M: Media> Render for MediaForm<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_done = self.is_done();
        let counts = (self.counts.iter())
            .map(|(name, count)| field(*name, InputField::new(count)).flex_1().min_w_0());
        let fields = v_flex()
            .flex_1()
            .min_w_0()
            .gap_4()
            .when(self.is_typed, |this| {
                this.child(field("Título", InputField::new(&self.title)))
            })
            .children(self.namesake_line(cx))
            .when(self.purpose == Purpose::Library, |this| {
                this.child(self.standing(cx))
            })
            .when(is_done, |this| {
                this.child(self.rating.clone())
                    .child(playthrough_dates(&self.started_on, &self.finished_on))
            })
            .when(self.is_typed, |this| {
                this.child(h_flex().gap_3().children(counts))
                    .children(self.ongoing.clone())
            })
            .when(!is_done && self.asks_start(), |this| {
                this.child(field("Começou em", self.started_on.clone()))
            })
            .when(self.asks_cover(), |this| {
                this.child(field(
                    "Endereço da capa (opcional)",
                    InputField::new(&self.cover_url),
                ))
            })
            .child(field(
                match is_done {
                    true => "Avaliação",
                    false => "Observação",
                },
                Textarea::new(&self.notes),
            ));
        let fields = crate::grow::grow("form-height", fields, window, cx)
            .flex_1()
            .min_w_0();
        let shown = self.shown(cx);
        form_body::<M>(&shown, fields, cx)
    }
}

/// The cover of one, when it came out and who made it, beside the `fields` about it.
pub fn form_body<M: Media>(input: &M::Input, fields: Div, cx: &mut App) -> Div {
    let data = input.fields();
    let cover = data.cover_url.map(String::as_str);
    let details = (M::released_on(input)
        .map(|on| on.year().to_string())
        .into_iter())
    .chain(M::by(input).cloned())
    .collect();
    let cover = poster(data.title, cover, data.cover_explicit, COVER_WIDTH, cx);
    beside_cover(cover, details, fields)
}

fn notes_hint<M: Media>(is_done: bool) -> &'static str {
    match is_done {
        true => M::TEXT.thoughts,
        false => "Algo para lembrar: quem indicou, de onde parou, por que começou...",
    }
}

fn asks_start(shelf: MediaShelf) -> bool {
    match shelf {
        MediaShelf::Current | MediaShelf::Paused | MediaShelf::Dropped | MediaShelf::Done => true,
        MediaShelf::Planning | MediaShelf::NoStatus => false,
    }
}

/// How many of something there are, as typed. Nothing typed is not known.
fn parse_count(text: &str) -> Result<Option<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    (text.parse::<u32>().ok())
        .filter(|count| *count > 0)
        .map(Some)
        .ok_or_else(|| "Use um número inteiro maior que zero, ou deixe vazio.".into())
}

/// Every shelf one can be put on, those seen to their end first, with the `chosen` one lit: as
/// [`super::game_form::standings`] of the games.
pub fn standings<M: Media>(
    chosen: MediaShelf,
    pick: impl Fn(MediaShelf, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let cards = std::iter::once(MediaShelf::Done)
        .chain(MediaShelf::CHOSEN)
        .map(|shelf| {
            let stand = stand::<M>(shelf);
            let pick = pick.clone();
            standing_card(
                stand.label,
                stand.icon,
                stand.label,
                stand.tint,
                chosen == shelf,
            )
            .on_click(move |_, window, cx| pick(shelf, window, cx))
        });
    h_flex().gap_2().children(cards)
}

#[cfg(test)]
mod tests {
    use super::{Purpose, asks_start, parse_count};
    use crate::nav::MediaShelf;

    #[test]
    fn asks_when_one_was_begun_only_if_it_was() {
        for shelf in [
            MediaShelf::Current,
            MediaShelf::Paused,
            MediaShelf::Dropped,
            MediaShelf::Done,
        ] {
            assert!(asks_start(shelf));
        }
        assert!(!asks_start(MediaShelf::Planning));
    }

    #[test]
    fn one_already_seen_is_recorded_and_the_rest_enter_the_library() {
        assert_eq!(Purpose::of(MediaShelf::Done), Purpose::Done);
        for shelf in MediaShelf::CHOSEN {
            assert_eq!(Purpose::of(shelf), Purpose::Library);
        }
    }

    #[test]
    fn a_count_left_empty_is_not_known() {
        assert_eq!(parse_count("  "), Ok(None));
        assert_eq!(parse_count(" 24 "), Ok(Some(24)));
        assert!(parse_count("0").is_err());
        assert!(parse_count("vinte").is_err());
    }
}
