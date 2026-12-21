use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::Mutex;

use super::failure::UpstreamError;
use super::upstream::Upstream;
use crate::config;
use crate::wiring::{wire_server, WireError};

/// Every server the config declares when the gateway started, each resolved
/// on its first request.
///
/// Resolving can mean reading a secrets backend and talking to an OAuth
/// provider, so a server nobody asks for costs nothing and one whose backend
/// is down fails alone. A failure is not kept: the next request tries again,
/// which is what makes `trg mcp auth login` take effect without a restart.
pub(super) struct Upstreams {
    config_path: PathBuf,
    client: reqwest::Client,
    slots: HashMap<String, Mutex<Option<Arc<Upstream>>>>,
}

impl Upstreams {
    pub(super) fn new(config_path: PathBuf, client: reqwest::Client, names: impl IntoIterator<Item = String>) -> Self {
        Self {
            config_path,
            client,
            slots: names.into_iter().map(|name| (name, Mutex::new(None))).collect(),
        }
    }

    #[cfg(test)]
    pub(super) fn resolved(servers: impl IntoIterator<Item = (String, Upstream)>, unresolved: &[&str]) -> Self {
        let mut slots: HashMap<String, Mutex<Option<Arc<Upstream>>>> = servers
            .into_iter()
            .map(|(name, upstream)| (name, Mutex::new(Some(Arc::new(upstream)))))
            .collect();
        for name in unresolved {
            slots.insert((*name).to_owned(), Mutex::new(None));
        }
        Self {
            config_path: PathBuf::new(),
            client: reqwest::Client::new(),
            slots,
        }
    }

    #[cfg(test)]
    /// Each configured name and whether it has been resolved yet, by name.
    pub(super) fn state(&self) -> Vec<(&str, bool)> {
        let mut state: Vec<_> = self
            .slots
            .iter()
            .map(|(name, slot)| (name.as_str(), slot.try_lock().is_ok_and(|slot| slot.is_some())))
            .collect();
        state.sort();
        state
    }

    /// `None` for a name the config does not declare.
    pub(super) async fn get(&self, name: &str) -> Option<Result<Arc<Upstream>, UpstreamError>> {
        let slot = self.slots.get(name)?;
        // Held while resolving, so requests that arrive together wait for one
        // resolution instead of each starting their own.
        let mut slot = slot.lock().await;
        if let Some(upstream) = slot.as_ref() {
            return Some(Ok(Arc::clone(upstream)));
        }
        let resolved = self.resolve(name).await.map(Arc::new);
        if let Ok(upstream) = &resolved {
            *slot = Some(Arc::clone(upstream));
        }
        Some(resolved)
    }

    /// Forgets `upstream` so the next request resolves the server again, unless
    /// a newer resolution has already replaced it.
    pub(super) async fn evict(&self, name: &str, upstream: &Arc<Upstream>) {
        let Some(slot) = self.slots.get(name) else {
            return;
        };
        let mut slot = slot.lock().await;
        if slot.as_ref().is_some_and(|held| Arc::ptr_eq(held, upstream)) {
            *slot = None;
        }
    }

    async fn resolve(&self, name: &str) -> Result<Upstream, UpstreamError> {
        let pending = config::load_mcp(&self.config_path, name).map_err(|e| Box::new(WireError::from(e)))?;
        let ctx = wire_server(name.to_owned(), pending, true).await?;
        Upstream::connect(&ctx, self.client.clone()).await
    }
}
