//! The backup on Google Drive: connecting it, how it goes, and the copies there to go back to.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, WindowExt as _, h_flex, input::Input, scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{prelude::*, *};

use super::{Section, SettingsView, backups::parse_backup, section, setting_row};
use crate::{
    api::runtime,
    drive::{self, Copy, Error, Status, drive},
    format,
    state::{AppState, notify_error},
    theme::{self, TypeScale as _, color},
    toast,
    views::link::{names, result_row},
    widgets::{
        Button, Glassy as _, confirm_removal, dialog_body_height, dialog_title, open_dialog,
        placeholder,
    },
};

/// Where Google makes, in one go, a project and a client that only their owner can sign in to: nothing
/// to verify, and an access that does not end every 7 days.
const CLIENT_PAGE: &str = "https://console.cloud.google.com/auth/overview/personal";
const API_PAGE: &str = "https://console.cloud.google.com/apis/library/drive.googleapis.com";
const STEPS: [&str; 3] = [
    "1. Em Criar a credencial, entre com a conta do Drive onde quer guardar os backups, escolha o \
     tipo Desktop app, aceite os termos e clique em Continue. É gratuito.",
    "2. Copie o Client ID e o Client secret para cá. O secret só aparece uma vez: guarde os dois, \
     porque num computador novo são eles que dão acesso aos backups.",
    "3. Em Ativar a API, escolha no topo o projeto que acabou de ser criado (personal-mode-app) e \
     clique em Ativar. Depois, conecte com a mesma conta.",
];
/// The height of a line of the list of copies.
const ROW: Pixels = px(56.);

impl SettingsView {
    pub(super) fn google_drive(&self, cx: &mut Context<Self>) -> Section {
        let state = AppState::get(cx);
        let status = state.drive.clone();
        let is_open = state.api().is_some();
        let section = section("Google Drive").about(
            "Uma cópia do catálogo, do perfil, das configurações e das imagens da galeria no seu \
             Drive, na pasta Uroboros. Vai sozinha, de hora em hora, quando algo muda.",
        );
        let Some(account) = status.account.clone() else {
            return section.child(self.drive_form(&status, is_open, cx));
        };
        // Google ended the access: only signing in again helps, with the client already typed.
        if status.error == Some(Error::Expired) || status.connecting {
            return section
                .child(self.drive_form(&status, is_open, cx))
                .child(disconnect_row(&account, false));
        }
        let restoring = self.restoring || state.matching.is_some();
        section
            .child(setting_row(
                format!("Conectado a {account}"),
                progress(&status),
                Button::new("drive-send")
                    .glassy()
                    .icon(IconName::CloudUpload)
                    .label("Enviar agora")
                    .loading(status.sending)
                    .disabled(status.sending || !is_open)
                    .on_click(send_now),
            ))
            .child(setting_row(
                "Restaurar do Drive",
                format!(
                    "Troca o catálogo inteiro por uma das cópias de lá. Ficam as últimas {} de cada \
                     computador. Pede confirmação antes.",
                    drive::KEPT
                ),
                Button::new("drive-restore")
                    .glassy()
                    .label("Escolher cópia")
                    .loading(self.restoring)
                    .disabled(restoring || !is_open)
                    .on_click(cx.listener(|_, _, window, cx| {
                        DrivePicker::open(cx.entity().downgrade(), window, cx);
                    })),
            ))
            .child(disconnect_row(&account, status.sending))
    }

