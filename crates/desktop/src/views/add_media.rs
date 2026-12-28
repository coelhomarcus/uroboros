//! Dialog to add an anime, a manga or a comic to the catalogue, as that of a game
//! ([`super::add_game`]): found in a search, which fills everything in, or typed by hand.

use std::rc::Rc;

use gpui_kit::component::{WindowExt as _, input::InputState, v_flex};
use gpui_kit::{prelude::*, *};

use super::media::{self, Input as _, Media};
use crate::{
    nav::MediaShelf,
    state::AppState,
    theme,
    views::{
        add_game::type_it_footer,
        game_form::text_input,
        media_form::{MediaForm, Purpose},
        media_search::Works,
        search_panel::SearchPanel,
        watch_form::WatchForm,
    },
    widgets::{dialog_body_height, dialog_title, open_form_dialog},
};

pub struct AddMedia<M: Media> {
    purpose: Purpose,
    query: Entity<InputState>,
    search: Entity<SearchPanel<Works<M>>>,
    /// Where it goes, unless the user changes it.
    shelf: MediaShelf,
    /// Takes the place of the search once there is one to fill in.
    form: Option<Entity<MediaForm<M>>>,
}

impl<M: Media> AddMedia<M> {
    /// To the shelf in sight, else to those meant for later.
    pub fn open(shelf: Option<MediaShelf>, window: &mut Window, cx: &mut App) {
        let shelf =
            (shelf.filter(|shelf| *shelf != MediaShelf::NoStatus)).unwrap_or(MediaShelf::Planning);
        Self::open_named("", shelf, window, cx);
    }

    /// The same, by the name the user already typed.
    pub fn open_named(name: &str, shelf: MediaShelf, window: &mut Window, cx: &mut App) {
        let purpose = Purpose::of(shelf);
        let (one, _) = M::GROUP.names();
        let query = text_input(name, M::TEXT.name_it, window, cx);
        let focus = query.clone();
        let view = cx.new(|cx| {
            let this = cx.entity().downgrade();
            let search = cx.new(|cx| {
                let panel = SearchPanel::<Works<M>>::new(
                    query.clone(),
                    "Escolher",
                    move |(_, found), window, cx| {
                        let found = found.clone();
                        this.update(cx, |this: &mut Self, cx| this.fill_in(found, window, cx))
                            .ok();
                    },
                    cx,
                );
                match purpose {
                    Purpose::Done => panel
                        .asking(format!("Que {one} você terminou?"))
                        .when_known("Registrar neste", |id, window, cx| {
                            window.close_dialog(cx);
                            if let Some(work) = M::find(AppState::get(cx), id).cloned() {
                                WatchForm::open_new(&work, window, cx);
                            }
                        }),
                    Purpose::Library | Purpose::Edit => panel
                        .asking(format!("Que {one} entra na Biblioteca?"))
                        .when_known("Já está no catálogo", media::open_known::<M>),
                }
            });
            Self {
                purpose,
                query,
                search,
                shelf,
                form: None,
            }
        });
        let edited = view.clone();
        // What is typed in the search is not worth a question.
        let is_dirty = move |cx: &App| {
            (edited.read(cx).form.as_ref()).is_some_and(|form| form.read(cx).is_dirty(cx))
        };
        open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
            let on_enter = view.clone();
            dialog
                .title(match &view.read(cx).form {
                    Some(form) => MediaForm::title(form, cx),
                    None => dialog_title(purpose.action::<M>(), None),
                })
                // The search gives way to the form, of another height: held by its top, the
                // dialog does not move under the pointer.
                .w(theme::DIALOG_MD)
                .footer(Self::footer(&view, cx))
                .on_ok(move |_, window, cx| {
                    // During the search, the field itself answers to Enter.
                    if let Some(form) = on_enter.read(cx).form.clone() {
                        form.update(cx, |form, cx| form.save(window, cx));
                    }
                    false
                })
                .child(view.clone())
        });
        // The dialog takes the focus when it opens.
        window.defer(cx, move |window, cx| {
            focus.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    /// The buttons, for the foot of the dialog that shows `view`: those of the form once there is
    /// one, and during the search the way to type it in.
    fn footer(view: &Entity<Self>, cx: &App) -> AnyElement {
        if let Some(form) = &view.read(cx).form {
            return MediaForm::footer(form, cx).into_any_element();
        }
        let view = view.clone();
        type_it_footer(
            M::GROUP.names().0,
            "Preencher à mão",
            move |window, cx| {
                view.update(cx, |this, cx| {
                    let mut typed = M::Input::default();
                    *typed.fields_mut().title = this.query.read(cx).value().trim().to_owned();
                    this.fill_in(typed, window, cx);
                });
            },
        )
        .into_any_element()
    }

    fn fill_in(&mut self, input: M::Input, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let on_back = Rc::new(move |cx: &mut App| {
            this.update(cx, |this, cx| {
                this.form = None;
                cx.notify();
            })
            .ok();
        });
        let (purpose, shelf) = (self.purpose, self.shelf);
        self.form = Some(cx.new(|cx| MediaForm::add(purpose, input, shelf, on_back, window, cx)));
        cx.notify();
    }
}

impl<M: Media> Render for AddMedia<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_, t) = crate::motion::changed(
            "form-step",
            self.form.is_some(),
            crate::motion::NORMAL,
            window,
            cx,
        );
        if let Some(form) = &self.form {
            return div()
                .relative()
                .left(crate::motion::distance(cx, 8.) * (1. - t))
                .opacity(t)
                .child(form.clone())
                .into_any_element();
        }
        v_flex()
            .h(dialog_body_height(px(540.), true, window))
            .child(div().flex_1().min_h_0().child(self.search.clone()))
            .into_any_element()
    }
}
