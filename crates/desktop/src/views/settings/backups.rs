//! The backup tab: saving the catalogue, restoring it, the simple list and the copies the app
//! makes by itself.

use crate::widgets::Button;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context as _, Result, bail};
use chrono::Local;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, WindowExt as _, button::ButtonVariant, dialog::DialogButtonProps, h_flex,
};
use gpui_kit::{prelude::*, *};
use uroboros_shared::{BACKUP_VERSION, Backup};

use super::{Section, SettingsView, icon_row, open_folder, section};
use crate::{
    album,
    api::{Api, ApiError},
    backup,
    config::{self},
    export, format,
    state::{AppState, notify_error, submit},
    toast,
    widgets::{Glassy as _, confirm_removal, dialog_title, frosted},
};

impl SettingsView {
    /// Asks where to save, then writes there the whole backup, or the simple list of `kind`.
    fn save_backup(
        &mut self,
        kind: Option<export::Kind>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = AppState::get(cx).api() else {
            return notify_error("O catálogo ainda não abriu.", window, cx);
        };
        let today = Local::now().format("%Y-%m-%d");
        let config = AppState::get(cx).config.clone();
        let pictures = backup::pictures(&config);
        // With images, the backup takes them along in a zip; without, it stays the JSON it always was.
        let zipped = kind.is_none()
            && (!AppState::get(cx).library.gallery.is_empty() || !pictures.is_empty());
        let name = match kind {
            Some(kind) => format!("uroboros-jogos-{today}.{}", kind.extension()),
            None if zipped => format!("uroboros-backup-{today}.zip"),
            None => format!("uroboros-backup-{today}.json"),
        };
        let path = cx.prompt_for_new_path(&documents(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.backing_up = true;
                cx.notify();
            })
            .ok();
            let saved = match crate::state::flatten(api.spawn(Api::backup).await) {
                Ok(content) => {
                    let target = path.clone();
                    cx.background_executor()
                        .spawn(async move {
                            // The list is of the games alone; a backup brings the app back whole.
                            let content = match kind {
                                Some(_) => content,
                                None => backup::complete(&content, &config).map_err(|error| {
                                    format!("Não foi possível montar o backup: {error:#}")
                                })?,
                            };
                            write_backup(&target, content, kind, zipped, &pictures)
                        })
                        .await
                }
                Err(error) => Err(error.to_string()),
            };
            this.update_in(cx, |this, window, cx| {
                this.backing_up = false;
                cx.notify();
                match saved {
                    Ok(missing) => {
                        let what = if kind.is_some() { "Lista" } else { "Backup" };
                        toast::success(format!("{what} salvo em {}", path.display()), window, cx);
                        if missing > 0 {
                            notify_error(
                                format!(
                                    "{} não estava neste computador e ficou de fora.",
                                    format::count(missing, "imagem", "imagens")
                                ),
                                window,
                                cx,
                            );
                        }
                    }
                    Err(message) => notify_error(message, window, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Reads a backup file and shows what it holds before anything is replaced.
    fn choose_backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Restaurar".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = cx
                .background_executor()
                .spawn(async move { read_backup(&path) })
                .await;
            this.update_in(cx, |this, window, cx| match read {
                Ok((content, backup, missing)) => {
                    this.confirm_restore(content, &backup, missing, window, cx)
                }
                Err(error) => notify_error(error.to_string(), window, cx),
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn confirm_restore(
        &self,
        content: String,
        backup: &Backup,
        missing: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let created = backup.created_at.with_timezone(&Local);
        let images = match (backup.gallery.len(), missing) {
            (0, _) => String::new(),
            (count, 0) => format!(" Traz {}.", format::count(count, "imagem", "imagens")),
            (count, missing) => format!(
                " Traz {}, mas {} não {} neste computador nem no backup: {} sem elas.",
                format::count(count, "imagem", "imagens"),
                missing,
                if missing == 1 { "está" } else { "estão" },
                if missing == 1 {
                    "a galeria fica"
                } else {
                    "as galerias ficam"
                },
            ),
        };
        let settings = if backup.desktop.is_some() {
            " O perfil e as configurações também voltam a ser os do backup; as chaves das \
             integrações ficam como estão."
        } else {
            ""
        };
        let description: SharedString = format!(
            "O catálogo será apagado e trocado pelo backup de {} às {}: {}, {}, {}, {}, {}, {}, {} e {}. \
             Antes, o Uroboros guarda uma cópia do catálogo de agora entre as cópias automáticas, \
             para você poder voltar atrás.{settings}{images}",
            created.format("%d/%m/%Y"),
            created.format("%H:%M"),
            format::count(backup.games.len(), "jogo", "jogos"),
            format::count(backup.finished.len(), "zerado", "zerados"),
            format::count(
                backup.platform_games.len(),
                "jogo das contas",
                "jogos das contas"
            ),
            format::count(backup.anime.len(), "anime", "animes"),
            format::count(backup.manga.len(), "mangá", "mangás"),
            format::count(backup.comics.len(), "quadrinho", "quadrinhos"),
            format::count(backup.films.len(), "filme", "filmes"),
            format::count(backup.series.len(), "série", "séries"),
        )
        .into();
        // Shared, not copied, because the dialog is built again on every frame.
        let content: Arc<str> = content.into();
        let view = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (content, view) = (content.clone(), view.clone());
            frosted(alert)
                .centered()
                .title(dialog_title("Restaurar o backup?", None))
                .description(description.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Restaurar")
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text("Cancelar")
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    restore(view.clone(), content.to_string(), window, cx);
                    true
                })
        });
    }

    /// The backups in files, those the user makes and those the app makes by itself.
    pub(super) fn on_this_computer(&self, cx: &mut Context<Self>) -> Section {
        let state = AppState::get(cx);
        let matching = state.matching;
        let connected = state.api().is_some();
        let folder = |id: &'static str, dir: fn() -> Result<PathBuf>| {
            Button::new(id)
                .glassy()
                .icon(IconName::FolderOpen)
                .label("Abrir pasta")
                .on_click(move |_, window, cx| open_folder(dir, window, cx))
        };
        let database = config::database_path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        section("Neste computador")
            .child(icon_row(
                IconName::Archive,
                "Salvar um backup",
                "Tudo num arquivo só, com as imagens. As chaves ficam de fora.",
                Button::new("backup")
                    .glassy()
                    .icon(IconName::ArrowDown)
                    .label("Salvar")
                    .loading(self.backing_up)
                    .disabled(self.backing_up || !connected)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.save_backup(None, window, cx)),
                    ),
            ))
            .child(icon_row(
                IconName::ArchiveRestore,
                "Restaurar um backup",
                "Troca o catálogo inteiro. Pede confirmação antes.",
                Button::new("restore")
                    .glassy()
                    .icon(IconName::FileUp)
                    .label("Escolher arquivo")
                    .loading(self.restoring)
                    // A cover search would keep writing to games the restore replaced.
                    .disabled(self.restoring || !connected || matching.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.choose_backup(window, cx))),
            ))
            .child(icon_row(
                IconName::CalendarClock,
                "Cópias automáticas",
                format!(
                    "Uma por dia, e outra antes de cada troca. Ficam as últimas {}.",
                    backup::KEPT
                ),
                folder("backups-folder", config::backup_dir),
            ))
            .child(icon_row(
                IconName::Database,
                "Arquivo do catálogo",
                database,
                folder("database-folder", || {
                    config::database_path()?
                        .parent()
                        .map(PathBuf::from)
                        .context("no folder")
                }),
            ))
    }