    /// How to get the client, its fields and the button that opens the page of Google.
    fn drive_form(&self, status: &Status, is_open: bool, cx: &mut Context<Self>) -> Div {
        let field = |label: &'static str, input: Input| {
            v_flex()
                .flex_1()
                .min_w(px(240.))
                .gap_1p5()
                .child(
                    div()
                        .text_step(theme::CAPTION)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(theme::TEXT))
                        .child(label),
                )
                .child(input)
        };
        let link = |id: &'static str, label: &'static str, url: &'static str| {
            Button::new(id)
                .glassy()
                .icon(IconName::ExternalLink)
                .label(label)
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        let connecting = status.connecting;
        let has_client = !self.drive_id.read(cx).value().trim().is_empty();
        let connect = Button::new("drive-connect")
            .accented()
            .label("Conectar")
            .loading(connecting)
            .disabled(connecting || !has_client || !is_open)
            .on_click(cx.listener(|this, _, window, cx| this.connect_drive(window, cx)));
        let cancel = connecting.then(|| {
            Button::new("drive-cancel")
                .glassy()
                .label("Cancelar")
                .on_click(|_, _, _| drive().cancel_login())
        });
        v_flex()
            .p_5()
            .gap_4()
            .child(
                v_flex()
                    .gap_2()
                    .text_step(theme::CAPTION)
                    .text_color(color(theme::TEXT))
                    .children(STEPS),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .child(field("Client ID", Input::new(&self.drive_id)))
                    .child(field(
                        "Client secret",
                        Input::new(&self.drive_secret).mask_toggle(),
                    )),
            )
            .when(connecting, |this| {
                this.child(said(
                    theme::MUTED,
                    IconName::ExternalLink,
                    "Entre na sua conta na página que abriu no navegador.".into(),
                ))
            })
            .children(status.error.as_ref().map(failure))
            .child(
                h_flex()
                    .justify_between()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(link("drive-client", "Criar a credencial", CLIENT_PAGE))
                            .child(link("drive-api", "Ativar a API", API_PAGE)),
                    )
                    .child(h_flex().gap_2().children(cancel).child(connect)),
            )
    }

    /// Opens the page of Google. How the sign-in ends comes in the status.
    pub(super) fn connect_drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = AppState::get(cx);
        let Some(api) = state.api() else {
            return notify_error("O catálogo ainda não abriu.", window, cx);
        };
        let typed = |input: &Entity<_>| -> String {
            let input: &gpui_kit::component::input::InputState = input.read(cx);
            input.value().trim().to_owned()
        };
        let (id, secret) = (typed(&self.drive_id), typed(&self.drive_secret));
        if id.is_empty() || state.drive.connecting {
            return;
        }
        let started = runtime().spawn(drive().connect(api, id, secret));
        cx.spawn_in(window, async move |_, cx| {
            let started = started.await;
            cx.update(|window, cx| match started {
                Ok(Ok(url)) => cx.open_url(&url),
                Ok(Err(error)) => notify_error(error.to_string(), window, cx),
                Err(error) => notify_error(error.to_string(), window, cx),
            })
            .ok();
        })
        .detach();
    }
}

fn send_now(_: &ClickEvent, window: &mut Window, cx: &mut App) {
    let Some(api) = AppState::get(cx).api() else {
        return;
    };
    let sending = runtime().spawn(async move { drive().send(&api, true).await });
    window
        .spawn(cx, async move |cx| {
            let sent = sending.await;
            cx.update(|window, cx| match sent {
                Ok(Ok(true)) => toast::success("Backup enviado para o Google Drive", window, cx),
                // Disconnected meanwhile.
                Ok(Ok(false)) if AppState::get(cx).drive.account.is_none() => {}
                Ok(Ok(false)) => {
                    toast::warning("O catálogo está vazio: não há o que enviar.", window, cx);
                }
                Ok(Err(error)) => notify_error(error.to_string(), window, cx),
                Err(error) => notify_error(error.to_string(), window, cx),
            })
            .ok();
        })
        .detach();
}

fn disconnect_row(account: &str, sending: bool) -> Div {
    let account = account.to_owned();
    setting_row(
        "Desconectar",
        "O Uroboros para de enviar. As cópias que já estão no Drive continuam lá.",
        Button::new("drive-disconnect")
            .glassy()
            .label("Desconectar")
            .on_click(move |_, window, cx| {
                let mut description = format!(
                    "O Uroboros deixa de guardar backups no Drive de {account}. O que já está lá \
                     continua, e dá para conectar de novo quando quiser."
                );
                if sending {
                    description.push_str(" O envio de agora será interrompido.");
                }
                confirm_removal(
                    "Desconectar o Google Drive?",
                    description,
                    window,
                    cx,
                    |window, cx| {
                        let left = runtime().spawn(drive().disconnect());
                        window
                            .spawn(cx, async move |cx| {
                                let left = left.await;
                                cx.update(|window, cx| match left {
                                    Ok(Ok(())) => {
                                        toast::success("Google Drive desconectado", window, cx);
                                    }
                                    Ok(Err(error)) => notify_error(error.to_string(), window, cx),
                                    Err(error) => notify_error(error.to_string(), window, cx),
                                })
                                .ok();
                            })
                            .detach();
                    },
                );
            }),
    )
}

/// Where the backup stands, under the account.
fn progress(status: &Status) -> AnyElement {
    if status.sending {
        return match status.progress {
            Some((now, count)) => format!("Enviando a imagem {now} de {count}…"),
            None => "Enviando…".into(),
        }
        .into_any_element();
    }
    let sent = match status.sent_at {
        Some(at) => format!("Último envio: {}.", when(at)),
        None => "Nada foi enviado ainda.".into(),
    };
    match &status.error {
        Some(error) => v_flex()
            .gap_1()
            .child(failure(error))
            .child(format!("{sent} O Uroboros tenta de novo sozinho."))
            .into_any_element(),
        None => sent.into_any_element(),
    }
}

