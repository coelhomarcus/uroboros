//! How far the user got in an anime, a manga or a comic: the number on its page, typed or changed one at a
//! time, and the same from the menu of a cover. Reaching the end only asks how it went: the record of
//! it is the user's to save.

use std::time::Duration;

use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, WindowExt as _, h_flex,
    input::{Escape, Input as InputField, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaKind;

use super::media::{Input as _, Media, of_kind};
use crate::{
    format,
    hint::Hint as _,
    menu::{Menu, MenuItem},
    motion,
    nav::MediaShelf,
    state::{AppState, notify_error, save_media},
    theme::{self, TypeScale as _, color},
    toast,
    views::watch_form::WatchForm,
    widgets::{
        Button, Glassy as _, dialog_title, field, form_footer, glass, icon_only, meter,
        open_form_dialog, sheen,
    },
};

/// Of the side of the buttons that count one.
const STEP_BUTTON: f32 = 28.;
/// Of the number, as wide as four digits of it and the same whether it is being typed or not.
const NUMBER_WIDTH: Pixels = px(64.);
/// How long what was just counted takes to rise and fade.
const GAIN: Duration = Duration::from_millis(850);
/// No work has more: what is longer is a slip of the keys.
const MAX_DIGITS: usize = 5;

/// What an anime, a manga or a comic is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Episodes,
    Chapters,
    /// Of a light novel whose chapters nobody counts.
    Volumes,
    /// Of a comic.
    Issues,
}

impl Unit {
    /// What the user counts of it.
    pub fn of<M: Media>(data: &M::Input) -> Self {
        match M::KIND {
            // A film has nothing to count: nobody reads its unit.
            MediaKind::Anime | MediaKind::Film | MediaKind::Series => Self::Episodes,
            MediaKind::Manga if M::counts_volumes(data) => Self::Volumes,
            MediaKind::Manga => Self::Chapters,
            MediaKind::Comic => Self::Issues,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Episodes => "Episódios",
            Self::Chapters => "Capítulos",
            Self::Volumes => "Volumes",
            Self::Issues => "Edições",
        }
    }

    fn seen(self) -> &'static str {
        match self {
            Self::Episodes => "Episódios assistidos",
            Self::Chapters => "Capítulos lidos",
            Self::Volumes => "Volumes lidos",
            Self::Issues => "Edições lidas",
        }
    }

    fn fewer(self) -> &'static str {
        match self {
            Self::Episodes => "Um episódio a menos",
            Self::Chapters => "Um capítulo a menos",
            Self::Volumes => "Um volume a menos",
            Self::Issues => "Uma edição a menos",
        }
    }

    fn more(self) -> &'static str {
        match self {
            Self::Episodes => "Assisti mais um",
            Self::Chapters | Self::Volumes => "Li mais um",
            Self::Issues => "Li mais uma",
        }
    }

    pub fn count(self, n: usize) -> String {
        match self {
            Self::Episodes => format::count(n, "episódio", "episódios"),
            Self::Chapters => format::count(n, "capítulo", "capítulos"),
            Self::Volumes => format::count(n, "volume", "volumes"),
            Self::Issues => format::count(n, "edição", "edições"),
        }
    }

    /// "Todos os 28 episódios".
    pub fn all(self, n: usize) -> String {
        let all = match self {
            Self::Episodes | Self::Chapters | Self::Volumes => "Todos os",
            Self::Issues => "Todas as",
        };
        format!("{all} {}", self.count(n))
    }

    /// How far the user is, as a sentence: "3 de 12 episódios".
    pub fn progress(self, progress: u32, total: Option<u32>) -> String {
        match self {
            Self::Episodes => format::episodes(progress, total),
            Self::Chapters => format::chapters(progress, total),
            Self::Volumes => format::volumes(progress, total),
            Self::Issues => format::issues(progress, total),
        }
    }
}

/// Where the shelf says the user is with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stand {
    /// Being watched or read.
    Current,
    /// Not begun: meant for later, or on no shelf.
    Waiting,
    /// Paused or dropped.
    Stopped,
}

/// What the catalogue has of one now, whichever kind it is.
#[derive(Debug, Clone, Copy)]
struct Count {
    unit: Unit,
    progress: u32,
    total: Option<u32>,
    /// The season and the episode that is, when the number alone does not say.
    place: Option<(u32, u32)>,
    stand: Stand,
}

/// How the user gave the new count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// One more or one less, as it is watched or read.
    Step,
    /// Typed: it may be putting right where they already were.
    Typed,
}

/// What a new count changes beside itself.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    /// It goes on the shelf of those being watched or read.
    starts: bool,
    /// It was begun today, unless the user said when.
    began_today: bool,
    /// The last one was counted, so the user is asked how it went.
    is_last: bool,
}

