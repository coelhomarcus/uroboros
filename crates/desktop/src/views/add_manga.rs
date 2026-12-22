//! Dialog to add a manga, light novels too: found on AniList or MyAnimeList, which fill everything
//! in, or by its name alone. The shelf it goes to is chosen above the results, so one click on a
//! result adds it. The same search links a manga of the catalogue to one of them.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, WindowExt as _, h_flex,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{MangaInput, MangaResult, MangaStatus, MediaKind, MediaSource};

use crate::nav::MangaShelf;

use crate::{
    api::ApiError,
    edit::Edit,
    format,
    logos::Logo,
    nav::Route,
    state::{AppState, flatten, save_media, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{add_game::type_it_footer, game_form::text_input, manga, watch_form::WatchForm},
    widgets::{
        Button, Glassy as _, Shape, choice, choices, cover_image, dialog_body_height, dialog_title,
        empty_state, logo_choice, open_dialog, placeholder, tag,
    },
};

/// Pause in the typing that starts a search.
const TYPING_PAUSE: Duration = Duration::from_millis(450);
const COVER: Pixels = px(76.);
/// Results shown while a search runs.
const WAITING_ROWS: usize = 4;

pub struct AddManga {
    input: Entity<InputState>,
    /// Where what is added goes.
    goal: Goal,
    /// Where the search looks.
    source: MediaSource,
    results: Results,
    /// The search running, which a new one replaces.
    search: Option<Task<()>>,
    /// The result being added, by its place in the list, whose button waits.
    adding: Option<usize>,
    /// Something is being added: another click would add it twice.
    busy: bool,
    /// The manga of the catalogue a result is linked to, in place of adding one.
    link: Option<i64>,
    _input_changed: Subscription,
}

/// Where an added manga goes: one of the shelves, or straight among those read, with the record
/// of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goal {
    Shelf(MangaStatus),
    Read,
}

impl Goal {
    /// In the order of the shelves.
    const ALL: [Self; 5] = [
        Self::Shelf(MangaStatus::Reading),
        Self::Read,
        Self::Shelf(MangaStatus::Planning),
        Self::Shelf(MangaStatus::Paused),
        Self::Shelf(MangaStatus::Dropped),
    ];

    /// That of the shelf in sight, else the one of those meant to be read.
    fn of(shelf: Option<MangaShelf>) -> Self {
        match shelf {
            Some(MangaShelf::Read) => Self::Read,
            Some(shelf) => shelf
                .status()
                .map_or(Self::Shelf(MangaStatus::Planning), Self::Shelf),
            None => Self::Shelf(MangaStatus::Planning),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Shelf(status) => status.as_str(),
            Self::Read => "read",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Shelf(status) => format::manga_status(status),
            Self::Read => "Lido",
        }
    }
}

enum Results {
    Idle,
    /// MyAnimeList refuses a search of fewer than three letters.
    TooShort,
    Loading,
    /// With the source asked, which is not that of the results when AniList failed.
    Ready(MediaSource, Vec<MangaResult>),
    Failed(ApiError),
}

impl AddManga {
    /// To the shelf in sight, else to those meant to be read.
    pub fn open(shelf: Option<MangaShelf>, window: &mut Window, cx: &mut App) {
        Self::show(Goal::of(shelf), None, window, cx);
    }

    /// Finds the manga `id` of the catalogue on AniList or MyAnimeList, to take what describes it from
    /// there: one added by its name alone, or linked to the wrong one.
    pub fn open_link(id: i64, window: &mut Window, cx: &mut App) {
        Self::show(Goal::of(None), Some(id), window, cx);
    }