fn failure(error: &Error) -> Div {
    said(theme::DANGER, IconName::TriangleAlert, error.to_string())
}

fn said(tint: theme::Tone, icon: IconName, text: String) -> Div {
    h_flex()
        .gap_2()
        .items_start()
        .text_step(theme::CAPTION)
        .text_color(color(tint))
        .child(Icon::new(icon).size_4().flex_none().mt_0p5())
        .child(div().flex_1().min_w_0().child(text))
}

fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    at.with_timezone(&chrono::Local)
        .format("%d/%m/%Y às %H:%M")
        .to_string()
}

/// The copies on Drive, to choose the one to go back to.
struct DrivePicker {
    settings: WeakEntity<SettingsView>,
    /// None while they are looked for.
    copies: Option<drive::Result<Vec<Copy>>>,
    /// The one being brought, by its place in the list. The dialog closed, it is let go.
    fetching: Option<(usize, Task<()>)>,
    _looking: Task<()>,
}

impl DrivePicker {
    fn open(settings: WeakEntity<SettingsView>, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| {
            let found = runtime().spawn(drive().copies());
            Self {
                settings,
                copies: None,
                fetching: None,
                _looking: cx.spawn(async move |this, cx| {
                    let found =
                        (found.await).unwrap_or_else(|error| Err(Error::Other(error.to_string())));
                    this.update(cx, |this: &mut Self, cx| {
                        this.copies = Some(found);
                        cx.notify();
                    })
                    .ok();
                }),
            }
        });
        open_dialog(window, cx, move |dialog, _, _| {
            dialog
                .title(dialog_title("Restaurar do Google Drive", None))
                .centered()
                .w(theme::DIALOG_SM)
                .child(view.clone())
        });
    }

    /// Brings a copy, then asks as for a file: nothing is replaced before that.
    fn fetch(&mut self, index: usize, copy: Copy, window: &mut Window, cx: &mut Context<Self>) {
        if self.fetching.is_some() {
            return;
        }
        let fetched = runtime().spawn(async move {
            let content = drive().fetch(&copy).await?;
            tokio::task::spawn_blocking(move || parse_backup(content))
                .await
                .map_err(anyhow::Error::from)
                .and_then(|parsed| parsed)
                .map_err(|error| Error::Other(error.to_string()))
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let fetched =
                (fetched.await).unwrap_or_else(|error| Err(Error::Other(error.to_string())));
            this.update_in(cx, |this, window, cx| {
                match fetched {
                    Ok((content, backup, missing)) => {
                        window.close_dialog(cx);
                        this.settings
                            .update(cx, |settings, cx| {
                                settings.confirm_restore(content, &backup, missing, window, cx);
                            })
                            .ok();
                    }
                    Err(error) => {
                        notify_error(error.to_string(), window, cx);
                    }
                }
                this.fetching = None;
                cx.notify();
            })
            .ok();
        });
        self.fetching = Some((index, task));
        cx.notify();
    }
}

impl Render for DrivePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = |text: String| {
            div()
                .py_2()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child(text)
                .into_any_element()
        };
        let fetching = self.fetching.as_ref().map(|(index, _)| *index);
        let rows: Vec<AnyElement> = match &self.copies {
            None => (0..4)
                .map(|_| {
                    h_flex()
                        .h(ROW)
                        .px_3()
                        .child(placeholder().w_full().h(px(36.)))
                        .into_any_element()
                })
                .collect(),
            Some(Err(error)) => vec![failure(error).into_any_element()],
            Some(Ok(copies)) if copies.is_empty() => {
                vec![note("Ainda não há nenhuma cópia no seu Drive.".into())]
            }
            Some(Ok(copies)) => (copies.iter().cloned().enumerate())
                .map(|(index, copy)| {
                    let details = match fetching == Some(index) {
                        true => "Baixando a cópia e as imagens que faltam…".into(),
                        false => format!("{} · {}", copy.device, format::bytes(copy.size())),
                    };
                    result_row(("drive-copy", index))
                        .h(ROW)
                        .when(fetching.is_some_and(|other| other != index), |row| {
                            row.opacity(0.5)
                        })
                        .child(names(when(copy.made_at()), details))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.fetch(index, copy.clone(), window, cx);
                        }))
                        .into_any_element()
                })
                .collect(),
        };
        v_flex()
            .max_h(dialog_body_height(px(460.), false, window))
            .overflow_y_scrollbar()
            .pr(theme::SCROLL_GUTTER)
            .child(v_flex().gap_0p5().children(rows))
    }
}