impl Count {
    fn of(kind: MediaKind, id: i64, cx: &App) -> Option<Self> {
        of_kind!(kind, M => Self::of_media::<M>(id, cx))
    }

    fn of_media<M: Media>(id: i64, cx: &App) -> Option<Self> {
        let data = M::find(AppState::get(cx), id)?.data();
        Some(Self {
            unit: Unit::of::<M>(data),
            progress: data.fields().progress,
            total: M::total(data),
            place: M::place(data),
            stand: match data.shelf() {
                MediaShelf::Current => Stand::Current,
                MediaShelf::Paused | MediaShelf::Dropped => Stand::Stopped,
                MediaShelf::Planning | MediaShelf::Done | MediaShelf::NoStatus => Stand::Waiting,
            },
        })
    }

    /// A film or a one-shot is seen or not: there is nothing to count.
    fn is_single(&self) -> bool {
        self.total == Some(1)
    }

    fn is_complete(&self) -> bool {
        self.total.is_some_and(|total| self.progress >= total)
    }

    /// What counting `to` changes. `None` when it is the count already.
    fn change(&self, to: u32, how: How) -> Option<Change> {
        if to == self.progress {
            return None;
        }
        let is_more = to > self.progress;
        Some(Change {
            // One more is watching it now, wherever it was. A number typed for one paused or dropped
            // only says where the user stopped.
            starts: is_more
                && match how {
                    How::Step => self.stand != Stand::Current,
                    How::Typed => self.stand == Stand::Waiting,
                },
            // Nobody who is at 500 began today.
            began_today: how == How::Step && self.progress == 0 && is_more,
            is_last: is_more && self.total == Some(to),
        })
    }

    /// The number typed, or what to tell the user about it. Nothing typed is none.
    fn parse(&self, text: &str) -> Result<u32, String> {
        let text = text.trim();
        let number = match text {
            "" => 0,
            _ => (text.parse::<u32>()).map_err(|_| "Use um número inteiro.".to_owned())?,
        };
        match self.total {
            Some(total) if number > total => Err(format!(
                "São {} ao todo. O total muda em \"Editar\".",
                self.unit.count(total as usize)
            )),
            _ => Ok(number),
        }
    }
}

/// Counts `to`, when it is not the count already, saying so when `is_told`: away from the page
/// nothing else may show it.
fn count(
    (kind, id): (MediaKind, i64),
    to: u32,
    how: How,
    is_told: bool,
    window: &mut Window,
    cx: &mut App,
) {
    of_kind!(kind, M => count_in::<M>(id, to, how, is_told, window, cx));
}

fn count_in<M: Media>(
    id: i64,
    to: u32,
    how: How,
    is_told: bool,
    window: &mut Window,
    cx: &mut App,
) {
    // What it is now, not what was on screen: a count may have come in since.
    let Some(now) = Count::of_media::<M>(id, cx) else {
        return;
    };
    let Some(change) = now.change(to, how) else {
        return;
    };
    let Some(mut input) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    if let Some(progress) = input.fields_mut().progress {
        *progress = to;
    }
    if change.began_today {
        input.begin(Local::now().date_naive());
    }
    if change.starts {
        input.put_on(MediaShelf::Current);
    }
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| M::update(api, id, input),
        move |result, window, cx| {
            let Ok(saved) = result else {
                return;
            };
            AppState::global(cx)
                .update(cx, |state, cx| state.apply(vec![saved.clone().into()], cx));
            if change.is_last {
                WatchForm::open_new(&saved, window, cx);
            } else if is_told {
                toast::success(now.unit.progress(to, now.total), window, cx);
            }
        },
    );
}

fn step(work: (MediaKind, i64), by: i32, is_told: bool, window: &mut Window, cx: &mut App) {
    let Some(now) = Count::of(work.0, work.1, cx) else {
        return;
    };
    let to = now.progress.saturating_add_signed(by);
    let to = now.total.map_or(to, |total| to.min(total));
    count(work, to, How::Step, is_told, window, cx);
}

/// An input that takes only digits.
fn number_input(progress: u32, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("0")
            .default_value(progress.to_string())
            .validate(|text, _| {
                text.len() <= MAX_DIGITS && text.chars().all(|c| c.is_ascii_digit())
            })
    })
}

/// Ready to be typed over: the number there is what the user came to replace.
fn focus_whole(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    let input = input.clone();
    window.defer(cx, move |window, cx| {
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    });
}

/// How far the user is, on the page of the anime, the manga or the comic. `None` for what has one part only.
pub fn on_page(kind: MediaKind, id: i64, window: &mut Window, cx: &mut App) -> Option<Div> {
    Count::of(kind, id, cx).filter(|count| !count.is_single())?;
    let key = SharedString::from(format!("{kind:?}-{id}-count"));
    let field = window.use_keyed_state(key, cx, |_, _| CountField {
        work: (kind, id),
        typing: None,
    });
    Some(div().child(field))
}

