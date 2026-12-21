//! The integrations tab: the services, one line each in the group of what they bring, which opens
//! to the keys of the one chosen. Every one is optional, so only the line opened shows its fields.

use crate::widgets::Button;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, Icon, h_flex, input::Input, v_flex};
use gpui_kit::{prelude::*, *};
use uroboros_backend::config::ProviderSettings;
use uroboros_shared::IntegrationStatus;

use super::{Section, SettingsView, section};
use crate::{
    api::runtime,
    config::{self},
    format::bytes,
    grow::grow,
    logos::Logo,
    state::{AppState, notify_error},
    theme::{self, TypeScale as _, color},
    toast,
    views::platforms::NPSSO_PAGE,
    widgets::{
        Glassy as _, accent_edge, accent_sheen, block_title, meter, placeholder, sheen, tag,
    },
};

/// The side of the logo at the start of a line.
const TILE: Pixels = px(36.);
/// The room at the end of a line: the arrow of one that opens, the button to the site or a switch.
const END: Pixels = px(36.);
/// Where the text of a line starts, after its padding, its logo and the gap: what opens under a
/// line starts there too.
const INSET: Pixels = px(20. + 36. + 14.);

impl SettingsView {
    pub(super) fn fill(&self, name: &str, value: &str, window: &mut Window, cx: &mut App) {
        if let Some((_, input)) = self.providers.iter().find(|(field, _)| *field == name) {
            let value = value.to_owned();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    /// Keeps every field of the integrations, and has the backend use them from now on.
    pub(super) fn save_providers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving_providers {
            return;
        }
        let mut settings = ProviderSettings::default();
        for (name, input) in &self.providers {
            if let Some(field) = settings.field_mut(name) {
                *field = input.read(cx).value().trim().to_owned();
            }
        }
        settings.steam.country = self.steam_country.clone();
        self.saving_providers = true;
        cx.notify();
        let saving = runtime().spawn_blocking({
            let settings = settings.clone();
            move || config::save_providers(&settings)
        });
        cx.spawn_in(window, async move |this, cx| {
            let saved = saving
                .await
                .map_err(anyhow::Error::from)
                .and_then(|saved| saved);
            this.update_in(cx, |this, window, cx| {
                this.saving_providers = false;
                cx.notify();
                let applied = saved.and_then(|()| {
                    AppState::global(cx).update(cx, |state, cx| state.reconfigure(&settings, cx))
                });
                match applied {
                    Ok(()) => toast::success("Integrações salvas", window, cx),
                    Err(error) => {
                        notify_error(format!("Não foi possível salvar: {error:#}"), window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// The integrations of `group`, under a title that says what they bring.
    pub(super) fn integration_group(
        &self,
        group: Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Section {
        let (title, about) = match group {
            Group::Accounts => ("Contas", "Os jogos que você tem em cada loja e serviço."),
            Group::Metadata => (
                "Informações e imagens",
                "De onde vêm as capas, os banners, as descrições e os tempos para zerar.",
            ),
            Group::Media => (
                "Animes e mangás",
                "Onde a busca encontra o que você adiciona. Nenhuma conta é lida.",
            ),
            Group::Boxes => (
                "Visualização 3D",
                "Caixas, discos e cartuchos de verdade, para girar na página de cada jogo.",
            ),
        };
        let lines: Vec<AnyElement> = (INTEGRATIONS.iter().enumerate())
            .filter(|(_, integration)| integration.group == group)
            .map(|(index, _)| self.integration(index, window, cx))
            .collect();
        section(title)
            .about(about)
            .when(group == Group::Boxes, |this| {
                this.child(launchbox(window, cx))
            })
            .children(lines)
    }

    /// The line of a provider: what it is for and whether it works. One that takes keys opens
    /// under it to them.
    fn integration(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let item = &INTEGRATIONS[index];
        let state = AppState::get(cx);
        let status = Status::of(item, state);
        let takes_keys = !item.fields.is_empty();
        let is_open = takes_keys && self.open_integration == Some(index);
        // All are optional, so only the one to start with is marked.
        let badge = item.is_recommended.then(|| {
            div()
                .flex_none()
                .px_1p5()
                .rounded(theme::RADIUS_XS)
                .border_1()
                .border_color(accent_edge())
                .bg(accent_sheen())
                .text_step(theme::LABEL)
                .text_color(color(theme::STRONG))
                .child("Recomendada")
        });
        let end = if takes_keys {
            Icon::new(if is_open {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            })
            .size_4()
            .flex_none()
            .text_color(color(theme::MUTED))
            .into_any_element()
        } else {
            match item.link {
                Some((label, url)) => Button::new(("integration-site", index))
                    .glassy()
                    .icon(IconName::ExternalLink)
                    .tooltip(label)
                    .on_click(move |_, _, cx| cx.open_url(url))
                    .into_any_element(),
                None => div().into_any_element(),
            }
        };
        let head = h_flex()
            .id(("integration", index))
            .px_5()
            .py_3p5()
            .gap_3p5()
            .child(match item.logo {
                Some(logo) => logo.tile(TILE).into_any_element(),
                None => icon_tile(IconName::Disc).into_any_element(),
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(block_title(item.name))
                            .children(badge),
                    )
                    .child(
                        div()
                            .text_step(theme::CAPTION)
                            .text_color(color(theme::MUTED))
                            .child(item.purpose),
                    ),
            )
            .child(status.indicator())
            // As wide in every line, so that the words of the status stand in one column.
            .child(h_flex().flex_none().w(END).justify_end().child(end))
            .when(takes_keys, |this| {
                this.cursor_pointer()
                    .hover(|this| this.bg(sheen()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_integration = if is_open { None } else { Some(index) };
                        cx.notify();
                    }))
            });
        let form = is_open.then(|| self.integration_form(index, cx));
        v_flex()
            .when(is_open, |this| this.bg(sheen().opacity(0.5)))
            .child(head)
            .child(grow(
                ("integration-form", index),
                v_flex().children(form),
                window,
                cx,
            ))
            .into_any_element()
    }

    /// How to get the keys of a provider, its fields and the button that keeps them.
    fn integration_form(&self, index: usize, cx: &mut Context<Self>) -> Div {
        let item = &INTEGRATIONS[index];
        let inputs = item.fields.iter().filter_map(|provider_field| {
            let (_, input) =
                (self.providers.iter()).find(|(name, _)| *name == provider_field.name)?;
            let input = Input::new(input);
            let input = match provider_field.secret {
                true => input.mask_toggle(),
                false => input,
            };
            Some(
                v_flex()
                    .flex_1()
                    .min_w(px(240.))
                    .gap_1p5()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_step(theme::CAPTION)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(theme::TEXT))
                                    .child(provider_field.label),
                            )
                            .when(provider_field.optional, |this| this.child(tag("Opcional"))),
                    )
                    .child(input)
                    .when(!provider_field.hint.is_empty(), |this| {
                        this.child(
                            div()
                                .text_step(theme::LABEL)
                                .text_color(color(theme::MUTED))
                                .child(provider_field.hint),
                        )
                    }),
            )
        });
        let link = item.link.map(|(label, url)| {
            Button::new(("integration-link", index))
                .glassy()
                .icon(IconName::ExternalLink)
                .label(label)
                .on_click(move |_, _, cx| cx.open_url(url))
        });
        v_flex()
            .pl(INSET)
            .pr_5()
            .pb_5()
            .gap_4()
            .when(!item.setup.is_empty(), |this| {
                this.child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::TEXT))
                        .child(item.setup),
                )
            })
            .child(h_flex().flex_wrap().items_start().gap_4().children(inputs))
            .child(
                h_flex()
                    .justify_between()
                    .gap_3()
                    .child(div().children(link))
                    .child(
                        Button::new(("save-integration", index))
                            .accented()
                            .label("Salvar")
                            .loading(self.saving_providers)
                            .disabled(self.saving_providers)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_providers(window, cx)),
                            ),
                    ),
            )
    }
}

/// How many of the providers that take keys work, of how many there are.
pub(super) fn configured(cx: &App) -> (usize, usize) {
    let state = AppState::get(cx);
    let keyed = INTEGRATIONS.iter().filter(|item| !item.fields.is_empty());
    let working = (keyed.clone())
        .filter(|item| Status::of(item, state) == Status::Working)
        .count();
    (working, keyed.count())
}

/// What a service brings, which groups them on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    /// The games the user has, in a store or a list.
    Accounts,
    /// Covers, banners, descriptions and times of the catalogue.
    Metadata,
    /// Where the anime and the manga are looked up.
    Media,
    Boxes,
}