    fn show(goal: Goal, link: Option<i64>, window: &mut Window, cx: &mut App) {
        let linked = link
            .and_then(|id| AppState::get(cx).manga(id))
            .map(|m| m.data.title.clone());
        let input = text_input(
            linked.as_deref().unwrap_or_default(),
            "Nome do mangá",
            window,
            cx,
        );
        let focus = input.clone();
        // MyAnimeList when it can be asked, which takes its Client ID; else AniList, which takes
        // nothing.
        let source = match AppState::get(cx).integrations.mal {
            true => MediaSource::Mal,
            false => MediaSource::Anilist,
        };
        let view = cx.new(|cx| Self {
            _input_changed: cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
                match event {
                    InputEvent::PressEnter { .. } => this.run(cx),
                    InputEvent::Change => this.run_after_pause(cx),
                    _ => {}
                }
            }),
            input,
            goal,
            results: Results::Idle,
            source,
            search: None,
            adding: None,
            busy: false,
            link,
        });
        if link.is_some() {
            // The name is there already, so is the search.
            view.update(cx, |this, cx| this.run(cx));
        }
        open_dialog(window, cx, move |dialog, _, _| {
            let typed = view.clone();
            let dialog = match &linked {
                Some(title) => dialog.title(dialog_title(
                    "Buscar no AniList ou no MyAnimeList",
                    Some(title.clone().into()),
                )),
                None => dialog
                    .title(dialog_title("Adicionar mangá", None))
                    .footer(type_it_footer("Adicionar só o nome", move |window, cx| {
                        typed.update(cx, |this, cx| this.add_typed(window, cx));
                    })),
            };
            dialog.w(theme::DIALOG_MD).child(view.clone())
        });
        window.defer(cx, move |window, cx| {
            focus.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    fn run_after_pause(&mut self, cx: &mut Context<Self>) {
        if self.input.read(cx).value().trim().is_empty() {
            return self.run(cx);
        }
        if !matches!(&self.results, Results::Ready(_, found) if !found.is_empty()) {
            self.results = Results::Loading;
        }
        cx.notify();
        self.search = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            this.update(cx, Self::run).ok();
        }));
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.results = Results::Idle;
            self.search = None;
            return cx.notify();
        }
        let source = self.source;
        if source == MediaSource::Mal && query.chars().count() < 3 {
            self.results = Results::TooShort;
            self.search = None;
            return cx.notify();
        }
        let Some(api) = AppState::get(cx).api() else {
            return;
        };
        let request = api.spawn(move |api| api.search_manga(source, query));
        if !matches!(&self.results, Results::Ready(_, found) if !found.is_empty()) {
            self.results = Results::Loading;
        }
        self.search = Some(cx.spawn(async move |this, cx| {
            let result = flatten(request.await);
            this.update(cx, |this, cx| {
                this.search = None;
                this.results = match result {
                    Ok(found) => Results::Ready(source, found),
                    Err(error) => Results::Failed(error),
                };
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn add_found(
        &mut self,
        index: usize,
        found: &MangaResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let mut input = found.input();
        self.adding = Some(index);
        cx.notify();
        self.add(&mut input, window, cx);
    }

    /// Takes what describes `found` for the manga being linked. Where the user stands with it, and
    /// what they wrote, stays.
    fn link_found(
        &mut self,
        index: usize,
        found: &MangaResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.link.filter(|_| !self.busy) else {
            return;
        };
        let Some(current) = AppState::get(cx).manga(id).cloned() else {
            return;
        };
        self.adding = Some(index);
        self.busy = true;
        cx.notify();
        let mut input = found.input();
        let mine = current.data;
        input.status = mine.status;
        input.started_on = mine.started_on;
        input.notes = mine.notes;
        input.progress = match input.total() {
            Some(total) => mine.progress.min(total),
            None => mine.progress,
        };
        let message = match found.source {
            MediaSource::Anilist => "Vinculado ao AniList",
            MediaSource::Mal => "Vinculado ao MyAnimeList",
        };
        let this = cx.entity().downgrade();
        save_media(
            MediaKind::Manga,
            id,
            window,
            cx,
            move |api| async move { api.update_manga(id, input).await },
            move |result, window, cx| {
                this.update(cx, |this, cx| {
                    this.adding = None;
                    this.busy = false;
                    cx.notify();
                })
                .ok();
                if let Ok(linked) = result {
                    window.close_dialog(cx);
                    toast::success(message, window, cx);
                    let edit = Edit::from(linked);
                    AppState::global(cx).update(cx, |state, cx| state.apply(vec![edit], cx));
                }
            },
        );
    }

    fn add_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.input.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return toast::warning("Escreva o nome do mangá primeiro.", window, cx);
        }
        let mut input = MangaInput {
            title,
            ..MangaInput::default()
        };
        self.add(&mut input, window, cx);
    }

    fn add(&mut self, input: &mut MangaInput, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        let status = match self.goal {
            Goal::Shelf(status) => status,
            // Added with the record of it, which its own form asks for: nothing is added until then.
            Goal::Read => {
                self.adding = None;
                self.busy = false;
                window.close_dialog(cx);
                return WatchForm::open_new_manga(input.clone(), window, cx);
            }
        };
        input.status = Some(status);
        if status == MangaStatus::Reading {
            input.started_on = Some(chrono::Local::now().date_naive());
        }
        let input = input.clone();
        let this = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| async move { api.create_manga(input).await },
            move |result, window, cx| {
                this.update(cx, |this, cx| {
                    this.adding = None;
                    this.busy = false;
                    cx.notify();
                })
                .ok();
                let Ok(added) = result else {
                    return;
                };
                window.close_dialog(cx);
                toast::success(format!("{} adicionado", added.data.title), window, cx);
                let id = added.id;
                AppState::global(cx)
                    .update(cx, |state, cx| state.apply(vec![Edit::from(added)], cx));
                AppState::navigate(Route::MangaPage(id), cx);
            },
        );
    }

    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.results {
            Results::Idle => empty_state(
                IconName::Search,
                "Que mangá entra no catálogo?",
                match self.source {
                    MediaSource::Anilist => "A busca é no AniList. Ela traz light novels, manhwas e manhuas também.",
                    MediaSource::Mal => "A busca é no MyAnimeList. Ela traz light novels, manhwas e manhuas também.",
                },
            )
            .into_any_element(),
            Results::TooShort => empty_state(
                IconName::Search,
                "Digite ao menos 3 letras",
                "O MyAnimeList só busca a partir de três letras.",
            )
            .into_any_element(),
            Results::Loading => v_flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .pr(theme::SCROLL_GUTTER)
                .children((0..WAITING_ROWS).map(waiting_row))
                .into_any_element(),
            Results::Failed(ApiError::NotConfigured(_)) => empty_state(
                IconName::KeyRound,
                "Falta o Client ID do MyAnimeList",
                "Ele vai em Configurações > Integrações, onde está como criar o seu. Sem ele, a busca \
                 é só no AniList.",
            )
            .into_any_element(),
            Results::Failed(error) => empty_state(
                IconName::TriangleAlert,
                "A busca não funcionou",
                error.to_string(),
            )
            .into_any_element(),
            Results::Ready(_, found) if found.is_empty() => empty_state(
                IconName::SearchX,
                "Nenhum resultado",
                "Tente o título em japonês romanizado, ou em inglês.",
            )
            .into_any_element(),
            Results::Ready(asked, found) => {
                // AniList did not answer, so MyAnimeList did: the user should know.
                let answered = found.first().map(|result| result.source);
                let fallback = (answered != Some(*asked)).then(|| {
                    div()
                        .flex_none()
                        .pb_2()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child("O AniList não respondeu agora. Estes resultados são do MyAnimeList.")
                });
                let rows: Vec<AnyElement> = (found.clone().into_iter().enumerate())
                    .map(|(index, result)| self.row(index, result, cx))
                    .collect();
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .children(fallback)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .pr(theme::SCROLL_GUTTER)
                            .children(rows),
                    )
                    .into_any_element()
            }
        }
    }

    fn row(&self, index: usize, result: MangaResult, cx: &mut Context<Self>) -> AnyElement {
        let known = (AppState::get(cx).library.manga.iter())
            .find(|manga| {
                let data = &manga.data;
                (result.anilist_id.is_some() && data.anilist_id == result.anilist_id)
                    || (result.mal_id.is_some() && data.mal_id == result.mal_id)
            })
            .map(|manga| manga.id);
        let volumes = (result.volumes).map(|n| format::count(n as usize, "volume", "volumes"));
        let details: Vec<String> = [
            (result.format).map(|f| format::manga_format(f, result.country.as_deref()).to_owned()),
            result.published_on.map(|on| on.format("%Y").to_string()),
            (result.chapters)
                .map(|n| format::count(n as usize, "capítulo", "capítulos"))
                .or(volumes),
            result.authors.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let action = match (known, self.link) {
            (Some(id), Some(link)) if id == link => Button::new(("linked", index))
                .glassy()
                .label("Vinculado")
                .disabled(true),
            (None, Some(_)) => {
                let found = result.clone();
                Button::new(("link", index))
                    .glassy()
                    .label("Vincular")
                    .loading(self.adding == Some(index))
                    .disabled(self.adding.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.link_found(index, &found, window, cx);
                    }))
            }
            (Some(id), _) => Button::new(("known-manga", index))
                .glassy()
                .label("Já está no catálogo")
                .on_click(move |_, window, cx| manga::open_known(id, window, cx)),
            (None, None) => {
                let found = result.clone();
                Button::new(("add-manga", index))
                    .glassy()
                    .label("Adicionar")
                    .loading(self.adding == Some(index))
                    .disabled(self.adding.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_found(index, &found, window, cx);
                    }))
            }
        };
        let other_title = result.title_romaji.clone().or(result.title_native.clone());
        h_flex()
            .id(("manga-result", index))
            .flex_none()
            .items_start()
            .gap_4()
            .py_4()
            .pr_3()
            .border_b_1()
            .border_color(color(theme::BORDER))
            .child(cover_image(
                &result.title,
                result.cover_url.as_deref(),
                result.cover_explicit,
                COVER,
                cx,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_step(theme::BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(theme::STRONG))
                            .child(crate::widgets::highlight(
                                result.title,
                                &self.input.read(cx).value(),
                            )),
                    )
                    .children(other_title.map(|title| {
                        div()
                            .text_step(theme::CAPTION)
                            .text_color(color(theme::MUTED))
                            .truncate()
                            .child(title)
                    }))
                    .child(
                        div()
                            .text_step(theme::CAPTION)
                            .text_color(color(theme::MUTED))
                            .child(details.join(" · ")),
                    )
                    .children(result.summary.map(|summary| {
                        div()
                            .text_step(theme::CAPTION)
                            .text_color(color(theme::MUTED))
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(summary.replace(['\r', '\n'], " "))
                    }))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .children(result.genres.into_iter().take(6).map(tag)),
                    ),
            )
            .child(h_flex().flex_none().child(action))
            .into_any_element()
    }
}