    /// The list of the games, for other programs to read.
    pub(super) fn games_list(&self, cx: &mut Context<Self>) -> Section {
        let connected = AppState::get(cx).api().is_some();
        let kinds =
            [export::Kind::Csv, export::Kind::Json, export::Kind::Html].map(|kind| {
                let (id, label) = match kind {
                    export::Kind::Csv => ("export-csv", "CSV"),
                    export::Kind::Json => ("export-json", "JSON"),
                    export::Kind::Html => ("export-html", "Página"),
                };
                Button::new(id)
                    .glassy()
                    .icon(IconName::ArrowDown)
                    .label(label)
                    .disabled(self.backing_up || !connected)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.save_backup(Some(kind), window, cx)
                    }))
            });
        section("Lista de jogos").child(icon_row(
            IconName::FileSpreadsheet,
            "Exportar a lista",
            "Para uma planilha, ou uma página com as capas. Não serve para restaurar.",
            h_flex().gap_2().children(kinds),
        ))
    }
}

/// What the user wrote, emptied everywhere at once.
pub(super) fn written(cx: &App) -> impl IntoElement + use<> {
    let state = AppState::get(cx);
    let reviews = (state.library.finished.iter()).filter(|entry| !entry.data.notes.is_empty());
    let notes = (state.library.games.iter()).filter(|game| !game.data.notes.is_empty());
    let button = |id: &'static str, count: usize| {
        Button::new(id)
            .glassy()
            .icon(IconName::Trash)
            .label("Limpar tudo")
            .disabled(count == 0 || state.api().is_none())
    };
    let (reviews, notes) = (reviews.count(), notes.count());
    section("Textos")
        .child(icon_row(
            IconName::Star,
            "Avaliações do histórico",
            format!(
                "Apaga o texto de {}. Datas, estrelas e zerados ficam.",
                format::count(reviews, "avaliação", "avaliações")
            ),
            button("clear-reviews", reviews).on_click(move |_, window, cx| {
                let what = format::count(
                    reviews,
                    "avaliação será apagada",
                    "avaliações serão apagadas",
                );
                confirm_removal(
                    "Limpar todas as avaliações?",
                    emptied(&what),
                    window,
                    cx,
                    |window, cx| {
                        clear(
                            "Avaliações apagadas",
                            |api| async move { api.clear_reviews().await },
                            window,
                            cx,
                        );
                    },
                );
            }),
        ))
        .child(icon_row(
            IconName::NotebookPen,
            "Notas dos jogos",
            format!(
                "Apaga as anotações de {}, as da página de cada um.",
                format::count(notes, "jogo", "jogos")
            ),
            button("clear-notes", notes).on_click(move |_, window, cx| {
                let what = format::count(notes, "nota será apagada", "notas serão apagadas");
                confirm_removal(
                    "Limpar todas as notas?",
                    emptied(&what),
                    window,
                    cx,
                    |window, cx| {
                        clear(
                            "Notas apagadas",
                            |api| async move { api.clear_notes().await },
                            window,
                            cx,
                        );
                    },
                );
            }),
        ))
}

