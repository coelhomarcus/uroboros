//! What the app is downloading or looking up right now, behind a button of the title bar that is
//! there only while something runs: images, the index of LaunchBox, the search for information,
//! the check of the art of the pages, the prices and the accounts being synced.

use gpui_kit::assets::IconName;
use gpui_kit::{prelude::*, *};
use uroboros_backend::sync::BoxPhase;

use crate::{
    format, images,
    menu::{Dropdown, Menu, MenuItem},
    state::AppState,
    widgets::{Glassy as _, bar_activity_button},
};

/// One line of the menu: what runs, and the icon it goes with.
struct Running {
    label: String,
    icon: IconName,
    /// The search for information can be stopped from here.
    stops_matching: bool,
}

fn running(cx: &App) -> Vec<Running> {
    let state = AppState::get(cx);
    let mut lines = Vec::new();
    let mut line = |label: String, icon| {
        lines.push(Running {
            label,
            icon,
            stops_matching: false,
        })
    };
    for platform in &state.syncing {
        line(
            format!("Sincronizando {}", format::platform(*platform)),
            IconName::RefreshCw,
        );
    }
    match &state.box_index.phase {
        BoxPhase::Downloading { received, total } => line(
            match total {
                Some(total) => format!(
                    "Índice do LaunchBox · {} de {}",
                    format::bytes(*received),
                    format::bytes(*total)
                ),
                None => format!("Índice do LaunchBox · {}", format::bytes(*received)),
            },
            IconName::Box,
        ),
        BoxPhase::Reading => line("Lendo o índice do LaunchBox".into(), IconName::Box),
        BoxPhase::Writing => line("Salvando o índice do LaunchBox".into(), IconName::Box),
        _ => {}
    }
    if let Some((done, total)) = state.page_art_check {
        line(
            format!("Verificando banners e logotipos · {done} de {total}"),
            IconName::Image,
        );
    }
    if state.prices_pending {
        line("Preços da Steam".into(), IconName::Tag);
    }
    let images = images::loading(cx);
    if images > 0 {
        line(
            format!(
                "Imagens · {}",
                format::count(images, "chegando", "chegando")
            ),
            IconName::Image,
        );
    }
    if let Some(progress) = state.matching {
        lines.push(Running {
            label: format!(
                "Buscando informações · {} de {}, {} encontradas",
                progress.done, progress.total, progress.matched
            ),
            icon: IconName::Search,
            stops_matching: false,
        });
        lines.push(Running {
            label: "Parar a busca".into(),
            icon: IconName::CircleX,
            stops_matching: true,
        });
    }
    lines
}

/// The button, while something runs.
pub fn button(cx: &App) -> Option<impl IntoElement + use<>> {
    if running(cx).is_empty() {
        return None;
    }
    Some(
        Dropdown::new(
            "activity",
            |is_open| {
                bar_activity_button()
                    .glassy_open(is_open)
                    .when(!is_open, |button| button.tooltip("Em andamento"))
            },
            |_, cx| {
                let lines = running(cx);
                let menu = Menu::new().min_w(px(280.)).header("Em andamento");
                if lines.is_empty() {
                    return menu.item(MenuItem::new("Nada agora", IconName::Check));
                }
                lines.into_iter().fold(menu, |menu, line| {
                    let item = MenuItem::new(line.label, line.icon);
                    menu.item(match line.stops_matching {
                        true => item.on_click(|_, cx| {
                            AppState::global(cx).update(cx, |state, cx| state.stop_matching(cx))
                        }),
                        false => item,
                    })
                })
            },
        )
        .anchor(Anchor::TopRight),
    )
}
