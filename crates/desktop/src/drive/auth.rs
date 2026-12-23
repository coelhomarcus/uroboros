//! Signing in to Google in the browser, as Google wants it of an app that runs on a computer: with
//! PKCE, and an answer that comes back to a port of this computer only, open just while the user
//! signs in. The client is of whoever uses the app, typed in the settings: the build has none.

use std::{net::Ipv4Addr, time::Duration};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};

use super::{Endpoints, Error, REQUEST_TIMEOUT, Result, read};
use crate::config;

/// Only the files this app made: it sees nothing else of the user's Drive.
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// What the keys are called in Credential Manager, apart from those of the integrations: together
/// they could pass the most one entry holds.
const SECRET: &str = "google-drive";
/// How long the user has to sign in.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// A browser opens connections it says nothing on.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Longer than any answer of Google.
const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// The client the user made on Google Cloud and, once signed in, what gives access to their Drive.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub client_id: String,
    pub client_secret: String,
    /// Empty until the user signs in, and again once they disconnect.
    pub refresh_token: String,
    /// The address of the account, to show.
    pub account: String,
}

impl Keys {
    /// Missing or unreadable, Drive is off.
    pub fn load() -> Self {
        config::load_secret(SECRET)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        config::save_secret(SECRET, &serde_json::to_vec(self)?)
    }

    pub fn is_connected(&self) -> bool {
        !self.refresh_token.is_empty()
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    /// Only the sign-in brings one.
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    scope: String,
}

/// A sign-in under way: the page to open is [`Login::url`], and [`Login::finish`] waits for it.
pub struct Login {
    listener: TcpListener,
    redirect: String,
    state: String,
    verifier: String,
    keys: Keys,
    pub url: String,
}

impl Login {
    pub async fn start(
        endpoints: &Endpoints,
        client_id: &str,
        client_secret: &str,
    ) -> Result<Self> {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let listener = port.map_err(|error| Error::Other(error.to_string()))?;
        let address = (listener.local_addr()).map_err(|error| Error::Other(error.to_string()))?;
        let redirect = format!("http://{address}");
        let (state, verifier) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let query = [
            ("client_id", client_id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("access_type", "offline"),
            // Without it, signing in again brings no refresh token.
            ("prompt", "consent"),
        ];
        let url = Url::parse_with_params(&endpoints.sign_in, query)
            .map_err(|error| Error::Other(error.to_string()))?;
        Ok(Self {
            listener,
            redirect,
            state,
            verifier,
            keys: Keys {
                client_id: client_id.to_owned(),
                client_secret: client_secret.to_owned(),
                ..Keys::default()
            },
            url: url.into(),
        })
    }

    /// Waits for the user to sign in, and answers the keys, without the name of the account, and a
    /// first access token.
    pub async fn finish(self, http: &Client, endpoints: &Endpoints) -> Result<(Keys, String)> {
        let code = tokio::time::timeout(LOGIN_TIMEOUT, self.code())
            .await
            .map_err(|_| Error::TimedOut)??;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &self.redirect),
            ("code_verifier", &self.verifier),
        ];
        let tokens = ask(http, endpoints, &self.keys, &form).await?;
        // The user can leave the permission out on the page of Google.
        if !tokens.scope.split(' ').any(|scope| scope == SCOPE) {
            return Err(Error::Denied);
        }
        if tokens.refresh_token.is_empty() {
            return Err(Error::Refused(
                "o login não trouxe um acesso duradouro".into(),
            ));
        }
        let keys = Keys {
            refresh_token: tokens.refresh_token,
            ..self.keys
        };
        Ok((keys, tokens.access_token))
    }

    /// Each connection is read on its own, so that one the browser leaves silent holds up nothing.
    async fn code(&self) -> Result<String> {
        let (sender, mut answers) = mpsc::channel(1);
        loop {
            tokio::select! {
                Some(answer) = answers.recv() => return answer,
                connection = self.listener.accept() => {
                    let Ok((stream, _)) = connection else { continue };
                    let (sender, state) = (sender.clone(), self.state.clone());
                    tokio::spawn(async move {
                        if let Some(answer) = receive(stream, &state).await {
                            sender.send(answer).await.ok();
                        }
                    });
                }
            }
        }
    }
}

