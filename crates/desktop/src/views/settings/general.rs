//! The general tab: updates, how covers show and the cache of images. Searching for what covers
//! are missing is in the catalogue tab.

use crate::widgets::Button;
use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::{prelude::*, *};
use uroboros_backend::sync::BoxPhase;

use super::{Section, SettingsView, open_folder, section, setting_row};
use crate::{
    config, format, log,
    news::Topic,
    state::{AppState, notify_error},
    update,
    widgets::Glassy as _,
};

impl SettingsView {
    pub(super) fn covers(&self, cx: &App) -> impl IntoElement + use<> {
        let state = AppState::get(cx);
        let about = match &state.box_index.phase {
            BoxPhase::Downloading { received, total } => match total {
                Some(total) => format!("Baixando índice do LaunchBox · {} de {}", format::bytes(*received), format::bytes(*total)),
                None => format!("Baixando índice do LaunchBox · {} recebidos", format::bytes(*received)),
            },
            BoxPhase::Reading => "Lendo o arquivo do LaunchBox…".into(),
            BoxPhase::Writing => "Salvando o índice do LaunchBox…".into(),
            BoxPhase::Failed { .. } => "Falha ao atualizar o índice. Os detalhes estão em Integrações.".into(),
            _ if state.config.show_3d_boxes => "Caixas, discos e cartuchos na página de cada jogo, baixados conforme o uso.".into(),
            _ => "Caixas, discos e cartuchos na página de cada jogo. Ligar baixa o índice do LaunchBox, de mais de 100 MB.".into(),
        };
        section("Capas").child(setting_row(
            "Visualização 3D",
            about,
            boxes_switch(cx),
        )).child(setting_row(
            "Mostrar capas explícitas",
            "Desligado, as capas que a fonte marca como sexuais ou violentas ficam borradas, e as imagens da loja, de fora.",
            Switch::new("explicit")
                .checked(state.config.show_explicit_covers)
                .on_click(|checked, window, cx| {
                    let checked = *checked;
                    let saved = AppState::global(cx).update(cx, |state, cx| {
                        state.config.show_explicit_covers = checked;
                        cx.notify();
                        state.config.save()
                    });
                    if let Err(error) = saved {
                        notify_error(format!("Não foi possível salvar: {error}"), window, cx);
                    }
                }),
        ))
    }
}

/// What the app tells by itself.
pub(super) fn notices(cx: &App) -> Section {
    let config = &AppState::get(cx).config;
    section("Avisos")
        .child(setting_row(
            "Lista de desejos",
            "Avisa quando um jogo desejado entra em promoção ou é lançado. Com o app em segundo \
             plano, o aviso é do Windows.",
            notice_switch("wish-news", Topic::Wishes, !config.quiet_wishes),
        ))
        .child(setting_row(
            "Animes",
            "Avisa quando sai um episódio do que você está assistindo, quando estreia um que você \
             quer assistir e quando um que você viu ganha continuação.",
            notice_switch("anime-news", Topic::Anime, !config.quiet_anime),
        ))
}

fn notice_switch(id: &'static str, topic: Topic, is_on: bool) -> Switch {
    Switch::new(id)
        .checked(is_on)
        .on_click(move |checked, window, cx| {
            let saved =
                AppState::global(cx).update(cx, |state, cx| state.set_quiet(topic, !*checked, cx));
            if let Err(error) = saved {
                notify_error(format!("Não foi possível salvar: {error}"), window, cx);
            }
        })
}

pub(super) fn boxes_switch(cx: &App) -> Switch {
    Switch::new("show-3d-boxes")
        .checked(AppState::get(cx).config.show_3d_boxes)
        .on_click(|checked, window, cx| {
            let saved =
                AppState::global(cx).update(cx, |state, cx| state.set_boxes_enabled(*checked, cx));
            if let Err(error) = saved {
                notify_error(format!("Não foi possível salvar: {error}"), window, cx);
            }
        })
}

pub(super) fn updates(cx: &App) -> Section {
    let phase = update::phase(cx);
    let version = format!("Versão {}.", update::VERSION);
    if phase == update::Phase::NotInstalled {
        let description =
            format!("{version} Esta cópia não foi instalada, então não se atualiza sozinha.");
        return section("Atualizações").child(setting_row(
            "Uroboros",
            description,
            Button::new("releases")
                .glassy()
                .icon(IconName::ExternalLink)
                .label("Ver versões")
                .on_click(|_, _, cx| cx.open_url(update::RELEASES)),
        ));
    }
    let status = match &phase {
        update::Phase::NotInstalled | update::Phase::Idle => version,
        update::Phase::Checking => format!("{version} Procurando uma mais nova…"),
        update::Phase::Downloading(percent) => {
            format!("{version} Baixando a mais nova: {percent}%.")
        }
        update::Phase::UpToDate => format!("{version} É a mais nova."),
        update::Phase::Ready(new) => {
            format!("{version} A {new} já foi baixada e entra quando o Uroboros fechar.")
        }
        update::Phase::Failed(error) => format!("{version} Não deu para atualizar: {error}"),
    };
    let is_busy = matches!(
        phase,
        update::Phase::Checking | update::Phase::Downloading(_)
    );
    let action = if matches!(phase, update::Phase::Ready(_)) {
        Button::new("restart-updated")
            .accented()
            .label("Reiniciar agora")
            .on_click(|_, window, cx| update::restart(window, cx))
    } else {
        Button::new("check-updates")
            .glassy()
            .label("Procurar agora")
            .loading(is_busy)
            .on_click(|_, _, cx| update::check_now(cx))
    };
    section("Atualizações")
        .child(setting_row("Uroboros", status, action))
        .child(setting_row(
            "Atualizar sozinho",
            "Baixa a versão nova com o app aberto e instala quando ele fecha.",
            Switch::new("automatic-updates")
                .checked(!AppState::get(cx).config.manual_updates)
                .on_click(|checked, window, cx| {
                    let manual_updates = !*checked;
                    let saved = AppState::global(cx).update(cx, |state, cx| {
                        state.config.manual_updates = manual_updates;
                        cx.notify();
                        state.config.save()
                    });
                    if let Err(error) = saved {
                        notify_error(format!("Não foi possível salvar: {error}"), window, cx);
                    }
                }),
        ))
}

/// Where to look when something went wrong without saying so.
pub(super) fn diagnostics() -> Section {
    section("Diagnóstico").child(setting_row(
        "Registro de erros",
        format!(
            "Os avisos e erros dos últimos {} dias, um arquivo por dia.",
            log::KEPT
        ),
        Button::new("logs-folder")
            .glassy()
            .icon(IconName::FolderOpen)
            .label("Abrir pasta")
            .on_click(|_, window, cx| open_folder(config::log_dir, window, cx)),
    ))
}
