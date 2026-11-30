//! The host's locking: one mutex orders every mirror pull and Apply against the engine work of
//! requests that touch saves (D62, D63). `before` takes the lock, pulls every tree and hands the
//! guard back as the request's ticket; serve keeps it on the connection task until `after`, so
//! the lock cannot leak and the engine never runs without it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use lemusync_api::{ErrorBody, Request, Response};
use lemusync_host::{BeforeFuture, HookFuture, Hooks, Mirror, Ticket};
use tokio::sync::OwnedMutexGuard;

use super::error::{FoldersReport, HostError};

#[derive(Default)]
pub(crate) struct Gate {
    lock: Arc<tokio::sync::Mutex<()>>,
    mirrors: Mutex<BTreeMap<String, Arc<Mirror>>>,
}

fn plain<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pull_trees(mirrors: &[(String, Arc<Mirror>)]) {
    for (emulator, m) in mirrors {
        match m.pull() {
            Ok(r) if r.failed.is_empty() => {}
            Ok(r) => tracing::warn!("pull {emulator}: {} files failed", r.failed.len()),
            Err(e) => tracing::warn!("pull {emulator} failed: {:?}", e.kind()),
        }
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Gate {
    pub(crate) fn set(&self, emulator: &str, mirror: Arc<Mirror>) {
        plain(&self.mirrors).insert(emulator.to_owned(), mirror);
    }

    fn all(&self) -> Vec<(String, Arc<Mirror>)> {
        plain(&self.mirrors)
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Pulls every tree while holding `guard`; hands the guard back. A failing tree is logged
    /// and skipped (its paths are just stale): a revoked grant must not stop the others. Only a
    /// panic in the pull is an error.
    async fn pull_all(&self, guard: OwnedMutexGuard<()>) -> Result<OwnedMutexGuard<()>, HostError> {
        let mirrors = self.all();
        // The guard travels into the blocking task and back out: if the caller is dropped
        // (timeout) the pull still finishes before anything else gets the lock.
        tokio::task::spawn_blocking(move || {
            pull_trees(&mirrors);
            guard
        })
        .await
        .map_err(|_| HostError::Tree)
    }

    /// One pull of `mirror` under the lock. A failed pull is an error, so the caller never
    /// registers a folder it cannot read.
    pub(crate) async fn pull_once(&self, mirror: Arc<Mirror>) -> Result<(), HostError> {
        let guard = self.lock.clone().lock_owned().await;
        let m = mirror.clone();
        let (_guard, pulled) = tokio::task::spawn_blocking(move || {
            let r = m.pull();
            (guard, r)
        })
        .await
        .map_err(|_| HostError::Tree)?;
        pulled.map(|_| ()).map_err(|_| HostError::Tree)
    }

    /// Files waiting for the emulator's folder, over every tree.
    pub(crate) async fn pending(&self) -> Result<u32, HostError> {
        let guard = self.lock.clone().lock_owned().await;
        let mirrors = self.all();
        let (_guard, total) = tokio::task::spawn_blocking(move || {
            // Pull first so the count is current.
            pull_trees(&mirrors);
            let mut n = 0usize;
            let mut ok = true;
            for (_, m) in mirrors {
                match m.pending() {
                    Ok(p) => n += p.len(),
                    Err(_) => ok = false,
                }
            }
            (guard, ok.then_some(n))
        })
        .await
        .map_err(|_| HostError::Tree)?;
        total.map(count).ok_or(HostError::Tree)
    }

    /// Pulls, then writes the mirror into every tree. Waits for the request in flight to finish.
    pub(crate) async fn apply(&self) -> Result<FoldersReport, HostError> {
        let guard = self.lock.clone().lock_owned().await;
        let mirrors = self.all();
        let (_guard, report) = tokio::task::spawn_blocking(move || {
            let mut total = FoldersReport::default();
            let tried = mirrors.len();
            for (emulator, m) in mirrors {
                // Apply needs a fresh pull: it only writes where the folder still has the
                // baseline's bytes, and a pull reports what the emulator changed meanwhile.
                match m.pull().and_then(|pulled| m.apply().map(|r| (pulled, r))) {
                    Ok((pulled, r)) => {
                        total.kept_emulator += count(pulled.kept_emulator.len());
                        total.skipped += count(pulled.failed.len());
                        total.applied += count(r.applied.len());
                        total.skipped += count(r.failed.len());
                        total.kept_emulator += count(r.kept_emulator.len());
                    }
                    Err(e) => {
                        tracing::warn!("apply {emulator} failed: {:?}", e.kind());
                        total.failed_trees += 1;
                    }
                }
            }
            let all_failed = tried > 0 && total.failed_trees >= count(tried);
            (guard, (!all_failed).then_some(total))
        })
        .await
        .map_err(|_| HostError::Tree)?;
        report.ok_or(HostError::Tree)
    }
}

/// The hooks `lemusync_host::serve` runs around requests that touch saves.
pub(crate) struct HostHooks(pub(crate) Arc<Gate>);

impl Hooks for HostHooks {
    fn before<'a>(&'a self, _: &'a Request) -> BeforeFuture<'a> {
        Box::pin(async move {
            let guard = self.0.lock.clone().lock_owned().await;
            match self.0.pull_all(guard).await {
                Ok(guard) => Ok(Some(Box::new(guard) as Ticket)),
                Err(_) => Err(Response::Error(ErrorBody {
                    code: "busy".to_owned(),
                    message: "the emulator folders could not be read".to_owned(),
                    detail: None,
                })),
            }
        })
    }

    fn after<'a>(&'a self, _: &'a Request, ticket: Option<Ticket>) -> HookFuture<'a> {
        Box::pin(async move { drop(ticket) })
    }

    fn allows_shutdown(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

    use std::time::Duration;

    use super::*;

    async fn enter(hooks: &HostHooks, req: &Request) -> Option<Ticket> {
        hooks.before(req).await.ok().unwrap()
    }

    #[tokio::test]
    async fn apply_waits_for_the_request_in_flight() {
        let gate = Arc::new(Gate::default());
        let hooks = HostHooks(gate.clone());
        let req = Request::Scan;
        let ticket = enter(&hooks, &req).await;
        let g = gate.clone();
        let apply = tokio::spawn(async move { g.apply().await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!apply.is_finished(), "apply must wait for the engine call");
        hooks.after(&req, ticket).await;
        let done = tokio::time::timeout(Duration::from_secs(5), apply).await;
        assert!(done.unwrap().unwrap().is_ok());
    }

    #[tokio::test]
    async fn a_second_request_waits_for_the_first() {
        let gate = Arc::new(Gate::default());
        let hooks = Arc::new(HostHooks(gate));
        let first = Request::Scan;
        let ticket = enter(&hooks, &first).await;
        let h = hooks.clone();
        let second = tokio::spawn(async move {
            let r = Request::Scan;
            let t = enter(&h, &r).await;
            h.after(&r, t).await;
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!second.is_finished());
        hooks.after(&first, ticket).await;
        tokio::time::timeout(Duration::from_secs(5), second)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn a_dropped_ticket_frees_the_lock() {
        let gate = Arc::new(Gate::default());
        let hooks = HostHooks(gate.clone());
        let req = Request::Scan;
        // A request that panicked or lost its connection: the ticket is just dropped.
        drop(enter(&hooks, &req).await);
        let done = tokio::time::timeout(Duration::from_secs(5), gate.apply()).await;
        assert!(done.unwrap().is_ok());
    }

    #[tokio::test]
    async fn a_before_that_times_out_does_not_release_the_lock_early() {
        let gate = Arc::new(Gate::default());
        let hooks = HostHooks(gate.clone());
        let req = Request::Scan;
        let held = enter(&hooks, &req).await;
        // A second before cannot get the lock: it times out, and the first stays protected.
        let second = tokio::time::timeout(Duration::from_millis(50), hooks.before(&req)).await;
        assert!(second.is_err());
        let g = gate.clone();
        let apply = tokio::spawn(async move { g.apply().await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!apply.is_finished());
        drop(held);
        tokio::time::timeout(Duration::from_secs(5), apply)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }

    #[test]
    fn the_host_refuses_shutdown() {
        assert!(!HostHooks(Arc::new(Gate::default())).allows_shutdown());
    }
}