/// The number, which a click turns into a field, and the buttons that count one.
struct CountField {
    work: (MediaKind, i64),
    typing: Option<Typing>,
}

struct Typing {
    input: Entity<InputState>,
    _changed: Subscription,
}

impl CountField {
    fn begin(&mut self, progress: u32, window: &mut Window, cx: &mut Context<Self>) {
        let input = number_input(progress, window, cx);
        focus_whole(&input, window, cx);
        self.typing = Some(Typing {
            _changed: cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.finish(true, window, cx),
                // Going to another window, such as to look the number up, is not leaving the field.
                InputEvent::Blur if window.is_window_active() => this.finish(false, window, cx),
                _ => {}
            }),
            input,
        });
        cx.notify();
    }

    /// Saves what was typed. One that cannot be stays in the field while the user is still there.
    fn finish(&mut self, is_there: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typing) = &self.typing else {
            return;
        };
        let text = typing.input.read(cx).value();
        let parsed = Count::of(self.work.0, self.work.1, cx).map(|now| now.parse(&text));
        match parsed {
            Some(Ok(number)) => {
                self.stop(cx);
                let work = self.work;
                count(work, number, How::Typed, false, window, cx);
            }
            Some(Err(message)) => {
                notify_error(message, window, cx);
                if !is_there {
                    self.stop(cx);
                }
            }
            None => self.stop(cx),
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.typing = None;
        cx.notify();
    }
}

impl Render for CountField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (kind, id) = self.work;
        let Some(now) = Count::of(kind, id, cx) else {
            return div();
        };
        // A count on its way: the next one waits for it.
        let busy = AppState::get(cx).is_saving(kind, id);
        let number = match &self.typing {
            Some(typing) => div()
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.stop(cx)))
                .child(
                    InputField::new(&typing.input)
                        .w(NUMBER_WIDTH)
                        .h(theme::CONTROL_HEIGHT)
                        .px_2(),
                )
                .into_any_element(),
            None => glass(h_flex())
                .id("count")
                .w(NUMBER_WIDTH)
                .h(theme::CONTROL_HEIGHT)
                .px_2()
                .rounded(theme::RADIUS)
                .cursor_text()
                .text_step(theme::BODY)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::STRONG))
                .hover(|this| this.bg(sheen()))
                .hint("Digitar o número")
                .when(!busy, |this| {
                    this.on_click(cx.listener(move |this, _, window, cx| {
                        this.begin(now.progress, window, cx);
                    }))
                })
                .child(motion::counter(now.progress.to_string()))
                .into_any_element(),
        };
        let work = self.work;
        let button = |id: &'static str, icon, label: &'static str, by: i32, is_off: bool| {
            icon_only(Button::new(id).glassy(), icon, STEP_BUTTON)
                .tooltip(label)
                .disabled(busy || is_off)
                .on_click(move |_, window, cx| step(work, by, false, window, cx))
        };
        let less = button(
            "count-less",
            IconName::Minus,
            now.unit.fewer(),
            -1,
            now.progress == 0,
        );
        let more = button(
            "count-more",
            IconName::Plus,
            now.unit.more(),
            1,
            now.is_complete(),
        );
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .text_step(theme::LABEL)
                    .text_color(color(theme::MUTED))
                    .child(now.unit.title())
                    .children(now.place.map(|(season, episode)| {
                        div()
                            .min_w_0()
                            .truncate()
                            .child(format!("Temporada {season}, episódio {episode}"))
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().relative().child(number).child(gain(now.progress)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_step(theme::BODY)
                            .text_color(color(theme::MUTED))
                            .children(now.total.map(|total| format!("/ {total}"))),
                    )
                    .child(h_flex().flex_none().gap_1().child(less).child(more)),
            )
            .children((now.total.filter(|total| *total > 0)).map(|total| {
                let share = now.progress as f32 / total as f32;
                let tint = theme::media_shelf_color(MediaShelf::Current);
                div().pt_2().child(meter(share, tint))
            }))
    }
}

/// What was just counted, rising from the number as points do in a game.
fn gain(progress: u32) -> impl IntoElement {
    motion::draw(move |w, cx| {
        let (was, t) = motion::changed("gain", progress, GAIN, w, cx);
        let gained = (was.filter(|_| !cx.reduce_motion()))
            .and_then(|was| progress.checked_sub(was))
            .filter(|gained| *gained > 0);
        div()
            .absolute()
            .top_0()
            .right_2()
            .children(gained.map(|gained| {
                div()
                    .relative()
                    .top(px(10.) - px(13.) * t)
                    .opacity(1. - t * t)
                    .text_step(theme::BODY)
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::media_shelf_color(MediaShelf::Current))
                    .child(format!("+{gained}"))
            }))
    })
}