/// Two rows of choices in one view would share where their highlight is, and each would draw it
/// where the other one put it: an id of its own keeps it apart.
fn apart(id: &'static str, choices: Div) -> Stateful<Div> {
    div().id(id).flex_none().child(choices)
}

/// A result that has not come yet, as blocks of its size.
fn waiting_row(index: usize) -> Div {
    let line = |width: Pixels, height: Pixels| placeholder().w(width).h(height);
    let title = [px(220.), px(300.), px(180.), px(260.)][index % 4];
    h_flex()
        .flex_none()
        .items_start()
        .gap_4()
        .py_4()
        .pr_3()
        .border_b_1()
        .border_color(color(theme::BORDER))
        .child(
            placeholder()
                .flex_none()
                .w(COVER)
                .h(Shape::Portrait.height(COVER)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(line(title, theme::BODY.line - px(4.)))
                .child(line(px(160.), theme::CAPTION.line - px(4.)))
                .child(line(px(200.), theme::CAPTION.line - px(4.)))
                .child(placeholder().w_full().h(theme::CAPTION.line - px(4.)))
                .child(
                    h_flex()
                        .gap_1()
                        .children([px(44.), px(56.), px(38.)].map(|w| line(w, px(16.)))),
                ),
        )
}

impl Render for AddManga {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.search.is_some();
        let sources = MediaSource::ALL;
        let current = self.goal;
        let shelves = Goal::ALL;
        v_flex()
            .h(dialog_body_height(px(540.), true, window))
            .pt_2()
            .gap_3()
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).prefix(if busy {
                                Spinner::new().into_any_element()
                            } else {
                                Icon::new(IconName::Search).size_4().into_any_element()
                            })),
                    )
                    .child(apart(
                        "sources",
                        choices(
                            sources.iter().position(|source| *source == self.source),
                            sources.into_iter().map(|source| {
                                let (logo, name) = match source {
                                    MediaSource::Anilist => (Logo::AniList, "AniList"),
                                    MediaSource::Mal => (Logo::MyAnimeList, "MyAnimeList"),
                                };
                                logo_choice(source.as_str(), logo, name, source == self.source)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.source != source {
                                            // What is shown is of the other source.
                                            this.source = source;
                                            this.results = Results::Loading;
                                            this.run(cx);
                                        }
                                    }))
                            }),
                        ),
                    )),
            )
            .when(self.link.is_none(), |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        .gap_3()
                        .child(
                            div()
                                .text_step(theme::CAPTION)
                                .text_color(color(theme::MUTED))
                                .child("Entra como"),
                        )
                        .child(apart(
                            "shelves",
                            choices(
                                shelves.iter().position(|goal| *goal == current),
                                shelves.into_iter().map(|goal| {
                                    choice(goal.id(), goal.label(), goal == current).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.goal = goal;
                                            cx.notify();
                                        }),
                                    )
                                }),
                            ),
                        )),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.results(cx)),
            )
    }
}
