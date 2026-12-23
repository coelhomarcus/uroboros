//! The catalogue and the providers, run inside the desktop app.
//!
//! The data lives in a SQLite file on this computer. The desktop asks for it through the routes of
//! [`routes`], answered in memory by [`Backend::call`].

pub mod config;
pub mod db;
pub mod error;
pub mod integrations;
pub mod matching;
pub mod routes;
pub mod showcase;
pub mod sync;

use std::path::Path;

/// What a caller needs to build the requests of [`Backend::call`].
pub use axum::http;

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt as _;

use crate::{
    config::ProviderSettings,
    db::Db,
    integrations::Endpoints,
    routes::{AppState, Providers},
};

#[derive(Clone)]
pub struct Backend {
    state: AppState,
    router: Router,
    boxes_enabled: tokio::sync::watch::Sender<bool>,
    /// The settings the clients were made with, to tell which services the next ones change.
    settings: std::sync::Arc<std::sync::Mutex<ProviderSettings>>,
}

impl Backend {
    /// Opens the catalogue at `database`, creating and migrating it as needed.
    pub async fn open(database: &Path, settings: &ProviderSettings) -> anyhow::Result<Self> {
        let db = Db::open(database).await?;
        let providers = Providers::new(settings.credentials(), Endpoints::default())?;
        let backend = Self::new(db, providers);
        *backend.lock_settings() = settings.clone();
        Ok(backend)
    }

    pub fn new(db: Db, providers: Providers) -> Self {
        let state = AppState {
            db,
            providers,
            syncs: sync::Running::default(),
            boxes_read: tokio::sync::watch::Sender::new(sync::BoxIndex::default()),
            synced: tokio::sync::watch::Sender::new(()),
        };
        Self {
            router: routes::router(state.clone()),
            boxes_enabled: tokio::sync::watch::Sender::new(false),
            settings: std::sync::Arc::default(),
            state,
        }
    }

    fn lock_settings(&self) -> std::sync::MutexGuard<'_, ProviderSettings> {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// Answers one request to the routes, such as `GET /api/library`.
    pub async fn call(&self, request: Request<Body>) -> (StatusCode, Bytes) {
        let response = match self.router.clone().oneshot(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        };
        let status = response.status();
        match to_bytes(response.into_body(), usize::MAX).await {
            Ok(body) => (status, body),
            Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Bytes::new()),
        }
    }

    /// The current phase and the last successful read, including for late subscribers.
    pub fn boxes_read(&self) -> tokio::sync::watch::Receiver<sync::BoxIndex> {
        self.state.boxes_read.subscribe()
    }

    /// Changes when the scheduled sync wrote to the catalogue, or learned that a sign-in expired or
    /// works again: whoever shows them has to read them again.
    pub fn synced(&self) -> tokio::sync::watch::Receiver<()> {
        self.state.synced.subscribe()
    }

    /// Takes the settings the user saved, from the next request on.
    pub fn reconfigure(&self, settings: &ProviderSettings) -> error::Result<()> {
        let mut current = self.lock_settings();
        let changed = current.changed(settings);
        self.state
            .providers
            .reconfigure(settings.credentials(), &changed)?;
        *current = settings.clone();
        Ok(())
    }

    /// Remember the preference even if the scheduler hasn't started yet.
    pub fn enable_boxes(&self, enabled: bool) {
        self.boxes_enabled.send_if_modified(|value| {
            let changed = *value != enabled;
            *value = enabled;
            changed
        });
    }

    /// Online supplements are only requested for a game the user opens.
    pub async fn additional_boxes(&self, id: i64) -> Vec<uroboros_shared::BoxArt> {
        let mut enabled = self.boxes_enabled.subscribe();
        if !*enabled.borrow_and_update() {
            return vec![];
        }
        let Ok(game) = self.state.db.game(id).await else {
            return vec![];
        };
        let Some(system) = game.data.platform.as_deref() else {
            return vec![];
        };
        let providers = self.state.integrations();
        let mut editions = tokio::select! {
            biased;
            _=enabled.changed()=>return vec![],
            boxes=providers.additional_boxes(&game.data.title,system)=>boxes,
        };
        if game.data.cover_explicit {
            for art in &mut editions {
                art.front.explicit = true;
                for image in [
                    &mut art.back,
                    &mut art.spine,
                    &mut art.disc,
                    &mut art.cart_front,
                    &mut art.cart_back,
                ]
                .into_iter()
                .flatten()
                {
                    image.explicit = true;
                }
            }
        }
        editions
    }

    /// Account syncs are independent of the optional 3D index.
    pub async fn run_syncs(self) {
        tokio::join!(
            sync::run(self.state.clone()),
            sync::run_boxes(self.state, self.boxes_enabled.subscribe()),
        );
    }
}
