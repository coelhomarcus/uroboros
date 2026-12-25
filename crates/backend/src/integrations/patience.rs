//! What a provider that is asked too much answers, `429 Too Many Requests`, is not a failure yet: it
//! says to wait. So the request waits as long as it says, and is sent again.

use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::{
    RequestBuilder, Response, StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};

/// The longest a request waits in all, for the user may be looking at a page that needs it.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);
/// For what nobody is waiting for. Some count what they are asked by the minute.
pub(super) const BACKGROUND: Duration = Duration::from_secs(65);
/// How many times a request is sent, the first one included.
const TRIES: u32 = 3;
/// Before the second time, when the provider does not say. The next one waits twice as long.
const FIRST_WAIT: Duration = Duration::from_secs(2);

pub(super) trait Patient {
    /// Sends the request, again when the provider asks to wait and it is worth waiting.
    async fn send_patiently(self) -> reqwest::Result<Response>;
}

impl Patient for RequestBuilder {
    async fn send_patiently(self) -> reqwest::Result<Response> {
        send_within(self, PATIENCE).await
    }
}

/// Sends a request, waiting no longer than `patience` in all. What it gives up on is the last answer.
pub(super) async fn send_within(
    mut request: RequestBuilder,
    patience: Duration,
) -> reqwest::Result<Response> {
    let mut left = patience;
    let mut tries = 1;
    loop {
        let again = request.try_clone();
        let response = request.send().await?;
        if response.status() != StatusCode::TOO_MANY_REQUESTS || tries == TRIES {
            return Ok(response);
        }
        let wait = asked_wait(response.headers(), Utc::now())
            .unwrap_or_else(|| FIRST_WAIT * 2u32.pow(tries - 1));
        let (Some(next), Some(rest)) = (again, left.checked_sub(wait)) else {
            return Ok(response);
        };
        // Only the host: some take the credential in the address.
        let host = response.url().host_str().unwrap_or_default().to_owned();
        tracing::info!(%host, ?wait, "asked too much, waiting to try again");
        // The connection is not kept busy meanwhile.
        drop(response);
        tokio::time::sleep(wait).await;
        (request, left) = (next, rest);
        tries += 1;
    }
}

/// How long the provider says to wait: in seconds, or until a time.
fn asked_wait(headers: &HeaderMap, now: DateTime<Utc>) -> Option<Duration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let until = DateTime::parse_from_rfc2822(value).ok()?;
    // Past already: at once.
    Some((until.to_utc() - now).to_std().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_as_long_as_it_is_told_to() {
        let now = "2026-12-24T12:00:00Z".parse().unwrap();
        let wait = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(RETRY_AFTER, value.parse().unwrap());
            asked_wait(&headers, now)
        };
        assert_eq!(wait("30"), Some(Duration::from_secs(30)));
        assert_eq!(
            wait("Thu, 24 Dec 2026 12:00:45 GMT"),
            Some(Duration::from_secs(45))
        );
        assert_eq!(wait("Thu, 24 Dec 2026 11:00:00 GMT"), Some(Duration::ZERO));
        assert_eq!(wait("soon"), None);
        assert_eq!(asked_wait(&HeaderMap::new(), now), None);
    }
}
