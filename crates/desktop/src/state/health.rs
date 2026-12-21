//! Whether each service works, as the backend saw it answer, and the checks the user asks for.

use gpui_kit::Context;
use uroboros_shared::Service;

use super::{AppState, flatten};

impl AppState {
    /// Reads again how the services answered: syncs and searches change it in the background.
    pub fn load_health(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let request = api.spawn(|api| api.integration_health());
        cx.spawn(async move |this, cx| {
            let Ok(health) = flatten(request.await) else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.health != health {
                    this.health = health;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Asks each of `services` whether it works, all at once. One already being asked is not
    /// asked twice.
    pub fn check_services(&mut self, services: Vec<Service>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        for service in services {
            if !self.checking.insert(service) {
                continue;
            }
            let request = api.spawn(move |api| api.check_integration(service));
            cx.spawn(async move |this, cx| {
                let health = flatten(request.await);
                this.update(cx, |this, cx| {
                    this.checking.remove(&service);
                    // A failure of the service is in the health; an error here is of the request.
                    if let Ok(health) = health {
                        this.health = health;
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }
}
