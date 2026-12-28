//! The one dialog that adds to the catalogue and says where something in it stands. Where it goes is
//! asked at its top, in the search and in the form alike. The search looks first in the catalogue,
//! whose own move there with a click, then in the sites that know what it does not have. It is
//! written once over [`Adds`], for the games ([`super::add_game`]) and for the rest
//! ([`super::add_media`]).

use std::{cell::Cell, rc::Rc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, WindowExt as _, h_flex, input::InputState, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_shared::GameStatus;

use super::{
    game_form::{Standing, text_input},
    link::{names, result_row},
    media::of_kind,
    media_search::Works,
    media_wall::shelf_in_sight,
    search_panel::{Finds, Games, SearchPanel},
};
use crate::{
    nav::{Group, MediaShelf, Route, Section},
    state::AppState,
    theme::{self, TypeScale as _, color},
    widgets::{
        Button, Glassy as _, choices, dialog_body_height, dialog_title, highlight, icon_choice,
        open_form_dialog,
    },
};

type OnBack = Rc<dyn Fn(&mut App)>;

/// What can be added, over the search that finds it.
pub trait Adds: Finds + Sized {
    /// Where one can stand.
    type Standing: Copy + PartialEq + 'static;
    /// One the catalogue does not have yet.
    type New: 'static;
    /// Asks what the search does not say of it.
    type Form: Render;

    const GROUP: Group;
    /// In the search, while nothing is typed.
    const NAME_IT: &'static str;

    /// The place on `shelf`, in the words of this kind.
    fn standing(shelf: MediaShelf) -> Self::Standing;
    fn shelf(standing: Self::Standing) -> MediaShelf;
    /// Every place, side by side, with the one that is `chosen` lit.
    fn cards(
        chosen: Self::Standing,
        pick: impl Fn(Self::Standing, &mut Window, &mut App) + Clone + 'static,
    ) -> Div;

    /// Those of the catalogue called `query`, and the ones a site found that are in it already
    /// (`known`), no more than `most`: the likely ones first.
    fn mine(
        standing: Self::Standing,
        query: &str,
        known: &[i64],
        most: usize,
        cx: &mut App,
    ) -> Vec<Mine>;
    /// Puts one of the catalogue there. One seen to its end still has its form to save.
    fn put(id: i64, standing: Self::Standing, window: &mut Window, cx: &mut App);

    fn found(found: &Self::Found) -> Self::New;
    fn typed(title: &str) -> Self::New;
    fn form(
        new: Self::New,
        standing: Self::Standing,
        on_back: OnBack,
        window: &mut Window,
        cx: &mut Context<Self::Form>,
    ) -> Self::Form;
    fn stand(
        form: &mut Self::Form,
        standing: Self::Standing,
        window: &mut Window,
        cx: &mut Context<Self::Form>,
    );
    fn is_dirty(form: &Self::Form, cx: &App) -> bool;
    fn save(form: &mut Self::Form, window: &mut Window, cx: &mut Context<Self::Form>);
    /// The name of what is being added, when no field has it.
    fn name(form: &Self::Form) -> Option<SharedString>;
    fn footer(form: &Entity<Self::Form>, cx: &App) -> Div;
}

/// One of the catalogue, as the search shows it.
pub struct Mine {
    pub id: i64,
    pub title: String,
    pub details: String,
    pub cover: AnyElement,
    /// What a click does to it. `None` when it is there already.
    pub action: Option<String>,
}

/// Of those of the catalogue: while nothing is typed, and over what the sites found.
const MOST_IDLE: usize = 30;
const MOST_FOUND: usize = 4;

/// Opens the dialog on `group`, to put something on `shelf`.
pub fn open(group: Group, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
    let step = step_of(group, "", shelf, window, cx);
    show(step, window, cx);
}

/// The same for what is in sight: of the tab, and to the shelf open. Where every shelf is, it starts
/// on those seen to their end, what is recorded the most.
pub fn open_in_sight(window: &mut Window, cx: &mut App) {
    let route = AppState::get(cx).route;
    let status = match route {
        _ if route.section() == Some(Section::Wishes) => Some(GameStatus::Wishlist),
        Route::Shelf(shelf) => shelf.status(),
        _ => None,
    };
    if let Some(status) = status {
        let step = Add::<Games>::step("", Standing::On(status), window, cx);
        return show(step, window, cx);
    }
    let group = (Group::ALL.into_iter())
        .find(|group| Some(group.tab()) == route.tab())
        .unwrap_or(Group::Games);
    let shelf = (shelf_in_sight(cx))
        .filter(|shelf| *shelf != MediaShelf::NoStatus)
        .unwrap_or(MediaShelf::Done);
    open(group, shelf, window, cx);
}

/// The dialog on `group`, with what was already said.
fn step_of(
    group: Group,
    name: &str,
    shelf: MediaShelf,
    window: &mut Window,
    cx: &mut App,
) -> Rc<dyn Step> {
    let Some(kind) = group.kind() else {
        return Add::<Games>::step(name, Games::standing(shelf), window, cx);
    };
    of_kind!(kind, M => Add::<Works<M>>::step(name, shelf, window, cx))
}

fn show(step: Rc<dyn Step>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| AddDialog { step });
    let edited = view.clone();
    let is_dirty = move |cx: &App| edited.read(cx).step.is_dirty(cx);
    let first = view.clone();
    open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
        let on_enter = view.clone();
        let step = view.read(cx).step.clone();
        dialog
            .title(step.title(cx))
            // The search gives way to the form, of another height: held by its top, the dialog does
            // not move under the pointer.
            .w(theme::DIALOG_MD)
            .footer(step.footer(cx))
            .on_ok(move |_, window, cx| {
                let step = on_enter.read(cx).step.clone();
                step.save(window, cx);
                false
            })
            .child(view.clone())
    });
    // The dialog takes the focus when it opens.
    window.defer(cx, move |window, cx| {
        let step = first.read(cx).step.clone();
        step.focus(window, cx);
    });
}

