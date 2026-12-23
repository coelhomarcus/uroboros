//! Preferences, integrations, hidden games and backups, one tab each.
use appearance::ThemeSelect;
use appearance::appearance;
use appearance::theme_select;
use backups::{automatic_backups, written};
use general::{diagnostics, updates};
use integrations::Group;
use integrations::INTEGRATIONS;

mod appearance;
mod backups;
mod cache;
mod catalogue;
mod drive;
mod duplicates;
mod general;
mod hidden;
mod integrations;

use std::path::PathBuf;

use anyhow::Result;
use gpui_kit::component::{
    h_flex,
    input::{InputEvent, InputState},
    scroll::ScrollableElement as _,
    select::SelectEvent,
    v_flex,
};
use gpui_kit::{prelude::*, *};

use crate::{
    api::runtime,
    config::{self},
    state::{AppState, SettingsTab, notify_error},
    theme::{self, TypeScale as _, color},
    views::{game_form::text_input, profile_settings::ProfileSettings, tiles::PAGE_PADDING},
    widgets::{glass, page_header, section_title},
};

pub struct SettingsView {
    /// Every field of the integrations, by the name of its variable in `.env` files.
    providers: Vec<(&'static str, Entity<InputState>)>,
    /// Enter in any of them saves them all, as the button does.
    _providers_entered: Vec<Subscription>,
    /// The integration whose fields are open, by its place in `INTEGRATIONS`.
    open_integration: Option<usize>,
    steam_country: String,
    saving_providers: bool,
    clearing_cache: Option<crate::images::Cache>,
    cache_revision: usize,
    backing_up: bool,
    restoring: bool,
    /// The client of the user on Google Cloud, which signs them in to their Drive.
    drive_id: Entity<InputState>,
    drive_secret: Entity<InputState>,
    /// The button to connect waits for something typed, and Enter does as it does.
    _drive_typed: [Subscription; 2],
    /// Finds account games to hide.
    hide_search: Entity<InputState>,
    _hide_search_changed: Subscription,
    themes: Entity<ThemeSelect>,
    _theme_chosen: Subscription,
    profile: Entity<ProfileSettings>,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hide_search = text_input("", "Buscar um jogo das contas", window, cx);
        let themes = theme_select(window, cx);
        let providers: Vec<(&'static str, Entity<InputState>)> = INTEGRATIONS
            .iter()
            .flat_map(|integration| integration.fields)
            .map(|field| {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .masked(field.secret)
                        .placeholder(field.placeholder)
                });
                (field.name, input)
            })
            .collect();
        let providers_entered = (providers.iter())
            .map(|(name, input)| {
                let from = (INTEGRATIONS.iter())
                    .position(|item| item.fields.iter().any(|field| field.name == *name));
                cx.subscribe_in(input, window, move |this, _, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.save_providers(from, window, cx);
                    }
                })
            })
            .collect();
        let drive_id = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Termina em .apps.googleusercontent.com")
        });
        let drive_secret = cx.new(|cx| InputState::new(window, cx).masked(true));
        let drive_typed = [&drive_id, &drive_secret].map(|input| {
            cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.connect_drive(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
        });
        // Credential Manager is read off the main thread, and the fields filled when it answers.
        let stored = runtime().spawn_blocking(config::load_providers);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(mut settings) = stored.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.steam_country = std::mem::take(&mut settings.steam.country);
                cx.notify();
                for (name, value) in settings.fields_mut() {
                    this.fill(name, value, window, cx);
                }
            })
            .ok();
        })
        .detach();
        let stored = runtime().spawn_blocking(crate::drive::Keys::load);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(keys) = stored.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                for (input, value) in [
                    (&this.drive_id, keys.client_id),
                    (&this.drive_secret, keys.client_secret),
                ] {
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
            })
            .ok();
        })
        .detach();
        Self {
            providers,
            _providers_entered: providers_entered,
            open_integration: None,
            steam_country: String::new(),
            saving_providers: false,
            clearing_cache: None,
            cache_revision: 0,
            backing_up: false,
            restoring: false,
            drive_id,
            drive_secret,
            _drive_typed: drive_typed,
            _hide_search_changed: cx.subscribe(&hide_search, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            hide_search,
            _theme_chosen: cx.subscribe_in(&themes, window, |_, _, event, window, cx| {
                let SelectEvent::Confirm(Some(scheme)) = event else {
                    return;
                };
                let scheme = *scheme;
                configure(window, cx, |config| config.theme = scheme);
                // The theme is chosen with a click on its line of the list, or with the keys while
                // the pointer is still near it.
                let origin = window.mouse_position();
                theme::transition(scheme, origin, window, cx);
            }),
            themes,
            profile: cx.new(|cx| ProfileSettings::new(window, cx)),
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = AppState::get(cx);
        let tab = state.settings_tab;
        let (title, subtitle) = match tab {
            SettingsTab::Profile => ("Perfil", "Seu nome, sua foto e as contas conectadas"),
            SettingsTab::General => ("Geral", "Como o aplicativo se comporta"),
            SettingsTab::Catalogue => (
                "Catálogo",
                "O que falta aos seus jogos, e a busca para completar tudo de uma vez",
            ),
            SettingsTab::Appearance => ("Aparência", "As cores e o que a barra do topo mostra"),
            SettingsTab::Integrations => ("Integrações", "As chaves e as contas de cada serviço"),
            SettingsTab::Hidden => (
                "Ocultos das contas",
                "Jogos que você tirou das contas, como se não os tivesse",
            ),
            SettingsTab::Backup => (
                "Backup",
                "Uma cópia de tudo, como voltar a ela, e a lista dos seus jogos",
            ),
        };
        let subtitle: SharedString = match tab {
            SettingsTab::Integrations => {
                format!("{subtitle} · {}", integrations::summary(cx)).into()
            }
            _ => subtitle.into(),
        };
        let header = page_header(title, subtitle).when(tab == SettingsTab::Integrations, |this| {
            this.child(integrations::test_all(cx))
        });
        let (_, t) = crate::motion::changed("panel", tab, crate::motion::NORMAL, window, cx);
        let parts: Vec<AnyElement> = match tab {
            SettingsTab::Profile => vec![self.profile.clone().into_any_element()],
            SettingsTab::General => vec![
                updates(cx).into_any_element(),
                self.covers(cx).into_any_element(),
                self.image_cache(window, cx).into_any_element(),
                diagnostics().into_any_element(),
            ],
            SettingsTab::Catalogue => vec![
                catalogue::catalogue(window, cx).into_any_element(),
                duplicates::duplicates(cx).into_any_element(),
                catalogue::media_covers(window, cx).into_any_element(),
            ],
            SettingsTab::Appearance => appearance(&self.themes, cx)
                .map(IntoElement::into_any_element)
                .into(),
            SettingsTab::Integrations => {
                [Group::Accounts, Group::Metadata, Group::Media, Group::Boxes]
                    .map(|group| self.integration_group(group, window, cx).into_any_element())
                    .into()
            }
            SettingsTab::Hidden => self
                .hidden_games(cx)
                .map(IntoElement::into_any_element)
                .into(),
            SettingsTab::Backup => vec![
                self.backup(cx).into_any_element(),
                self.google_drive(cx).into_any_element(),
                written(cx).into_any_element(),
                automatic_backups().into_any_element(),
            ],
        };
        v_flex()
            .size_full()
            .overflow_y_scrollbar()
            // Each tab starts at its top, wherever the last one was left.
            .id(("settings", tab as usize))
            .relative()
            .opacity(t)
            .top(crate::motion::distance(cx, 6.) * (1. - t))
            .child(centered(
                v_flex()
                    .pt_6()
                    .pb_10()
                    .gap_7()
                    .child(header)
                    .child(v_flex().gap_8().children(parts)),
            ))
    }
}