/// A provider and what it needs, one card of the integrations. Every one is optional: the app works
/// without any, and each adds what it says.
pub(super) struct Integration {
    name: &'static str,
    logo: Option<Logo>,
    group: Group,
    /// Most of the catalogue leans on it, so it is the one to set up first.
    is_recommended: bool,
    purpose: &'static str,
    setup: &'static str,
    link: Option<(&'static str, &'static str)>,
    pub(super) fields: &'static [ProviderField],
}

pub(super) struct ProviderField {
    /// As in `ProviderSettings::fields_mut`.
    pub(super) name: &'static str,
    label: &'static str,
    pub(super) placeholder: &'static str,
    /// Under the field, when there is something to know of it.
    hint: &'static str,
    pub(super) secret: bool,
    /// The integration works without it.
    optional: bool,
}

impl ProviderField {
    const fn text(name: &'static str, label: &'static str, placeholder: &'static str) -> Self {
        Self {
            name,
            label,
            placeholder,
            hint: "",
            secret: false,
            optional: false,
        }
    }

    const fn secret(name: &'static str, label: &'static str) -> Self {
        Self {
            secret: true,
            ..Self::text(name, label, "")
        }
    }

    const fn optional(self, hint: &'static str) -> Self {
        Self {
            optional: true,
            hint,
            ..self
        }
    }

