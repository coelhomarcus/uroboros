//! Dialog to change what an anime or a manga is, as tabs as "Editar jogo" has them: its title, how
//! many episodes, chapters or volumes it has, when the user began it and what they wrote of it, and
//! its art. Where it stands and how far the user got change on its page; what describes it, on AniList
//! or MyAnimeList.

use chrono::NaiveDate;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Icon, WindowExt as _, h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{AnimeStatus, MangaStatus, MediaKind};

use crate::{
    edit::Edit,
    state::{AppState, notify_error, save_media},
    theme, toast,
    views::{
        date_field::DateField,
        game_form::{date_input, text_input},
        media_art::MediaArtRows,
    },
    widgets::{dialog_title, field, form_footer, open_form_dialog, tab, tab_bar},
};

/// Everything the user can change in the form.
type Fields = [SharedString; 5];

pub struct EditMedia {
    kind: MediaKind,
    id: i64,
    title: Entity<InputState>,
    /// Episodes of an anime, chapters of a manga.
    total: Entity<InputState>,
    /// Of a manga only.
    volumes: Entity<InputState>,
    /// `None` for one not begun, which has no date to put right.
    started_on: Option<Entity<DateField>>,
    notes: Entity<TextareaState>,
    saving: bool,
    opened: Option<Fields>,
}

/// What the form starts from, as the catalogue has it now.
struct Shown {
    title: String,
    total: Option<u32>,
    volumes: Option<u32>,
    is_begun: bool,
    started_on: Option<NaiveDate>,
    notes: String,
}

impl EditMedia {
    pub fn open(kind: MediaKind, id: i64, tab: Tab, window: &mut Window, cx: &mut App) {
        let state = AppState::get(cx);
        let shown = match kind {
            MediaKind::Anime => state.anime(id).map(|anime| Shown {
                title: anime.data.title.clone(),
                total: anime.data.episodes,
                volumes: None,
                is_begun: !matches!(anime.data.status, None | Some(AnimeStatus::Planning)),
                started_on: anime.data.started_on,
                notes: anime.data.notes.clone(),
            }),
            MediaKind::Manga => state.manga(id).map(|manga| Shown {
                title: manga.data.title.clone(),
                total: manga.data.chapters,
                volumes: manga.data.volumes,
                is_begun: !matches!(manga.data.status, None | Some(MangaStatus::Planning)),
                started_on: manga.data.started_on,
                notes: manga.data.notes.clone(),
            }),
        };
        let Some(shown) = shown else {
            return;
        };
        let name: SharedString = shown.title.clone().into();
        let form = cx.new(|cx| Self::new(kind, id, shown, window, cx));
        let art = cx.new(|_| MediaArtRows::new(kind, id));
        let view = cx.new(|_| EditMediaTabs {
            tab,
            form: form.clone(),
            art,
        });
        // What was typed in the form is worth a question, whichever tab is in sight.
        let edited = form.clone();
        let is_dirty = move |cx: &App| edited.read(cx).is_dirty(cx);
        let action = match kind {
            MediaKind::Anime => "Editar anime",
            MediaKind::Manga => "Editar mangá",
        };
        open_form_dialog(window, cx, is_dirty, move |dialog, _, cx| {
            let dialog = dialog
                .title(dialog_title(action, Some(name.clone())))
                // Its tabs differ in height: held by its top, it grows and shrinks below them
                // instead of moving them up and down to stay centred, as "Editar jogo".
                .w(theme::DIALOG_MD)
                .child(view.clone());
            match view.read(cx).tab {
                Tab::Details => {
                    let on_enter = form.clone();
                    let saved = form.clone();
                    let saving = form.read(cx).saving;
                    dialog
                        .footer(form_footer(None, "Salvar", saving, move |window, cx| {
                            saved.update(cx, |form, cx| form.save(window, cx));
                        }))
                        .on_ok(move |_, window, cx| {
                            on_enter.update(cx, |form, cx| form.save(window, cx));
                            false
                        })
                }
                // Each image is saved as it is chosen.
                Tab::Art => dialog,
            }
        });
    }

