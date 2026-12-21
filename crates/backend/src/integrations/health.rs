//! How each service answered lately. It outlives the clients, which are made again whenever the
//! settings are saved, so that saving the keys of one does not forget how the others went.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use chrono::Utc;
use uroboros_shared::{Service, ServiceHealth};

use crate::error::{Error, Result};

#[derive(Clone, Default)]
pub struct Health(Arc<Mutex<HashMap<Service, ServiceHealth>>>);

impl Health {
    /// Keeps how a call to `service` went. A service without its credentials did not fail: it was
    /// not asked.
    pub fn note<T>(&self, service: Service, result: &Result<T>) {
        let now = Utc::now();
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let health = all
            .entry(service)
            .or_insert_with(|| ServiceHealth::new(service));
        match result {
            Ok(_) => health.worked_at = Some(now),
            Err(Error::NotConfigured(_)) => {}
            Err(Error::Upstream { message, .. }) => {
                health.failed_at = Some(now);
                health.error = Some(message.clone());
            }
            Err(error) => {
                health.failed_at = Some(now);
                health.error = Some(error.to_string());
            }
        }
    }

    /// Forgets the services whose credentials changed: how they went says nothing of the new ones.
    pub fn forget(&self, services: &[Service]) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for service in services {
            all.remove(service);
        }
    }

    /// Every service asked since the app opened, in the order of [`Service`].
    pub fn all(&self) -> Vec<ServiceHealth> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut health: Vec<ServiceHealth> = all.values().cloned().collect();
        health.sort_by_key(|health| health.service);
        health
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_success_and_the_last_failure_apart() {
        let health = Health::default();
        health.note(Service::Steam, &Ok(()));
        assert!(!health.all()[0].is_failing());
        health.note::<()>(
            Service::Steam,
            &Err(Error::upstream("Steam", "HTTP 403 Forbidden")),
        );
        let steam = &health.all()[0];
        assert!(steam.is_failing());
        assert!(steam.worked_at.is_some());
        assert_eq!(steam.error.as_deref(), Some("HTTP 403 Forbidden"));
        health.note(Service::Steam, &Ok(()));
        assert!(!health.all()[0].is_failing());
    }

    #[test]
    fn a_service_without_credentials_was_not_asked() {
        let health = Health::default();
        health.note::<()>(Service::Deepl, &Err(Error::NotConfigured("DeepL")));
        assert_eq!(health.all()[0].failed_at, None);
        health.forget(&[Service::Deepl]);
        assert!(health.all().is_empty());
    }
}
