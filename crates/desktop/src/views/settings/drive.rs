//! The backup on Google Drive: connecting it, how it goes, and the copies there to go back to.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, WindowExt as _, h_flex, input::Input, scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{prelude::*, *};

use super::{
    PAD, Section, SettingsView, TILE, aired, backups::parse_backup, icon_tile, indicator, section,
    tile_line, tile_text,
};
use crate::{
    api::runtime,
    drive::{self, Copy, Error, Status, drive},
    format,
    grow::grow,
    logos::Logo,
    state::{AppState, notify_error},
    theme::{self, TypeScale as _, color},
    toast,
    views::link::{names, result_row},
    widgets::{
        Button, Glassy as _, accent_edge, accent_sheen, block_title, confirm_removal,
        dialog_body_height, dialog_title, glass, meter, open_dialog, placeholder, sheen, tag,
    },
};

/// Where Google makes, in one go, a project and a client that only their owner can sign in to: nothing
/// to verify, and an access that does not end every 7 days.
const CLIENT_PAGE: &str = "https://console.cloud.google.com/auth/overview/personal";
const API_PAGE: &str = "https://console.cloud.google.com/apis/library/drive.googleapis.com";
const DRIVE_PAGE: &str = "https://drive.google.com/drive/my-drive";
/// The circle around the number of a step.
const STEP: Pixels = px(26.);
/// The height of a line of the list of copies.
const ROW: Pixels = px(56.);