/// What the menu of a cover offers to count it, away from its page: nothing for what has one part
/// only, or was seen to its end and is on no shelf, as on its page.
pub fn menu_items(menu: Menu, kind: MediaKind, id: i64, cx: &App) -> Menu {
    let state = AppState::get(cx);
    let is_done = of_kind!(kind, M => {
        M::find(state, id).is_some_and(|work| work.data().shelf() == MediaShelf::NoStatus)
            && !M::entries_of(state, id).is_empty()
    });
    let Some(now) = Count::of(kind, id, cx).filter(|now| !is_done && !now.is_single()) else {
        return menu;
    };
    let menu = match now.is_complete() {
        true => menu,
        false => menu.item(
            MenuItem::new(now.unit.more(), IconName::Plus)
                .on_click(move |window, cx| step((kind, id), 1, true, window, cx)),
        ),
    };
    menu.item(
        MenuItem::new("Alterar contagem…", IconName::Pencil)
            .on_click(move |window, cx| open_dialog(kind, id, window, cx)),
    )
}

/// Asks how far the user is.
fn open_dialog(kind: MediaKind, id: i64, window: &mut Window, cx: &mut App) {
    let Some(now) = Count::of(kind, id, cx) else {
        return;
    };
    let state = AppState::get(cx);
    let title: Option<SharedString> = of_kind!(kind, M => {
        M::find(state, id).map(|work| work.data().fields().title.clone().into())
    });
    let input = number_input(now.progress, window, cx);
    let typed = input.clone();
    let save = move |window: &mut Window, cx: &mut App| {
        if AppState::get(cx).is_saving(kind, id) {
            return;
        }
        match now.parse(&typed.read(cx).value()) {
            Ok(number) => {
                window.close_dialog(cx);
                count((kind, id), number, How::Typed, true, window, cx);
            }
            Err(message) => notify_error(message, window, cx),
        }
    };
    let edited = input.clone();
    let is_dirty = move |cx: &App| edited.read(cx).value() != now.progress.to_string();
    let label = match now.total {
        Some(total) => format!("{} (de {total})", now.unit.seen()),
        None => now.unit.seen().to_owned(),
    };
    focus_whole(&input, window, cx);
    open_form_dialog(window, cx, is_dirty, move |dialog, _, _| {
        let (on_ok, on_save) = (save.clone(), save.clone());
        dialog
            .title(dialog_title("Alterar contagem", title.clone()))
            .w(theme::DIALOG_SM)
            .centered()
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                false
            })
            .footer(form_footer(None, "Salvar", false, move |window, cx| {
                on_save(window, cx)
            }))
            .child(v_flex().child(field(label.clone(), InputField::new(&input))))
    });
}

#[cfg(test)]
mod tests {
    use super::{Change, Count, How, Stand, Unit};

    fn at(progress: u32, total: Option<u32>, stand: Stand) -> Count {
        Count {
            place: None,
            unit: Unit::Chapters,
            progress,
            total,
            stand,
        }
    }

    #[test]
    fn the_first_one_counted_begins_it_today() {
        let change = at(0, None, Stand::Waiting).change(1, How::Step);
        let expected = Change {
            starts: true,
            began_today: true,
            is_last: false,
        };
        assert_eq!(change, Some(expected));
    }

    #[test]
    fn a_number_typed_never_says_it_began_today() {
        let change = at(0, None, Stand::Waiting).change(500, How::Typed).unwrap();
        assert!(change.starts && !change.began_today);
        // Nor does one more after it.
        let change = at(500, None, Stand::Stopped)
            .change(501, How::Step)
            .unwrap();
        assert!(change.starts && !change.began_today);
    }

    #[test]
    fn a_number_typed_leaves_what_is_paused_where_it_is() {
        let paused = at(10, None, Stand::Stopped);
        assert!(!paused.change(50, How::Typed).unwrap().starts);
        assert!(paused.change(11, How::Step).unwrap().starts);
    }

    #[test]
    fn only_reaching_the_end_asks_how_it_went() {
        let reading = at(3, Some(12), Stand::Current);
        assert!(reading.change(12, How::Typed).unwrap().is_last);
        assert!(!reading.change(11, How::Typed).unwrap().is_last);
        assert_eq!(reading.change(3, How::Typed), None);
        // Back from past a total that shrank.
        let past = at(13, Some(12), Stand::Current);
        assert!(!past.change(12, How::Step).unwrap().is_last);
    }

    #[test]
    fn a_number_past_the_total_is_refused() {
        let known = at(3, Some(12), Stand::Current);
        assert_eq!(known.parse(" 12 "), Ok(12));
        assert_eq!(known.parse(""), Ok(0));
        assert!(known.parse("13").is_err());
        assert!(known.parse("doze").is_err());
        assert_eq!(at(3, None, Stand::Current).parse("1100"), Ok(1100));
    }
}