/// Copies the catalogue, and only then runs `request`.
fn clear<F>(
    done: &'static str,
    request: impl FnOnce(Api) -> F + Send + 'static,
    window: &mut Window,
    cx: &mut App,
) where
    F: Future<Output = Result<(), ApiError>> + Send + 'static,
{
    submit(
        window,
        cx,
        move |api| async move {
            copy_before(&api, "antes-de-limpar").await?;
            request(api).await
        },
        move |result, window, cx| {
            if result.is_ok() {
                AppState::global(cx).update(cx, |state, cx| state.reload(cx));
                toast::success(done, window, cx);
            }
        },
    );
}

/// The catalogue of now, to go back to.
async fn copy_before(api: &Api, reason: &str) -> Result<(), ApiError> {
    backup::write(api, Some(reason)).await.map_err(|error| {
        ApiError::Other(format!(
            "não foi possível guardar uma cópia antes: {error:#}"
        ))
    })
}

fn emptied(what: &str) -> String {
    format!(
        "{what}. Antes, o Uroboros guarda uma cópia do catálogo entre as cópias automáticas, para \
         você poder voltar atrás."
    )
}

/// Writes the backup as it came, in a zip with its images when `zipped`, or the simple list of `kind`
/// made from it. Answers how many images were not on this computer to go in.
fn write_backup(
    path: &Path,
    content: String,
    kind: Option<export::Kind>,
    zipped: bool,
    pictures: &[PathBuf],
) -> Result<usize, String> {
    if zipped {
        let backup: Backup = serde_json::from_str(&content)
            .map_err(|error| format!("Não foi possível ler o backup: {error}"))?;
        return album::write_zip(path, &content, &backup.gallery, pictures)
            .map_err(|error| format!("Não foi possível salvar o arquivo: {error:#}"));
    }
    let content = match kind {
        None => content,
        Some(kind) => serde_json::from_str::<Backup>(&content)
            .map_err(anyhow::Error::from)
            .and_then(|backup| kind.write(&backup))
            .map_err(|error| format!("Não foi possível montar a lista: {error}"))?,
    };
    config::write_whole(path, content.as_bytes())
        .map(|()| 0)
        .map_err(|error| format!("Não foi possível salvar o arquivo: {error}"))
}