impl SettingsView {
    /// The card of Google Drive. Disconnected, it is a line that opens to how to connect it, as those of
    /// the integrations; connected, it says how the backup goes.
    pub(super) fn google_drive(&self, window: &mut Window, cx: &mut Context<Self>) -> Section {
        let state = AppState::get(cx);
        let status = state.drive.clone();
        // What only signing in again solves.
        let is_locked_out = matches!(
            status.error,
            Some(Error::Expired | Error::Denied | Error::TimedOut | Error::WrongClient)
        );
        let is_connected = status.account.is_some();
        let is_open =
            is_connected || self.drive_open || status.connecting || status.error.is_some();
        let about = match &status.account {
            Some(account) => account.clone(),
            None => "Seu catálogo e suas imagens guardados sozinhos, no seu Drive.".into(),
        };
        let chevron = (!is_connected).then(|| {
            Icon::new(if is_open {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            })
            .size_4()
            .flex_none()
            .text_color(color(theme::MUTED))
        });
        let head = tile_line()
            .id("google-drive")
            .rounded(theme::RADIUS)
            .child(Logo::GoogleDrive.tile(TILE))
            .child(tile_text("Google Drive", about))
            .child(state_of(&status))
            .children(chevron)
            .when(!is_connected, |this| {
                this.cursor_pointer()
                    .hover(|this| this.bg(sheen()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.drive_open = !is_open;
                        cx.notify();
                    }))
            });
        let body = match (is_connected, is_locked_out || status.connecting) {
            (true, false) => Some(self.drive_summary(&status, cx)),
            (true, true) => Some(self.drive_again(&status, cx)),
            (false, _) => is_open.then(|| self.drive_steps(&status, cx)),
        };
        section("Na nuvem").child(aired(
            v_flex()
                .when(is_open && !is_connected, |this| {
                    this.bg(sheen().opacity(0.5))
                })
                .child(head)
                .child(grow(
                    "google-drive-body",
                    v_flex().children(body),
                    window,
                    cx,
                )),
        ))
    }

    /// How the backup goes, and what can be done with it.
    fn drive_summary(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let state = AppState::get(cx);
        let is_ready = state.api().is_some();
        let is_busy = self.restoring || state.matching.is_some();
        let (last, on) = match status.sent_at {
            Some(at) => (format::ago(at, chrono::Utc::now()), when(at)),
            None => ("Ainda não".into(), "nada foi enviado até agora".into()),
        };
        let kept = drive::KEPT;
        let facts = h_flex().items_stretch().gap_2p5().children([
            fact(IconName::Clock, "Último envio", capitalized(&last), on),
            fact(
                IconName::RefreshCw,
                "Automático",
                "De hora em hora".into(),
                "quando algo muda".into(),
            ),
            fact(
                IconName::CalendarClock,
                "Histórico",
                format!("Até {kept} cópias"),
                "a última de cada dia".into(),
            ),
        ]);
        let sending = status.sending.then(|| {
            let (share, text) = match status.progress {
                Some((now, count)) => (
                    now as f32 / count.max(1) as f32,
                    format!("Imagem {now} de {count}"),
                ),
                None => (1., "Catálogo".into()),
            };
            h_flex()
                .gap_3()
                .child(div().flex_1().child(meter(share, color(theme::ACCENT))))
                .child(
                    div()
                        .flex_none()
                        .text_step(theme::CAPTION)
                        .text_color(color(theme::MUTED))
                        .child(text),
                )
        });
        let actions = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("drive-send")
                    .accented()
                    .icon(IconName::CloudUpload)
                    .label("Enviar agora")
                    .loading(status.sending)
                    .disabled(status.sending || !is_ready)
                    .on_click(send_now),
            )
            .child(
                Button::new("drive-restore")
                    .glassy()
                    .icon(IconName::ArchiveRestore)
                    .label("Restaurar uma cópia")
                    .loading(self.restoring)
                    // A cover search would keep writing to games the restore replaced.
                    .disabled(is_busy || !is_ready)
                    .on_click(cx.listener(|_, _, window, cx| {
                        DrivePicker::open(cx.entity().downgrade(), window, cx);
                    })),
            )
            .child(
                Button::new("drive-page")
                    .glassy()
                    .icon(IconName::ExternalLink)
                    .label("Abrir o Drive")
                    .on_click(|_, _, cx| cx.open_url(DRIVE_PAGE)),
            )
            .child(div().flex_1())
            .children(
                status
                    .account
                    .as_deref()
                    .map(|account| disconnect_button(account, status.sending)),
            );
        body()
            .child(facts)
            .children(sending)
            .children(
                status
                    .error
                    .as_ref()
                    .map(|error| failure(format!("{error} O Uroboros tenta de novo sozinho."))),
            )
            .child(actions)
    }

    /// Only signing in again helps, with the client already typed or, when it is gone, another.
    fn drive_again(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        body()
            .child(self.drive_fields())
            .children(match status.connecting {
                true => Some(waiting()),
                false => status
                    .error
                    .as_ref()
                    .map(|error| failure(error.to_string())),
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(self.connect_button("Conectar de novo", status, cx))
                    .children(status.connecting.then(cancel_button))
                    .child(div().flex_1())
                    .children(
                        (status.account.as_deref())
                            .map(|account| disconnect_button(account, false)),
                    ),
            )
    }

    /// The client of Google, as typed.
    fn drive_fields(&self) -> Div {
        let field = |label: &'static str, input: Input| {
            v_flex()
                .flex_1()
                .min_w(px(220.))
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
        h_flex()
            .flex_wrap()
            .items_start()
            .gap_4()
            .child(field("Client ID", Input::new(&self.drive_id)))
            .child(field(
                "Client secret",
                Input::new(&self.drive_secret).mask_toggle(),
            ))
    }

    /// How to get the client of Google, its fields and the button that opens the sign-in.
    fn drive_steps(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let link = |id: &'static str, label: &'static str, url: &'static str| {
            Button::new(id)
                .glassy()
                .icon(IconName::ExternalLink)
                .label(label)
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        let connect = v_flex()
            .pt_2()
            .gap_4()
            .child(self.drive_fields())
            .children(match status.connecting {
                true => Some(waiting()),
                false => status
                    .error
                    .as_ref()
                    .map(|error| failure(error.to_string())),
            })
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .children(status.connecting.then(cancel_button))
                    .child(self.connect_button("Conectar", status, cx)),
            );
        body()
            .pt_3()
            .gap_0()
            .child(step(
                1,
                "Crie a credencial",
                "Com a conta do Drive que vai guardar os backups. Escolha o tipo Desktop app.",
                Some(link("drive-client", "Criar no Google", CLIENT_PAGE)),
                None,
            ))
            .child(step(
                2,
                "Ative a API do Drive",
                "No topo da página, escolha o projeto que o Google criou: personal-mode-app.",
                Some(link("drive-api", "Ativar", API_PAGE)),
                None,
            ))
            .child(step(
                3,
                "Cole os dois valores",
                "Guarde-os também: o secret só aparece uma vez, e um computador novo pede os dois.",
                None,
                Some(connect),
            ))
    }

    fn connect_button(
        &self,
        label: &'static str,
        status: &Status,
        cx: &mut Context<Self>,
    ) -> Button {
        let has_client = !self.drive_id.read(cx).value().trim().is_empty();
        let is_ready = AppState::get(cx).api().is_some();
        Button::new("drive-connect")
            .accented()
            .label(label)
            .loading(status.connecting)
            .disabled(status.connecting || !has_client || !is_ready)
            .on_click(cx.listener(|this, _, window, cx| this.connect_drive(window, cx)))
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
                    toast::warning("O catálogo está vazio. Não há o que enviar.", window, cx);
                }
                Ok(Err(error)) => notify_error(error.to_string(), window, cx),
                Err(error) => notify_error(error.to_string(), window, cx),
            })
            .ok();
        })
        .detach();
}