/// Changes the settings kept on this computer and saves them.
fn configure(window: &mut Window, cx: &mut App, change: impl FnOnce(&mut config::Config)) {
    let saved = AppState::global(cx).update(cx, |state, cx| {
        change(&mut state.config);
        cx.notify();
        state.config.save()
    });
    if let Err(error) = saved {
        notify_error(format!("Não foi possível salvar: {error}"), window, cx);
    }
}

/// Opens a folder of the app in the Explorer, creating it when it does not exist yet.
fn open_folder(dir: fn() -> Result<PathBuf>, window: &mut Window, cx: &mut App) {
    let created = cx.background_executor().spawn(async move {
        let dir = dir()?;
        std::fs::create_dir_all(&dir)?;
        anyhow::Ok(dir)
    });
    window
        .spawn(cx, async move |cx| {
            let created = created.await;
            cx.update(|window, cx| match created {
                Ok(dir) => cx.open_with_system(&dir),
                Err(error) => {
                    notify_error(
                        format!("Não foi possível abrir a pasta: {error:#}"),
                        window,
                        cx,
                    );
                }
            })
            .ok();
        })
        .detach();
}

/// A column in the middle of the page, which would be too wide for lines of text.
fn centered(content: Div) -> Div {
    h_flex()
        .flex_none()
        .w_full()
        .justify_center()
        .px(PAGE_PADDING)
        .child(content.flex_1().min_w_0().max_w(px(820.)))
}

