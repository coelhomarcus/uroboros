//! The search in the sites that describe what the catalogue holds, used to add one and to fix what is
//! known of one. It is written once over [`Finds`], so that the games ([`Games`]) and the anime, the
//! manga and the comics ([`super::media_search`]) are found the same way.

use crate::widgets::Button;
use std::{rc::Rc, time::Duration};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, h_flex,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{Provider, SearchResult};

use crate::{
    api::{Api, ApiError, ApiResult},
    format,
    logos::Logo,
    state::{AppState, flatten},
    theme::{self, TypeScale as _, color},
    widgets::{
        Glassy as _, Shape, artwork, block_title, choices, empty_state, logo_choice, placeholder,
        tag,
    },
};

/// Pause in the typing that starts a search.
const TYPING_PAUSE: Duration = Duration::from_millis(450);

/// What a search looks for, and where.
pub trait Finds: 'static {
    type Source: Copy + PartialEq + Send + 'static;
    type Found: Clone + Send + 'static;

    /// Every site it can look in, in the order they are offered.
    const SOURCES: &'static [Self::Source];
    /// Of the covers.
    const SHAPE: Shape;

    /// The site it starts on.
    fn usual(state: &AppState) -> Self::Source;
    /// The name of a site, and its logo when it has one here.
    fn site(source: Self::Source) -> (Logo, &'static str);
    fn search(
        api: Api,
        source: Self::Source,
        query: String,
    ) -> impl Future<Output = ApiResult<Vec<Self::Found>>> + Send;
    /// Why what was typed cannot be looked for yet: what to do, and the reason.
    fn refuses(_: Self::Source, _: &str) -> Option<(&'static str, &'static str)> {
        None
    }
    /// Under the question asked while nothing is typed.
    fn about(source: Self::Source) -> String;
    /// What to try when nothing was found.
    fn try_instead() -> &'static str;
    /// What the site needs, when it was not set up.
    fn missing_key(source: Self::Source) -> String;
    /// Over the results, when there is something to know of them.
    fn caveat(_: Self::Source, _: &[Self::Found]) -> Option<&'static str> {
        None
    }
    fn line(found: &Self::Found) -> Line;
    /// The one of the catalogue it already is.
    fn known(found: &Self::Found, state: &AppState) -> Option<i64>;
}

/// What a result shows.
pub struct Line {
    pub title: String,
    pub other_title: Option<String>,
    pub details: String,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub cover_url: Option<String>,
    pub cover_explicit: bool,
}

/// The games.
pub struct Games;

impl Finds for Games {
    type Source = Provider;
    type Found = SearchResult;

    const SOURCES: &'static [Provider] = &[Provider::Igdb, Provider::Vndb, Provider::Steam];
    const SHAPE: Shape = Shape::Portrait;

    fn usual(state: &AppState) -> Provider {
        match state.integrations.igdb {
            true => Provider::Igdb,
            false => Provider::Steam,
        }
    }

    fn site(provider: Provider) -> (Logo, &'static str) {
        let logo = match provider {
            Provider::Igdb => Logo::Igdb,
            Provider::Vndb => Logo::Vndb,
            Provider::Steam => Logo::Steam,
        };
        (logo, format::provider(provider))
    }

    async fn search(api: Api, provider: Provider, query: String) -> ApiResult<Vec<SearchResult>> {
        api.search(provider, query).await
    }

    fn about(_: Provider) -> String {
        "IGDB cobre quase tudo, VNDB é melhor para visual novels e Steam para PC.".into()
    }

    fn try_instead() -> &'static str {
        "Tente o título original ou outro provedor."
    }

    fn missing_key(provider: Provider) -> String {
        format!(
            "Falta a chave da {} em Configurações > Integrações, onde está como obter.",
            format::provider(provider)
        )
    }

    fn line(found: &SearchResult) -> Line {
        let details: Vec<String> = (found.release_date.map(format::date).into_iter())
            .chain(found.developer.clone())
            .collect();
        Line {
            title: found.title.clone(),
            other_title: None,
            details: details.join(", "),
            summary: found.summary.clone(),
            tags: found.platforms.clone(),
            cover_url: found.cover_url.clone(),
            cover_explicit: found.cover_explicit,
        }
    }

    fn known(found: &SearchResult, state: &AppState) -> Option<i64> {
        known_game(found, state)
    }
}