fn disconnect_button(account: &str, sending: bool) -> Button {
    let account = account.to_owned();
    Button::new("drive-disconnect")
        .glassy()
        .icon(IconName::Unplug)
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
        })
}

fn cancel_button() -> Button {
    Button::new("drive-cancel")
        .glassy()
        .label("Cancelar")
        .on_click(|_, _, _| drive().cancel_login())
}

/// What is under the line of Google Drive.
fn body() -> Div {
    v_flex().px(PAD).pt_1().pb(PAD).gap(PAD)
}

/// The state in a word, at the end of the line.
fn state_of(status: &Status) -> Div {
    let (label, tint) = match (&status.account, &status.error) {
        _ if status.connecting => ("Aguardando o login…", theme::ACCENT),
        _ if status.sending => ("Enviando…", theme::ACCENT),
        (Some(_), Some(Error::Expired)) => ("Acesso vencido", theme::DANGER),
        (_, Some(_)) => ("Com erro", theme::DANGER),
        (Some(_), None) => ("Conectado", theme::SUCCESS),
        (None, None) => ("Não conectado", theme::MUTED),
    };
    indicator(label, tint)
}

/// One thing to know of the backup: what it is, its value and what completes it.
fn fact(icon: IconName, label: &'static str, value: String, detail: String) -> Div {
    let quiet = |text: SharedString| {
        div()
            .truncate()
            .text_step(theme::CAPTION)
            .text_color(color(theme::MUTED))
            .child(text)
    };
    glass(v_flex())
        .flex_1()
        .min_w_0()
        .p(PAD)
        .gap_1()
        .rounded(theme::RADIUS)
        .child(
            h_flex()
                .gap_2()
                .text_color(color(theme::MUTED))
                .child(Icon::new(icon).size_4().flex_none())
                .child(quiet(label.into())),
        )
        .child(
            div()
                .truncate()
                .text_step(theme::LEAD)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::STRONG))
                .child(value),
        )
        .child(quiet(detail.into()))
}

/// A step of connecting: its number, joined by a line to the next, what to do and the button that takes
/// the user there. The last one has `rest` under it and no line.
fn step(
    number: usize,
    title: &'static str,
    about: &'static str,
    action: Option<Button>,
    rest: Option<Div>,
) -> Div {
    let is_last = rest.is_some();
    let rail = v_flex()
        .flex_none()
        .w(TILE)
        .items_center()
        .child(
            h_flex()
                .flex_none()
                .justify_center()
                .size(STEP)
                .rounded_full()
                .border_1()
                .border_color(accent_edge())
                .bg(accent_sheen())
                .text_step(theme::CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(theme::STRONG))
                .child(number.to_string()),
        )
        .when(!is_last, |this| {
            this.child(div().flex_1().my_1().w(theme::HAIRLINE).bg(accent_edge()))
        });
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(block_title(title))
        .child(
            div()
                .text_step(theme::CAPTION)
                .text_color(color(theme::MUTED))
                .child(about),
        );
    div().flex().items_stretch().gap(PAD).child(rail).child(
        v_flex()
            .flex_1()
            .min_w_0()
            .when(!is_last, |this| this.pb_5())
            .child(
                h_flex()
                    .items_start()
                    .gap_4()
                    .child(text)
                    .children(action.map(|action| div().flex_none().child(action))),
            )
            .children(rest),
    )
}

fn waiting() -> Div {
    said(
        theme::TEXT,
        IconName::ExternalLink,
        "Entre na sua conta na página que abriu no navegador.".into(),
    )
}

fn failure(text: String) -> Div {
    said(theme::DANGER, IconName::TriangleAlert, text)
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

/// "há 2 h" as "Há 2 h", where it stands alone.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    (chars.next()).map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// "Hoje às 18:28", or the date of an older day.
fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    let local = at.with_timezone(&chrono::Local);
    let (day, today) = (local.date_naive(), chrono::Local::now().date_naive());
    let day = format::recent_day(day, today).map_or_else(|| format::date(day), str::to_owned);
    format!("{day} às {}", local.format("%H:%M"))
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
            Some(Err(error)) => vec![failure(error.to_string()).into_any_element()],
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
                        .child(icon_tile(IconName::Monitor))
                        .child(names(when(copy.made_at()), details))
                        .children(copy.is_from_here().then(|| tag("Este computador")))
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