/// Bigger than any catalogue, small enough to keep in memory.
const MAX_BACKUP_BYTES: u64 = 64 * 1024 * 1024;

fn restore(view: WeakEntity<SettingsView>, content: String, window: &mut Window, cx: &mut App) {
    let sent = content.clone();
    view.update(cx, |view, cx| {
        view.restoring = true;
        cx.notify();
    })
    .ok();
    submit(
        window,
        cx,
        move |api| {
            let restored = sent;
            async move {
                copy_before(&api, "antes-de-restaurar").await?;
                api.clone().restore(restored).await?;
                // The copy of the day may be of what was just replaced. The restore is done: without
                // this copy there is still the file it came from.
                if let Err(error) = backup::write(&api, None).await {
                    tracing::warn!("cannot copy the restored catalogue: {error:#}");
                }
                Ok(())
            }
        },
        move |result, window, cx| {
            view.update(cx, |view, cx| {
                view.restoring = false;
                cx.notify();
            })
            .ok();
            if result.is_ok() {
                apply_settings(&content, window, cx);
                AppState::global(cx).update(cx, |state, cx| state.reload(cx));
                toast::success("Backup restaurado", window, cx);
            }
        },
    );
}

/// Puts back the profile and the settings a restored backup holds, if it holds them.
fn apply_settings(content: &str, window: &mut Window, cx: &mut App) {
    let Ok(backup) = serde_json::from_str::<Backup>(content) else {
        return;
    };
    let pictures = album::pictures_dir().ok();
    let current = AppState::get(cx).config.clone();
    let Some(config) = backup::restored(&backup, &current, pictures.as_deref()) else {
        return;
    };
    let saved = AppState::global(cx).update(cx, |state, cx| {
        config.save().map(|()| {
            state.config = config;
            cx.notify();
        })
    });
    if let Err(error) = saved {
        notify_error(
            format!("O catálogo voltou, mas não as configurações: {error}"),
            window,
            cx,
        );
    }
}

/// The JSON of the file as it was written, to send untouched, what it holds, to show the user, and
/// how many of its images this computer does not have. A zip brings its images into the gallery
/// first: they are kept by their content, so this changes nothing the catalogue sees.
fn read_backup(path: &Path) -> Result<(String, Backup, usize)> {
    let content = if album::is_zip(path) {
        album::read_zip(path)
            .map_err(|error| anyhow::anyhow!("Não foi possível ler o zip: {error:#}"))?
    } else {
        let size = std::fs::metadata(path)
            .context("Não foi possível abrir o arquivo.")?
            .len();
        if size > MAX_BACKUP_BYTES {
            bail!("O arquivo passa de 64 MB.");
        }
        std::fs::read_to_string(path).context("Não foi possível ler o arquivo.")?
    };
    parse_backup(content)
}

/// `content` with what it holds and how many of its images this computer does not have.
pub(super) fn parse_backup(content: String) -> Result<(String, Backup, usize)> {
    let backup: Backup =
        serde_json::from_str(&content).context("Esse arquivo não é um backup do Uroboros.")?;
    if backup.version > BACKUP_VERSION {
        bail!("Esse backup é de uma versão mais nova do Uroboros. Atualize o app.");
    }
    let missing = album::missing(&backup.gallery);
    Ok((content, backup, missing))
}

/// Where the save dialog opens. Windows falls back to its own choice when it does not exist.
fn documents() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join("Documents"))
        .unwrap_or_default()
}