/// Reads one request of the browser and tells the user what to do next, in plain text. None when it
/// is not the answer to this sign-in: an icon the browser wants, or another page trying its luck.
async fn receive(mut stream: TcpStream, state: &str) -> Option<Result<String>> {
    let mut request = Vec::new();
    let mut buffer = [0; 2048];
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        let read = tokio::time::timeout(READ_TIMEOUT, stream.read(&mut buffer));
        match read.await {
            Ok(Ok(count)) if count > 0 && request.len() < MAX_REQUEST_BYTES => {
                request.extend_from_slice(&buffer[..count]);
            }
            _ => return None,
        }
    }
    let answer = answer_in(&String::from_utf8_lossy(&request), state);
    let (status, text) = match &answer {
        Some(Ok(_)) => (
            "200 OK",
            "Login recebido. Pode fechar esta aba e voltar ao Uroboros.",
        ),
        Some(Err(_)) => (
            "200 OK",
            "O acesso não foi liberado. Pode fechar esta aba e voltar ao Uroboros.",
        ),
        None => ("404 Not Found", ""),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(response.as_bytes()).await.ok();
    stream.shutdown().await.ok();
    answer
}

/// The code in the first line of a request, or why there is none.
fn answer_in(request: &str, state: &str) -> Option<Result<String>> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let value = |name: &str| {
        (url.query_pairs())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if value("state")? != state {
        return None;
    }
    match (value("code"), value("error")) {
        (Some(code), None) => Some(Ok(code)),
        (_, Some(error)) if error != "access_denied" => Some(Err(Error::Refused(error))),
        _ => Some(Err(Error::Denied)),
    }
}

/// An access token for the next hour.
pub async fn refresh(http: &Client, endpoints: &Endpoints, keys: &Keys) -> Result<String> {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", keys.refresh_token.as_str()),
    ];
    Ok(ask(http, endpoints, keys, &form).await?.access_token)
}

/// Tells Google to forget the access. The user is disconnected here whatever it says.
pub async fn revoke(http: &Client, endpoints: &Endpoints, keys: &Keys) -> Result<()> {
    let request = http
        .post(&endpoints.revoke)
        .timeout(REQUEST_TIMEOUT)
        .form(&[("token", &keys.refresh_token)]);
    read(request.send().await?).await.map(drop)
}

async fn ask(
    http: &Client,
    endpoints: &Endpoints,
    keys: &Keys,
    form: &[(&str, &str)],
) -> Result<Tokens> {
    let mut form = form.to_vec();
    form.push(("client_id", &keys.client_id));
    // Google says a client of a computer may go without one.
    if !keys.client_secret.is_empty() {
        form.push(("client_secret", &keys.client_secret));
    }
    let request = http
        .post(&endpoints.token)
        .timeout(REQUEST_TIMEOUT)
        .form(&form);
    Ok(read(request.send().await?).await?.json().await?)
}

/// 32 random bytes, as text that goes in an address: long enough for PKCE.
fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| Error::Other(error.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_answer_to_its_own_sign_in() {
        let ask = |path: &str| answer_in(&format!("GET {path} HTTP/1.1\r\n\r\n"), "mine");
        assert_eq!(
            ask("/?state=mine&code=4%2F0A&scope=x"),
            Some(Ok("4/0A".into()))
        );
        assert_eq!(
            ask("/?state=mine&error=access_denied"),
            Some(Err(Error::Denied))
        );
        assert_eq!(ask("/?state=other&code=stolen"), None);
        assert_eq!(ask("/?code=stolen"), None);
        assert_eq!(ask("/favicon.ico"), None);
        assert_eq!(answer_in("POST /?state=mine&code=1 HTTP/1.1", "mine"), None);
    }
}