    const fn hint(self, hint: &'static str) -> Self {
        Self { hint, ..self }
    }
}

pub(super) const INTEGRATIONS: [Integration; 11] = [
    Integration {
        name: "Steam",
        logo: Some(Logo::Steam),
        group: Group::Accounts,
        is_recommended: false,
        purpose: "Jogos, horas, lista de desejos, conquistas e amigos.",
        setup: "Preencha a chave da API e o SteamID64. Deixe o perfil e os detalhes dos jogos \
                públicos para sincronizar os dados da conta, incluindo horas jogadas e jogos da \
                Família Steam. Para ver amigos, deixe também a lista de amigos pública.",
        link: Some((
            "Criar uma chave da Steam",
            "https://steamcommunity.com/dev/apikey",
        )),
        fields: &[
            ProviderField::secret("STEAM_API_KEY", "Chave da API"),
            ProviderField::text("STEAM_ID", "SteamID64", "17 dígitos"),
        ],
    },
    Integration {
        name: "PlayStation",
        logo: Some(Logo::Playstation),
        group: Group::Accounts,
        is_recommended: false,
        purpose: "Seus jogos, horas, troféus, lista de desejos e amigos.",
        setup: "Entre em playstation.com, abra a página do npsso e copie o valor dele.",
        link: Some(("Página do npsso", NPSSO_PAGE)),
        fields: &[
            ProviderField::secret("PSN_NPSSO", "NPSSO")
                .hint("Vale como uma senha e vence depois de uns dois meses."),
            ProviderField::text("PSN_LOCALE", "Região da loja", "pt-BR")
                .optional("Só se a sua loja não for a do Brasil, como en-US."),
        ],
    },
    Integration {
        name: "VNDB",
        logo: Some(Logo::Vndb),
        group: Group::Accounts,
        is_recommended: false,
        purpose: "Sua lista de visual novels. A busca funciona sem conta.",
        setup: "Seu nome de usuário ou id. Uma lista privada pede também um token, criado no seu \
                perfil, em Applications.",
        link: Some(("Abrir o VNDB", "https://vndb.org")),
        fields: &[
            ProviderField::text("VNDB_USER", "Usuário", "Nome ou id, como u123"),
            ProviderField::secret("VNDB_TOKEN", "Token").optional("Só se a sua lista for privada."),
        ],
    },
    Integration {
        name: "IGDB",
        logo: Some(Logo::Igdb),
        group: Group::Metadata,
        is_recommended: true,
        purpose: "Capas, informações e tempo para zerar de quase todo jogo.",
        setup: "Crie um aplicativo no console da Twitch e copie o Client ID e um Client secret dele. \
                É gratuito.",
        link: Some(("Console da Twitch", "https://dev.twitch.tv/console/apps")),
        fields: &[
            ProviderField::text("IGDB_CLIENT_ID", "Client ID", ""),
            ProviderField::secret("IGDB_CLIENT_SECRET", "Client secret"),
        ],
    },
    Integration {
        name: "SteamGridDB",
        logo: Some(Logo::SteamGridDb),
        group: Group::Metadata,
        is_recommended: false,
        purpose: "Capas, banners e logotipos alternativos.",
        setup: "Crie a chave nas preferências do seu perfil. É gratuita.",
        link: Some((
            "Chave do SteamGridDB",
            "https://www.steamgriddb.com/profile/preferences/api",
        )),
        fields: &[ProviderField::secret("STEAMGRIDDB_API_KEY", "Chave da API")],
    },
    Integration {
        name: "RAWG",
        logo: Some(Logo::Rawg),
        group: Group::Metadata,
        is_recommended: false,
        purpose: "Mais banners: a arte da página de cada jogo e as capturas de tela.",
        setup: "Crie uma conta no RAWG e copie a chave na página da API. É gratuita.",
        link: Some(("Chave do RAWG", "https://rawg.io/apidocs")),
        fields: &[ProviderField::secret("RAWG_API_KEY", "Chave da API")],
    },
    Integration {
        name: "DeepL",
        logo: Some(Logo::DeepL),
        group: Group::Metadata,
        is_recommended: false,
        purpose: "Descrições em português, só quando você pede.",
        setup: "Crie a chave na sua conta. O plano gratuito basta.",
        link: Some(("Chaves do DeepL", "https://www.deepl.com/your-account/keys")),
        fields: &[ProviderField::secret("DEEPL_API_KEY", "Chave da API")
            .hint("As do plano gratuito terminam em :fx.")],
    },
    Integration {
        name: "HowLongToBeat",
        logo: Some(Logo::HowLongToBeat),
        group: Group::Metadata,
        is_recommended: false,
        purpose: "Tempo para zerar quando o IGDB não tem. Sem chave, mas o site muda sem aviso.",
        setup: "",
        link: None,
        fields: &[],
    },
    Integration {
        name: "AniList",
        logo: Some(Logo::AniList),
        group: Group::Media,
        is_recommended: false,
        purpose: "Capas, banners, episódios, capítulos e sinopses. Não usa chave.",
        setup: "",
        link: Some(("Abrir o AniList", "https://anilist.co")),
        fields: &[],
    },
    Integration {
        name: "MyAnimeList",
        logo: Some(Logo::MyAnimeList),
        group: Group::Media,
        is_recommended: false,
        purpose: "Segunda fonte, com a nota e o ranking, e a busca quando o AniList falha.",
        setup: "Entre no MyAnimeList, abra a página da API e crie um app. Copie o Client ID dele: \
                o Client secret não é preciso. É gratuito.",
        link: Some(("Página da API", "https://myanimelist.net/apiconfig")),
        fields: &[ProviderField::text("MAL_CLIENT_ID", "Client ID", "")],
    },
    Integration {
        name: "GameTDB",
        logo: None,
        group: Group::Boxes,
        is_recommended: false,
        purpose: "Capas e discos originais de GameCube e Wii. Não usa chave.",
        setup: "",
        link: Some(("Visitar o GameTDB", "https://www.gametdb.com/")),
        fields: &[],
    },
];

