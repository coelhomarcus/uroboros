//! "Editar anime", "Editar mangá" and "Editar quadrinho": what it is, its art and the search that fills
//! it in, as tabs of one dialog, the same as those of a game ([`super::edit_game`]).

use gpui_kit::component::{Icon, v_flex};
use gpui_kit::{prelude::*, *};

use super::media::{Input as _, Media};
use crate::{
    state::AppState,
    theme,
    views::{
        media_art::MediaArtRows,
        media_form::MediaForm,
        media_search::{self, Works},
        search_panel::SearchPanel,
    },
    widgets::{dialog_body_height, open_form_dialog, tab, tab_bar},
};

pub use super::edit_game::Tab;

pub struct EditMedia<M: Media> {
    tab: Tab,
    form: Entity<MediaForm<M>>,
    art: Entity<MediaArtRows>,
    search: Entity<SearchPanel<Works<M>>>,
}

impl<M: Media> EditMedia<M> {
    pub fn open(id: i64, tab: Tab, window: &mut Window, cx: &mut App) {
        let Some(work) = M::find(AppState::get(cx), id).cloned() else {
            return;
        };
        let title = work.data().fields().title.clone();
        let form = cx.new(|cx| MediaForm::edit(&work, window, cx));
        let art = cx.new(|_| MediaArtRows::new(M::KIND, id));
        let search = media_search::metadata_search::<M>(id, &title, window, cx);
        let view = cx.new(|_| Self {
            tab,
            form: form.clone(),
            art,
            search,
        });
        // What was typed in the form is worth a question, whichever tab is in sight.
        let edited = form.clone();
        let is_dirty = move |cx: &App| edited.read(cx).is_dirty(cx);
        open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
            let dialog = dialog
                .title(MediaForm::title(&form, cx))
                // Its tabs differ in height: held by its top, it grows and shrinks below them
                // instead of moving them up and down to stay centred.
                .w(theme::DIALOG_MD)
                .child(view.clone());
            match view.read(cx).tab {
                Tab::Details => {
                    let on_enter = form.clone();
                    dialog
                        .footer(MediaForm::footer(&form, cx))
                        .on_ok(move |_, window, cx| {
                            on_enter.update(cx, |form, cx| form.save(window, cx));
                            false
                        })
                }
                // Each image is saved as it is chosen.
                Tab::Art => dialog,
                // Enter searches, so it must not close the dialog as it does by default.
                Tab::Search => dialog.on_ok(|_, _, _| false),
            }
        });
    }
}

impl<M: Media> Render for EditMedia<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = Tab::ALL.iter().position(|tab| *tab == self.tab);
        let tabs = Tab::ALL.map(|each| {
            tab(
                each.label(),
                Some(Icon::new(each.icon())),
                each.label(),
                None,
                each == self.tab,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = each;
                cx.notify();
            }))
        });
        let body = match self.tab {
            Tab::Details => self.form.clone().into_any_element(),
            Tab::Art => self.art.clone().into_any_element(),
            Tab::Search => div()
                .h(dialog_body_height(px(500.), false, window))
                .child(self.search.clone())
                .into_any_element(),
        };
        v_flex().gap_4().child(tab_bar(active, tabs)).child(body)
    }
}