/// The dialog, on the kind of thing it adds now.
struct AddDialog {
    step: Rc<dyn Step>,
}

impl AddDialog {
    fn turn_to(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        if group == self.step.group() {
            return;
        }
        // What was typed and where it goes are said once.
        let (name, shelf) = (self.step.query(cx), self.step.shelf(cx));
        self.step = step_of(group, &name, shelf, window, cx);
        self.step.focus(window, cx);
        cx.notify();
    }
}

impl Render for AddDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.step.group();
        // Another kind would throw away what the form has.
        let kinds = (!self.step.is_form(cx)).then(|| {
            choices(
                Group::ALL.iter().position(|group| *group == current),
                Group::ALL.into_iter().map(|group| {
                    icon_choice(group.label(), group.icon(), group.label(), group == current)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.turn_to(group, window, cx)),
                        )
                }),
            )
        });
        v_flex()
            .pt_2()
            .gap_3()
            .children(kinds)
            .child(self.step.view())
    }
}

/// What the dialog asks of the kind it is on.
pub trait Step {
    fn group(&self) -> Group;
    fn view(&self) -> AnyView;
    fn title(&self, cx: &App) -> AnyElement;
    fn footer(&self, cx: &App) -> AnyElement;
    fn is_form(&self, cx: &App) -> bool;
    fn is_dirty(&self, cx: &App) -> bool;
    /// During the search, the field itself answers to Enter.
    fn save(&self, window: &mut Window, cx: &mut App);
    fn focus(&self, window: &mut Window, cx: &mut App);
    fn query(&self, cx: &App) -> SharedString;
    fn shelf(&self, cx: &App) -> MediaShelf;
}

/// Finds one, in the catalogue or out of it, and then asks how the user stands with it.
pub struct Add<F: Adds> {
    /// Shared with the rows of the search, which say what a click does.
    standing: Rc<Cell<F::Standing>>,
    query: Entity<InputState>,
    search: Entity<SearchPanel<F>>,
    /// Takes the place of the search once there is one to fill in.
    form: Option<Entity<F::Form>>,
}