/// Whether a provider works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Working,
    /// Its credentials stopped working.
    Expired,
    Missing,
    /// It is only for the 3D boxes, which are turned off.
    Off,
}

impl Status {
    fn of(item: &Integration, state: &AppState) -> Self {
        if item.group == Group::Boxes && !state.config.show_3d_boxes {
            return Self::Off;
        }
        match status_of(item.name, &state.integrations) {
            (_, true) => Self::Expired,
            (true, false) => Self::Working,
            (false, false) => Self::Missing,
        }
    }

    fn indicator(self) -> Div {
        let (tint, label) = match self {
            Self::Working => (theme::SUCCESS, "Ativa"),
            Self::Expired => (theme::DANGER, "Acesso vencido"),
            Self::Missing => (theme::MUTED, "Não configurada"),
            Self::Off => (theme::MUTED, "3D desativado"),
        };
        indicator(label, tint)
    }
}

/// A word, after a dot of its colour.
fn indicator(label: impl Into<SharedString>, tint: theme::Tone) -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .text_step(theme::CAPTION)
        .text_color(color(tint))
        .child(div().size(px(7.)).rounded_full().bg(color(tint)))
        .child(label.into())
}

/// What stands for the logo of a provider that has none we can show.
fn icon_tile(icon: IconName) -> Div {
    h_flex()
        .justify_center()
        .flex_none()
        .size(TILE)
        .rounded(TILE * 0.22)
        .bg(accent_sheen())
        .text_color(color(theme::STRONG))
        .child(Icon::new(icon).size_5())
}