    fn new(
        kind: MediaKind,
        id: i64,
        shown: Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let number = |value: Option<u32>| value.map(|n| n.to_string()).unwrap_or_default();
        let mut form = Self {
            kind,
            id,
            title: text_input(&shown.title, "Título", window, cx),
            total: text_input(&number(shown.total), "Não se sabe", window, cx),
            volumes: text_input(&number(shown.volumes), "Não se sabe", window, cx),
            started_on: (shown.is_begun || shown.started_on.is_some())
                .then(|| date_input(shown.started_on, window, cx)),
            notes: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(5)
                    .placeholder("O que quiser lembrar: onde assistir, com quem, de onde parou...")
                    .default_value(shown.notes)
            }),
            saving: false,
            opened: None,
        };
        form.opened = Some(form.fields(cx));
        form
    }

    fn fields(&self, cx: &App) -> Fields {
        [
            self.title.read(cx).value(),
            self.total.read(cx).value(),
            self.volumes.read(cx).value(),
            (self.started_on.as_ref())
                .map_or_else(SharedString::default, |on| on.read(cx).text(cx)),
            self.notes.read(cx).value(),
        ]
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.opened.as_ref() != Some(&self.fields(cx))
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let title = self.title.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return notify_error("O título não pode ficar vazio.", window, cx);
        }
        let count = |input: &Entity<InputState>| -> Result<Option<u32>, ()> {
            let text = input.read(cx).value();
            let text = text.trim();
            match text {
                "" => Ok(None),
                _ => text
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .map(Some)
                    .ok_or(()),
            }
        };
        let (Ok(total), Ok(volumes)) = (count(&self.total), count(&self.volumes)) else {
            return notify_error(
                "Use um número inteiro maior que zero, ou deixe vazio.",
                window,
                cx,
            );
        };
        let started_on = self.started_on.as_ref().map(|on| on.read(cx).date(cx));
        let Ok(started_on) = started_on.transpose() else {
            return notify_error("Use datas no formato dd/mm/aaaa.", window, cx);
        };
        let notes = self.notes.read(cx).value().trim().to_owned();
        let (kind, id) = (self.kind, self.id);
        let state = AppState::get(cx);
        // What it is now, with only what the form changes: where it stands stays as it is.
        let request = match kind {
            MediaKind::Anime => state.anime(id).map(|anime| {
                let mut input = anime.data.clone();
                input.title = title;
                input.episodes = total;
                input.started_on = started_on.unwrap_or(input.started_on);
                input.notes = notes;
                input.progress = total.map_or(input.progress, |total| input.progress.min(total));
                Request::Anime(Box::new(input))
            }),
            MediaKind::Manga => state.manga(id).map(|manga| {
                let mut input = manga.data.clone();
                input.title = title;
                input.chapters = total;
                input.volumes = volumes;
                input.started_on = started_on.unwrap_or(input.started_on);
                input.notes = notes;
                let total = input.total();
                input.progress = total.map_or(input.progress, |total| input.progress.min(total));
                Request::Manga(Box::new(input))
            }),
        };
        let Some(request) = request else {
            return;
        };
        self.saving = true;
        cx.notify();
        let form = cx.entity().downgrade();
        save_media(
            kind,
            id,
            window,
            cx,
            move |api| async move {
                match request {
                    Request::Anime(input) => api.update_anime(id, *input).await.map(Edit::from),
                    Request::Manga(input) => api.update_manga(id, *input).await.map(Edit::from),
                }
            },
            move |result, window, cx| {
                form.update(cx, |form, cx| {
                    form.saving = false;
                    cx.notify();
                })
                .ok();
                if let Ok(edit) = result {
                    window.close_dialog(cx);
                    toast::success("Alterações salvas", window, cx);
                    AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                }
            },
        );
    }
}

enum Request {
    Anime(Box<uroboros_shared::AnimeInput>),
    Manga(Box<uroboros_shared::MangaInput>),
}

impl Render for EditMedia {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let counts = match self.kind {
            MediaKind::Anime => {
                h_flex().child(field("Total de episódios", Input::new(&self.total)).flex_1())
            }
            MediaKind::Manga => h_flex()
                .gap_3()
                .child(field("Total de capítulos", Input::new(&self.total)).flex_1())
                .child(field("Total de volumes", Input::new(&self.volumes)).flex_1()),
        };
        v_flex()
            .pt_2()
            .gap_5()
            .child(field("Título", Input::new(&self.title)))
            .child(counts)
            .children((self.started_on.clone()).map(|on| field("Começou em", on)))
            .child(field("Anotações", Textarea::new(&self.notes)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Its title, its counts and the notes.
    Details,
    /// Its cover and its banner.
    Art,
}

impl Tab {
    const ALL: [Self; 2] = [Self::Details, Self::Art];

    fn label(self) -> &'static str {
        match self {
            Self::Details => "Informações",
            Self::Art => "Arte",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Details => IconName::Pencil,
            Self::Art => IconName::Image,
        }
    }
}

/// The tabs of the dialog, over the one in sight.
struct EditMediaTabs {
    tab: Tab,
    form: Entity<EditMedia>,
    art: Entity<MediaArtRows>,
}

impl Render for EditMediaTabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        };
        v_flex().gap_4().child(tab_bar(active, tabs)).child(body)
    }
}