impl<F: Adds> Add<F> {
    pub fn step(
        name: &str,
        standing: F::Standing,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<dyn Step> {
        let query = text_input(name, F::NAME_IT, window, cx);
        let standing = Rc::new(Cell::new(standing));
        Rc::new(cx.new(|cx| {
            let this = cx.entity().downgrade();
            let search = cx.new(|cx| {
                let shown = standing.clone();
                SearchPanel::<F>::new(
                    query.clone(),
                    "Escolher",
                    move |found, window, cx| {
                        let new = F::found(found);
                        this.update(cx, |this: &mut Self, cx| this.fill_in(new, window, cx))
                            .ok();
                    },
                    cx,
                )
                .asking(format!("Que {} você quer adicionar?", F::GROUP.names().0))
                .with_mine(move |query, known, cx| mine::<F>(&shown, query, known, cx))
            });
            Self {
                standing,
                query,
                search,
                form: None,
            }
        }))
    }

    fn fill_in(&mut self, new: F::New, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let on_back = Rc::new(move |cx: &mut App| {
            this.update(cx, |this, cx| {
                this.form = None;
                cx.notify();
            })
            .ok();
        });
        let standing = self.standing.get();
        self.form = Some(cx.new(|cx| F::form(new, standing, on_back, window, cx)));
        cx.notify();
    }

    fn pick(&mut self, standing: F::Standing, window: &mut Window, cx: &mut Context<Self>) {
        self.standing.set(standing);
        if let Some(form) = &self.form {
            form.update(cx, |form, cx| F::stand(form, standing, window, cx));
        }
        // What a click does to those of the catalogue changed with it.
        self.search.update(cx, |_, cx| cx.notify());
        cx.notify();
    }
}

/// Those of the catalogue, each with the button that puts it where the user said.
fn mine<F: Adds>(
    standing: &Rc<Cell<F::Standing>>,
    query: &str,
    known: &[i64],
    cx: &mut App,
) -> Vec<AnyElement> {
    let to = standing.get();
    let most = match query.is_empty() {
        true => MOST_IDLE,
        false => MOST_FOUND,
    };
    (F::mine(to, query, known, most, cx).into_iter())
        .map(|one| {
            let id = one.id;
            let is_there = one.action.is_none();
            let label = one.action.unwrap_or_else(|| "Já está aí".into());
            let action = Button::new(("put", id as u64))
                .glassy()
                .label(label)
                .disabled(is_there)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    F::put(id, to, window, cx);
                });
            result_row(("mine", id as u64))
                .cursor_default()
                .child(one.cover)
                .child(names(highlight(one.title, query), one.details))
                .child(h_flex().flex_none().child(action))
                .into_any_element()
        })
        .collect()
}

impl<F: Adds> Step for Entity<Add<F>> {
    fn group(&self) -> Group {
        F::GROUP
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn title(&self, cx: &App) -> AnyElement {
        let name = (self.read(cx).form.as_ref()).and_then(|form| F::name(form.read(cx)));
        dialog_title(
            match self.is_form(cx) {
                true => format!("Adicionar {}", F::GROUP.names().0),
                false => "Adicionar".into(),
            },
            name,
        )
    }

    fn footer(&self, cx: &App) -> AnyElement {
        if let Some(form) = &self.read(cx).form {
            return F::footer(form, cx).into_any_element();
        }
        let this = self.clone();
        type_it_footer(move |window, cx| {
            this.update(cx, |this, cx| {
                let new = F::typed(this.query.read(cx).value().trim());
                this.fill_in(new, window, cx);
            });
        })
        .into_any_element()
    }

    fn is_form(&self, cx: &App) -> bool {
        self.read(cx).form.is_some()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        // What is typed in the search is not worth a question.
        (self.read(cx).form.as_ref()).is_some_and(|form| F::is_dirty(form.read(cx), cx))
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        if let Some(form) = self.read(cx).form.clone() {
            form.update(cx, |form, cx| F::save(form, window, cx));
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let query = self.read(cx).query.clone();
        query.update(cx, |input, cx| input.focus(window, cx));
    }

    fn query(&self, cx: &App) -> SharedString {
        self.read(cx).query.read(cx).value()
    }

    fn shelf(&self, cx: &App) -> MediaShelf {
        F::shelf(self.read(cx).standing.get())
    }
}

impl<F: Adds> Render for Add<F> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, t) = crate::motion::changed(
            "form-step",
            self.form.is_some(),
            crate::motion::NORMAL,
            window,
            cx,
        );
        let this = cx.entity().downgrade();
        let pick = move |standing: F::Standing, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.pick(standing, window, cx))
                .ok();
        };
        let body = match &self.form {
            Some(form) => div()
                .relative()
                .left(crate::motion::distance(cx, 8.) * (1. - t))
                .opacity(t)
                .child(form.clone()),
            None => div()
                .h(dialog_body_height(px(540.), true, window) - OVER_SEARCH)
                .child(self.search.clone()),
        };
        v_flex()
            .gap_3()
            .child(F::cards(self.standing.get(), pick))
            .child(body)
    }
}

/// What stands over the search: the kinds and the places, with the gaps between them.
const OVER_SEARCH: Pixels = px(120.);

/// Under a search: the way on for one nobody has heard of.
fn type_it_footer(on_click: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .child(
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child("Não achou o que procura?"),
        )
        .child(
            Button::new("type-it")
                .glassy()
                .icon(IconName::Pencil)
                .label("Preencher à mão")
                .on_click(move |_, window, cx| on_click(window, cx)),
        )
}