/// Whether a provider works, and whether its credentials stopped working.
fn status_of(name: &str, status: &IntegrationStatus) -> (bool, bool) {
    match name {
        "IGDB" => (status.igdb, false),
        "VNDB" => (status.vndb, false),
        "Steam" => (status.steam, false),
        "PlayStation" => (
            status.playstation && !status.playstation_expired,
            status.playstation_expired,
        ),
        "SteamGridDB" => (status.steamgriddb, false),
        "RAWG" => (status.rawg, false),
        "DeepL" => (status.deepl, false),
        "MyAnimeList" => (status.mal, false),
        _ => (true, false),
    }
}

/// This provider needs no credentials, only to be turned on. Its index can take several minutes
/// to arrive, so what it is doing shows under its line.
fn launchbox(window: &mut Window, cx: &mut App) -> Div {
    use crate::hint::Hint as _;
    use uroboros_backend::sync::{BoxPhase, BoxStep};
    let state = AppState::get(cx);
    let enabled = state.config.show_3d_boxes;
    let index = &state.box_index;
    let last = index.last_read.map_or_else(
        || "Ainda não houve uma leitura completa.".to_string(),
        |date| {
            format!(
                "Última leitura em {}.",
                date.with_timezone(&chrono::Local)
                    .format("%d/%m/%Y às %H:%M")
            )
        },
    );
    let mut details = v_flex().gap_2().text_step(theme::CAPTION);
    let (status, tint) = match &index.phase {
        BoxPhase::Idle if !enabled => ("Desativado", theme::MUTED),
        BoxPhase::Idle => ("Aguardando", theme::MUTED),
        BoxPhase::Downloading { received, total } => {
            let amount = bytes(*received);
            let label = match total {
                Some(total) => format!("{amount} de {}", bytes(*total)),
                None => format!("{amount} recebidos · tamanho total desconhecido"),
            };
            details = details.child(
                h_flex()
                    .gap_3()
                    .child(
                        div().flex_1().child(match total {
                            Some(size) => {
                                meter(*received as f32 / *size as f32, color(theme::ACCENT))
                                    .into_any_element()
                            }
                            None => placeholder().w_full().h(px(4.)).into_any_element(),
                        }),
                    )
                    .child(
                        div()
                            .text_step(theme::LABEL)
                            .text_color(color(theme::TEXT))
                            .child(label),
                    ),
            );
            ("Baixando índice", theme::ACCENT)
        }
        BoxPhase::Reading => ("Lendo arquivo", theme::ACCENT),
        BoxPhase::Writing => ("Salvando índice", theme::ACCENT),
        BoxPhase::Ready => ("Índice pronto", theme::SUCCESS),
        BoxPhase::Failed { during, error } => {
            let reason = match during {
                BoxStep::Checking => "Não foi possível consultar a última leitura no catálogo.",
                BoxStep::Downloading => "Não foi possível baixar o índice do LaunchBox.",
                BoxStep::Reading => "Não foi possível ler o arquivo baixado do LaunchBox.",
                BoxStep::Writing => "Não foi possível salvar o novo índice no catálogo.",
            };
            details = details.child(
                div()
                    .id("launchbox-error")
                    .text_color(color(theme::DANGER))
                    .child(reason)
                    .hint(error.clone()),
            );
            ("Falha na atualização", theme::DANGER)
        }
    };
    details = details.child(div().text_color(color(theme::MUTED)).child(last));
    let head = h_flex()
        .px_5()
        .py_3p5()
        .gap_3p5()
        .child(icon_tile(IconName::Box))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(block_title("LaunchBox"))
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(if enabled {
                            "Scans de caixas, discos e cartuchos. O índice é lido de novo a cada \
                             30 dias."
                        } else {
                            "Scans de caixas, discos e cartuchos. O primeiro download passa de \
                             100 MB."
                        }),
                ),
        )
        .child(indicator(status, tint))
        .child(
            h_flex()
                .flex_none()
                .w(END)
                .justify_end()
                .child(super::general::boxes_switch(cx)),
        );
    let body = enabled.then(|| v_flex().pl(INSET).pr_5().pb_4().child(details));
    v_flex()
        .child(head)
        .child(grow("launchbox-index", v_flex().children(body), window, cx))
}