type OnPick<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
/// The rows of those of the catalogue called what was typed, or that a site found.
type OnMine = Rc<dyn Fn(&str, &[i64], &mut App) -> Vec<AnyElement>>;
type OnKnown = Rc<dyn Fn(i64, &mut Window, &mut App)>;

/// A button beside each result.
struct Pick<T> {
    label: &'static str,
    run: OnPick<T>,
}

pub struct SearchPanel<F: Finds = Games> {
    input: Entity<InputState>,
    /// `None` until the user picks one; see [`Self::source`].
    source: Option<F::Source>,
    results: Results<F>,
    revision: u64,
    pick: Pick<F::Found>,
    /// Takes the place of the pick in a result that is already in the catalogue.
    known: Option<(&'static str, OnKnown)>,
    /// Shown over the results, which then leave them out.
    mine: Option<OnMine>,
    /// The one of the catalogue the search is for, which may be picked again.
    of: Option<i64>,
    /// Asked while nothing is typed.
    question: SharedString,
    /// Replacing the task cancels the previous search.
    search: Option<Task<()>>,
    _input_changed: Subscription,
}

enum Results<F: Finds> {
    Idle,
    /// What to do, and the reason.
    Refused(&'static str, &'static str),
    Loading,
    /// With the site asked, which may not be the one that answered.
    Ready(F::Source, Vec<F::Found>),
    Failed(ApiError),
}

impl<F: Finds> SearchPanel<F> {
    pub fn new(
        input: Entity<InputState>,
        pick_label: &'static str,
        on_pick: impl Fn(&F::Found, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self {
            _input_changed: cx.subscribe(&input, |this, _, event, cx| match event {
                InputEvent::PressEnter { .. } => this.run(cx),
                InputEvent::Change => this.run_after_pause(cx),
                _ => {}
            }),
            input,
            source: None,
            results: Results::Idle,
            revision: 0,
            pick: Pick {
                label: pick_label,
                run: Rc::new(on_pick),
            },
            known: None,
            mine: None,
            of: None,
            question: "O que você procura?".into(),
            search: None,
        };
        panel.run(cx);
        panel
    }

    pub fn asking(mut self, question: impl Into<SharedString>) -> Self {
        self.question = question.into();
        self
    }

    /// What to do with a result the catalogue already has, instead of offering it as new.
    pub fn when_known(
        mut self,
        label: &'static str,
        on_known: impl Fn(i64, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.known = Some((label, Rc::new(on_known)));
        self
    }

    /// Looks in the catalogue too, and shows what is there first.
    pub fn with_mine(
        mut self,
        mine: impl Fn(&str, &[i64], &mut App) -> Vec<AnyElement> + 'static,
    ) -> Self {
        self.mine = Some(Rc::new(mine));
        self
    }

    /// The search is for what describes the one `id` of the catalogue.
    pub fn of(mut self, id: i64) -> Self {
        self.of = Some(id);
        self
    }

    /// The integrations are only known after the first load, so the default is not stored.
    fn source(&self, cx: &App) -> F::Source {
        self.source.unwrap_or_else(|| F::usual(AppState::get(cx)))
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

    /// Searches for what the input holds now.
    pub fn run(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.results = Results::Idle;
            self.search = None;
            return cx.notify();
        }
        let source = self.source(cx);
        if let Some((what, why)) = F::refuses(source, &query) {
            self.results = Results::Refused(what, why);
            self.search = None;
            return cx.notify();
        }
        let Some(api) = AppState::get(cx).api() else {
            return;
        };
        let request = api.spawn(move |api| F::search(api, source, query));
        if !matches!(&self.results, Results::Ready(_, found) if !found.is_empty()) {
            self.results = Results::Loading;
        }
        self.search = Some(cx.spawn(async move |this, cx| {
            let result = flatten(request.await);
            this.update(cx, |this, cx| {
                this.search = None;
                this.revision += 1;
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

    /// Those of the catalogue, over what the sites answer. While they are there the rest is told in a
    /// line, not in the middle of the dialog.
    fn results(&self, cx: &mut Context<Self>) -> AnyElement {
        let found: Vec<F::Found> = match &self.results {
            Results::Ready(_, found) => found.clone(),
            _ => vec![],
        };
        let known: Vec<i64> = (found.iter())
            .filter_map(|found| F::known(found, AppState::get(cx)))
            .collect();
        let query = self.input.read(cx).value().trim().to_owned();
        let mine = (self.mine.clone())
            .map(|mine| mine(&query, &known, cx))
            .unwrap_or_default();
        if mine.is_empty() {
            return self.answers(cx);
        }
        let title = |text: &'static str| block_title(text).flex_none().pb_1();
        let told = |text: String| {
            div()
                .py_2()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child(text)
                .into_any_element()
        };
        let others: Vec<AnyElement> = match &self.results {
            Results::Idle => vec![],
            Results::Refused(what, why) => vec![told(format!("{what}. {why}"))],
            Results::Failed(ApiError::NotConfigured(_)) => {
                vec![told(F::missing_key(self.source(cx)))]
            }
            Results::Failed(error) => vec![told(format!("A busca não funcionou: {error}"))],
            Results::Loading => (0..WAITING_ROWS)
                .map(|index| waiting_row(index, F::SHAPE).into_any_element())
                .collect(),
            Results::Ready(asked, _) => {
                let rows: Vec<AnyElement> = (found.iter().enumerate())
                    .filter(|(_, found)| F::known(found, AppState::get(cx)).is_none())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|(index, found)| self.row(index, found, cx))
                    .collect();
                match rows.is_empty() {
                    true => vec![told(format!("Nada além disso. {}", F::try_instead()))],
                    false => (F::caveat(*asked, &found).map(|text| told(text.into())))
                        .into_iter()
                        .chain(rows)
                        .collect(),
                }
            }
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .pr(theme::SCROLL_GUTTER)
            .child(title("No seu catálogo"))
            .child(v_flex().flex_none().children(mine))
            .when(!others.is_empty(), |this| {
                this.child(title("Para adicionar").pt_4()).children(others)
            })
            .into_any_element()
    }

    /// What the sites answer, where the catalogue has nothing to show.
    fn answers(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.results {
            Results::Idle => empty_state(
                IconName::Search,
                self.question.clone(),
                F::about(self.source(cx)),
            )
            .into_any_element(),
            Results::Refused(what, why) => {
                empty_state(IconName::Search, *what, *why).into_any_element()
            }
            // Results as they will come, at their size, so that nothing moves when they do.
            Results::Loading => v_flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .pr(theme::SCROLL_GUTTER)
                .children((0..WAITING_ROWS).map(|index| waiting_row(index, F::SHAPE)))
                .into_any_element(),
            Results::Failed(error) => {
                let text = match error {
                    ApiError::NotConfigured(_) => F::missing_key(self.source(cx)),
                    other => other.to_string(),
                };
                empty_state(IconName::TriangleAlert, "A busca não funcionou", text)
                    .into_any_element()
            }
            Results::Ready(_, found) if found.is_empty() => {
                empty_state(IconName::SearchX, "Nenhum resultado", F::try_instead())
                    .into_any_element()
            }
            Results::Ready(asked, found) => {
                let caveat = F::caveat(*asked, found).map(|text| {
                    div()
                        .flex_none()
                        .pb_2()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(text)
                });
                let rows: Vec<AnyElement> = (found.clone().iter().enumerate())
                    .map(|(index, found)| self.row(index, found, cx))
                    .collect();
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .children(caveat)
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

    /// The button of a result: what to do with it or, when the catalogue has it, with that one.
    fn action(&self, index: usize, result: &F::Found, cx: &App) -> Button {
        let known = (self.known.as_ref()).and_then(|(label, run)| {
            let id = F::known(result, AppState::get(cx)).filter(|id| Some(*id) != self.of)?;
            Some((*label, run.clone(), id))
        });
        if let Some((label, run, id)) = known {
            return Button::new(("known", index))
                .glassy()
                .label(label)
                .on_click(move |_, window, cx| run(id, window, cx));
        }
        let run = self.pick.run.clone();
        let result = result.clone();
        let id = ElementId::NamedInteger(self.pick.label.into(), index as u64);
        Button::new(id)
            .glassy()
            .label(self.pick.label)
            .on_click(move |_, window, cx| run(&result, window, cx))
    }

    fn row(&self, index: usize, found: &F::Found, cx: &mut App) -> AnyElement {
        let action = (self.action(index, found, cx)).disabled(self.search.is_some());
        let result = F::line(found);
        let muted = || {
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
        };
        h_flex()
            .id(("search-result", index))
            .flex_none()
            .items_start()
            .gap_4()
            .py_4()
            .pr_3()
            .border_b_1()
            .border_color(color(theme::BORDER))
            .child(artwork(
                &result.title,
                result.cover_url.as_deref(),
                result.cover_explicit,
                F::SHAPE,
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
                    .children(
                        result
                            .other_title
                            .map(|title| muted().truncate().child(title)),
                    )
                    .child(muted().child(result.details))
                    .children(result.summary.map(|summary| {
                        muted()
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(summary.replace(['\r', '\n'], " "))
                    }))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .children(result.tags.into_iter().take(8).map(tag)),
                    ),
            )
            .child(h_flex().flex_none().child(action))
            .into_any_element()
    }
}

/// Results shown while a search runs.
const WAITING_ROWS: usize = 4;
const COVER: Pixels = px(76.);

/// A result that has not come yet: its cover, title, details, summary and systems as blocks.
fn waiting_row(index: usize, shape: Shape) -> Div {
    let line = |width: Pixels, height: Pixels| placeholder().w(width).h(height);
    // Not all alike, or they read as a pattern rather than as text.
    let title = [px(220.), px(300.), px(180.), px(260.)][index % 4];
    h_flex()
        .flex_none()
        .items_start()
        .gap_4()
        .py_4()
        .pr_3()
        .border_b_1()
        .border_color(color(theme::BORDER))
        .child(placeholder().flex_none().w(COVER).h(shape.height(COVER)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(line(title, theme::BODY.line - px(4.)))
                .child(line(px(140.), theme::CAPTION.line - px(4.)))
                .child(placeholder().w_full().h(theme::CAPTION.line - px(4.)))
                .child(line(px(320.), theme::CAPTION.line - px(4.)))
                .child(
                    h_flex()
                        .gap_1()
                        .children([px(44.), px(56.), px(38.)].map(|w| line(w, px(16.)))),
                ),
        )
}

impl<F: Finds> Render for SearchPanel<F> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.source(cx);
        let busy = self.search.is_some();
        let (_, t) =
            crate::motion::changed("results", self.revision, crate::motion::NORMAL, window, cx);
        let dim = crate::motion::value(
            "pending",
            if busy { 0.64 } else { 1. },
            crate::motion::FAST,
            window,
            cx,
        );
        v_flex()
            .size_full()
            .min_h_0()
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
                    // One site alone is no choice: what is under the question names it.
                    .when(F::SOURCES.len() > 1, |this| {
                        this.child(choices(
                            F::SOURCES.iter().position(|source| *source == current),
                            F::SOURCES.iter().map(|&source| {
                                let (logo, name) = F::site(source);
                                let is_current = source == current;
                                logo_choice(name, logo, name, is_current).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.source = Some(source);
                                        this.run(cx);
                                    },
                                ))
                            }),
                        ))
                    }),
            )
            .child(
                v_flex()
                    .min_h_0()
                    .flex_1()
                    .opacity(dim * (0.55 + 0.45 * t))
                    .relative()
                    .top(crate::motion::distance(cx, 4.) * (1. - t))
                    .child(self.results(cx)),
            )
    }
}

fn known_game(result: &SearchResult, state: &AppState) -> Option<i64> {
    state
        .library
        .games
        .iter()
        .find(|game| match result.provider {
            Provider::Igdb => {
                game.data.igdb_id.map(|id| id.to_string()).as_ref() == Some(&result.external_id)
            }
            Provider::Vndb => game.data.vndb_id.as_ref() == Some(&result.external_id),
            Provider::Steam => {
                game.data.steam_app_id.map(|id| id.to_string()).as_ref()
                    == Some(&result.external_id)
            }
        })
        .map(|game| game.id)
}
