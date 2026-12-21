//! Dialog to add an anime: found on AniList, which fills everything in, or by its name alone. The
//! shelf it goes to is chosen above the results, so one click on a result adds it.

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
use uroboros_shared::{AnimeInput, AnimeResult, AnimeStatus, MediaSource};

use crate::{
    api::ApiError,
    edit::Edit,
    format,
    nav::Route,
    state::{AppState, flatten, submit},
    theme::{self, TypeScale as _, color},
    toast,
    views::{add_game::type_it_footer, anime, game_form::text_input},
    widgets::{
        Button, Glassy as _, Shape, choice, choices, cover_image, dialog_body_height, dialog_title,
        empty_state, open_dialog, placeholder, tag,
    },
};

/// Pause in the typing that starts a search.
const TYPING_PAUSE: Duration = Duration::from_millis(450);
const COVER: Pixels = px(76.);
/// Results shown while a search runs.
const WAITING_ROWS: usize = 4;

pub struct AddAnime {
    input: Entity<InputState>,
    /// Where what is added goes.
    status: AnimeStatus,
    /// Where the search looks.
    source: MediaSource,
    results: Results,
    /// The search running, which a new one replaces.
    search: Option<Task<()>>,
    /// The result being added, by its place in the list, whose button waits.
    adding: Option<usize>,
    _input_changed: Subscription,
}

enum Results {
    Idle,
    Loading,
    Ready(Vec<AnimeResult>),
    Failed(ApiError),
}

impl AddAnime {
    /// To the shelf of `status`, else to those meant to be watched.
    pub fn open(status: Option<AnimeStatus>, window: &mut Window, cx: &mut App) {
        let input = text_input("", "Nome do anime", window, cx);
        let focus = input.clone();
        let view = cx.new(|cx| Self {
            _input_changed: cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
                match event {
                    InputEvent::PressEnter { .. } => this.run(cx),
                    InputEvent::Change => this.run_after_pause(cx),
                    _ => {}
                }
            }),
            input,
            status: status.unwrap_or(AnimeStatus::Planning),
            results: Results::Idle,
            source: MediaSource::Anilist,
            search: None,
            adding: None,
        });
        open_dialog(window, cx, move |dialog, _, _| {
            let typed = view.clone();
            dialog
                .title(dialog_title("Adicionar anime", None))
                .w(theme::DIALOG_MD)
                .footer(type_it_footer("Adicionar só o nome", move |window, cx| {
                    typed.update(cx, |this, cx| this.add_typed(window, cx));
                }))
                .child(view.clone())
        });
        window.defer(cx, move |window, cx| {
            focus.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    fn run_after_pause(&mut self, cx: &mut Context<Self>) {
        if self.input.read(cx).value().trim().is_empty() {
            return self.run(cx);
        }
        if !matches!(&self.results, Results::Ready(found) if !found.is_empty()) {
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
        let Some(api) = AppState::get(cx).api() else {
            return;
        };
        let source = self.source;
        let request = api.spawn(move |api| api.search_anime(source, query));
        if !matches!(&self.results, Results::Ready(found) if !found.is_empty()) {
            self.results = Results::Loading;
        }
        self.search = Some(cx.spawn(async move |this, cx| {
            let result = flatten(request.await);
            this.update(cx, |this, cx| {
                this.search = None;
                this.results = match result {
                    Ok(found) => Results::Ready(found),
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
        found: &AnimeResult,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut input = found.input();
        self.adding = Some(index);
        cx.notify();
        self.add(&mut input, window, cx);
    }

    fn add_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.input.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return toast::warning("Escreva o nome do anime primeiro.", window, cx);
        }
        let mut input = AnimeInput {
            title,
            ..AnimeInput::default()
        };
        self.add(&mut input, window, cx);
    }

    fn add(&mut self, input: &mut AnimeInput, window: &mut Window, cx: &mut Context<Self>) {
        input.status = Some(self.status);
        if self.status == AnimeStatus::Watching {
            input.started_on = Some(chrono::Local::now().date_naive());
        }
        let input = input.clone();
        let this = cx.entity().downgrade();
        submit(
            window,
            cx,
            move |api| async move { api.create_anime(input).await },
            move |result, window, cx| {
                this.update(cx, |this, cx| {
                    this.adding = None;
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
                AppState::navigate(Route::AnimePage(id), cx);
            },
        );
    }

    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.results {
            Results::Idle => empty_state(
                IconName::Search,
                "Que anime entra no catálogo?",
                "A busca é no AniList. Cada temporada e cada filme é um anime à parte.",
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
            Results::Ready(found) if found.is_empty() => empty_state(
                IconName::SearchX,
                "Nenhum resultado",
                "Tente o título em japonês romanizado, ou em inglês.",
            )
            .into_any_element(),
            Results::Ready(found) => {
                // AniList did not answer, so MyAnimeList did: the user should know.
                let answered = found.first().map(|result| result.source);
                let fallback = (answered != Some(self.source)).then(|| {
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

    fn row(&self, index: usize, result: AnimeResult, cx: &mut Context<Self>) -> AnyElement {
        let known = (AppState::get(cx).library.anime.iter())
            .find(|anime| {
                let data = &anime.data;
                (result.anilist_id.is_some() && data.anilist_id == result.anilist_id)
                    || (result.mal_id.is_some() && data.mal_id == result.mal_id)
            })
            .map(|anime| anime.id);
        let details: Vec<String> = [
            result.format.map(|f| format::anime_format(f).to_owned()),
            result
                .season
                .map(|season| format::anime_season(season, result.season_year)),
            result
                .episodes
                .map(|n| format::count(n as usize, "episódio", "episódios")),
            result.studio.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let action = match known {
            Some(id) => Button::new(("known-anime", index))
                .glassy()
                .label("Já está no catálogo")
                .on_click(move |_, window, cx| anime::open_known(id, window, cx)),
            None => {
                let found = result.clone();
                Button::new(("add-anime", index))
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
            .id(("anime-result", index))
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

impl Render for AddAnime {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.search.is_some();
        let sources = MediaSource::ALL;
        let current = self.status;
        let shelves = AnimeStatus::ALL;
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
                    .child(choices(
                        sources.iter().position(|source| *source == self.source),
                        sources.into_iter().map(|source| {
                            let name = match source {
                                MediaSource::Anilist => "AniList",
                                MediaSource::Mal => "MyAnimeList",
                            };
                            choice(source.as_str(), name, source == self.source).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.source = source;
                                    this.run(cx);
                                }),
                            )
                        }),
                    )),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_3()
                    .child(
                        div()
                            .text_step(theme::CAPTION)
                            .text_color(color(theme::MUTED))
                            .child("Entra como"),
                    )
                    .child(choices(
                        shelves.iter().position(|status| *status == current),
                        shelves.into_iter().map(|status| {
                            choice(
                                status.as_str(),
                                format::anime_status(status),
                                status == current,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.status = status;
                                    cx.notify();
                                },
                            ))
                        }),
                    )),
            )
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
