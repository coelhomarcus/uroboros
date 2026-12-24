//! Dialog to add an anime or a manga: found on AniList or MyAnimeList, which fill everything in, or
//! by its name alone. The shelf it goes to is chosen above the results, so one click on a result adds
//! it. The same search links one of the catalogue to one of them.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, WindowExt as _, h_flex,
    input::{Input as InputField, InputEvent, InputState},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaSource;

use super::media::{self, Input as _, Media, stand};
use crate::{
    api::ApiError,
    logos::Logo,
    nav::MediaShelf,
    state::{AppState, flatten, save_media, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{add_game::type_it_footer, game_form::text_input, watch_form::WatchForm},
    widgets::{
        Button, Glassy as _, Shape, choice, choices, dialog_body_height, dialog_title, empty_state,
        logo_choice, open_dialog, placeholder, poster, tag,
    },
};

/// Pause in the typing that starts a search.
const TYPING_PAUSE: Duration = Duration::from_millis(450);
const COVER: Pixels = px(76.);
/// Results shown while a search runs.
const WAITING_ROWS: usize = 4;

pub struct AddMedia<M: Media> {
    input: Entity<InputState>,
    /// Where what is added goes.
    goal: MediaShelf,
    /// Where the search looks.
    source: MediaSource,
    results: Results<M::Input>,
    /// The search running, which a new one replaces.
    search: Option<Task<()>>,
    /// The result being added, by its place in the list, whose button waits.
    adding: Option<usize>,
    /// Something is being added: another click would add it twice.
    busy: bool,
    /// The one of the catalogue a result is linked to, in place of adding one.
    link: Option<i64>,
    _input_changed: Subscription,
}

/// Where one can be added to, in the order of the shelves: one of them, or straight among those seen
/// to their end, with the record of it.
const GOALS: [MediaShelf; 5] = [
    MediaShelf::Current,
    MediaShelf::Done,
    MediaShelf::Planning,
    MediaShelf::Paused,
    MediaShelf::Dropped,
];

enum Results<I> {
    Idle,
    /// MyAnimeList refuses a search of fewer than three letters.
    TooShort,
    Loading,
    /// With the source asked, which is not that of the results when AniList failed.
    Ready(MediaSource, Vec<(MediaSource, I)>),
    Failed(ApiError),
}

impl<M: Media> AddMedia<M> {
    /// To the shelf in sight, else to those meant for later.
    pub fn open(shelf: Option<MediaShelf>, window: &mut Window, cx: &mut App) {
        let goal = shelf.filter(|shelf| GOALS.contains(shelf));
        Self::show(goal.unwrap_or(MediaShelf::Planning), None, window, cx);
    }

    /// Finds the one `id` of the catalogue on AniList or MyAnimeList, to take what describes it from
    /// there: one added by its name alone, or linked to the wrong one.
    pub fn open_link(id: i64, window: &mut Window, cx: &mut App) {
        Self::show(MediaShelf::Planning, Some(id), window, cx);
    }

    fn show(goal: MediaShelf, link: Option<i64>, window: &mut Window, cx: &mut App) {
        let linked = link
            .and_then(|id| M::find(AppState::get(cx), id))
            .map(|work| work.data().fields().title.clone());
        let input = text_input(
            linked.as_deref().unwrap_or_default(),
            M::TEXT.name_it,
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
                    .title(dialog_title(
                        format!("Adicionar {}", M::GROUP.names().0),
                        None,
                    ))
                    .footer(type_it_footer(
                        M::GROUP.names().0,
                        "Adicionar só o nome",
                        move |window, cx| {
                            typed.update(cx, |this, cx| this.add_typed(window, cx));
                        },
                    )),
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
        let request = api.spawn(move |api| M::search(api, source, query));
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
        found: M::Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.adding = Some(index);
        cx.notify();
        self.add(found, window, cx);
    }

    /// Takes what describes `found` for the one being linked. Where the user stands with it, and
    /// what they wrote, stays.
    fn link_found(
        &mut self,
        index: usize,
        source: MediaSource,
        mut found: M::Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.link.filter(|_| !self.busy) else {
            return;
        };
        let Some(mine) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
            return;
        };
        self.adding = Some(index);
        self.busy = true;
        cx.notify();
        let total = M::total(&found);
        found.keep(&mine, total);
        let message = match source {
            MediaSource::Anilist => "Vinculado ao AniList",
            MediaSource::Mal => "Vinculado ao MyAnimeList",
        };
        let this = cx.entity().downgrade();
        save_media(
            M::KIND,
            id,
            window,
            cx,
            move |api| M::update(api, id, found),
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
                    AppState::global(cx)
                        .update(cx, |state, cx| state.apply(vec![linked.into()], cx));
                }
            },
        );
    }

    fn add_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.input.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return toast::warning(
                format!("Escreva o nome do {} primeiro.", M::GROUP.names().0),
                window,
                cx,
            );
        }
        let mut input = M::Input::default();
        *input.fields_mut().title = title;
        self.add(input, window, cx);
    }

    fn add(&mut self, mut input: M::Input, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        // Added with the record of it, which its own form asks for: nothing is added until then.
        if self.goal == MediaShelf::Done {
            self.adding = None;
            self.busy = false;
            window.close_dialog(cx);
            return WatchForm::<M>::open_to_add(input, window, cx);
        }
        input.put_on(self.goal);
        if self.goal == MediaShelf::Current {
            input.begin(chrono::Local::now().date_naive());
        }
        let this = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| M::create(api, input),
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
                let fields = added.data().fields();
                let added_to = format!("{} adicionado", M::TEXT.name);
                let message = toast::Message::about(fields.title.clone(), added_to)
                    .covers([media::toast_cover(&fields)]);
                toast::success(message, window, cx);
                let id = added.id();
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![added.into()], cx));
                AppState::navigate(M::page(id), cx);
            },
        );
    }

    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.results {
            Results::Idle => empty_state(
                IconName::Search,
                format!("Que {} entra no catálogo?", M::GROUP.names().0),
                format!("A busca é no {}. {}", source_name(self.source).1, M::TEXT.finds),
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
                let answered = found.first().map(|(source, _)| *source);
                let fallback = (answered != Some(*asked)).then(|| {
                    div()
                        .flex_none()
                        .pb_2()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child("O AniList não respondeu agora. Estes resultados são do MyAnimeList.")
                });
                let rows: Vec<AnyElement> = (found.clone().into_iter().enumerate())
                    .map(|(index, (source, result))| self.row(index, source, result, cx))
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

    fn row(
        &self,
        index: usize,
        source: MediaSource,
        result: M::Input,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let data = result.fields();
        let known = (M::all(&AppState::get(cx).library).iter())
            .find(|work| {
                let other = work.data().fields();
                (data.anilist_id.is_some() && other.anilist_id == data.anilist_id)
                    || (data.mal_id.is_some() && other.mal_id == data.mal_id)
            })
            .map(Media::id);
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
                        this.link_found(index, source, found.clone(), window, cx);
                    }))
            }
            (Some(id), _) => Button::new(("known", index))
                .glassy()
                .label("Já está no catálogo")
                .on_click(move |_, window, cx| media::open_known::<M>(id, window, cx)),
            (None, None) => {
                let found = result.clone();
                Button::new(("add", index))
                    .glassy()
                    .label("Adicionar")
                    .loading(self.adding == Some(index))
                    .disabled(self.adding.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_found(index, found.clone(), window, cx);
                    }))
            }
        };
        h_flex()
            .id(("result", index))
            .flex_none()
            .items_start()
            .gap_4()
            .py_4()
            .pr_3()
            .border_b_1()
            .border_color(color(theme::BORDER))
            .child(poster(
                data.title,
                data.cover_url.map(String::as_str),
                data.cover_explicit,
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
                                data.title.clone(),
                                &self.input.read(cx).value(),
                            )),
                    )
                    .children(data.other_title().cloned().map(|title| {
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
                            .child(M::details(&result).join(" · ")),
                    )
                    .children(data.summary.map(|summary| {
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
                            .children(data.genres.iter().take(6).cloned().map(tag)),
                    ),
            )
            .child(h_flex().flex_none().child(action))
            .into_any_element()
    }
}

fn source_name(source: MediaSource) -> (Logo, &'static str) {
    match source {
        MediaSource::Anilist => (Logo::AniList, "AniList"),
        MediaSource::Mal => (Logo::MyAnimeList, "MyAnimeList"),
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
                .h(Shape::Poster.height(COVER)),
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

impl<M: Media> Render for AddMedia<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.search.is_some();
        let sources = MediaSource::ALL;
        let current = self.goal;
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
                            .child(InputField::new(&self.input).prefix(if busy {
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
                                let (logo, name) = source_name(source);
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
                                GOALS.iter().position(|goal| *goal == current),
                                GOALS.into_iter().map(|goal| {
                                    let label = stand::<M>(goal).label;
                                    choice(label, label, goal == current).on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.goal = goal;
                                            cx.notify();
                                        },
                                    ))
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