/// A group of settings, as a page of settings lays them out: its name over a card of glass, its
/// lines one under another, split by hairlines, and what more there is to know under the card.
#[derive(IntoElement)]
pub(crate) struct Section {
    title: SharedString,
    /// Beside the title, quieter: what sums the group up, such as a size.
    aside: Option<AnyElement>,
    about: Option<SharedString>,
    action: Option<AnyElement>,
    lines: Vec<AnyElement>,
    footnote: Option<SharedString>,
}

pub(crate) fn section(title: impl Into<SharedString>) -> Section {
    Section {
        title: title.into(),
        aside: None,
        about: None,
        action: None,
        lines: Vec::new(),
        footnote: None,
    }
}

impl Section {
    pub(crate) fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    pub(crate) fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// What can be done to the whole group, at the end of its title.
    pub(crate) fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    pub(crate) fn footnote(mut self, footnote: impl Into<SharedString>) -> Self {
        self.footnote = Some(footnote.into());
        self
    }

    /// A line of the card.
    pub(crate) fn child(mut self, line: impl IntoElement) -> Self {
        self.lines.push(line.into_any_element());
        self
    }

    pub(crate) fn children(mut self, lines: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.lines
            .extend(lines.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl RenderOnce for Section {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let title = h_flex()
            .gap_2p5()
            .items_baseline()
            .child(section_title(self.title))
            .children(self.aside);
        let heading = h_flex()
            .items_end()
            .justify_between()
            .gap_4()
            .px_1()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(title)
                    .children(self.about.map(muted)),
            )
            .children(self.action);
        let has_lines = !self.lines.is_empty();
        let mut card = glass(v_flex().rounded(theme::RADIUS_XL).overflow_hidden());
        for (index, line) in self.lines.into_iter().enumerate() {
            if index > 0 {
                card = card.child(div().h(theme::HAIRLINE).bg(color(theme::BORDER)));
            }
            card = card.child(line);
        }
        v_flex()
            .flex_none()
            .gap_2p5()
            .child(heading)
            .when(has_lines, |this| this.child(card))
            .children(self.footnote.map(|footnote| muted(footnote).px_1()))
    }
}

/// The padding of every line of a section, so that their text stands in one column.
pub(crate) fn line() -> Div {
    h_flex().px_5().py_3p5().min_h(px(60.))
}

/// A setting: what it is and what it does, with the control that changes it at the end.
pub(crate) fn setting_row(
    title: impl IntoElement,
    description: impl IntoElement,
    control: impl IntoElement,
) -> Div {
    line()
        .justify_between()
        .gap_6()
        .child(setting_text(title, description).flex_1().min_w_0())
        .child(div().flex_none().child(control))
}

/// A line that only says something, such as that a list is empty.
pub(crate) fn setting_note(text: impl Into<SharedString>) -> Div {
    line().child(muted(text.into()))
}

fn setting_text(title: impl IntoElement, description: impl IntoElement) -> Div {
    v_flex()
        .gap_0p5()
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(theme::STRONG))
                .child(title),
        )
        .child(muted(description))
}

fn muted(text: impl IntoElement) -> Div {
    div()
        .text_step(theme::CAPTION)
        .text_color(color(theme::MUTED))
        .child(text)
}
