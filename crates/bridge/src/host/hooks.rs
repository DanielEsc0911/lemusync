//! The host's locking: one mutex orders every mirror pull and Apply against the engine work of
//! requests that touch saves (D62, D63). `before` takes the lock, pulls every tree and keeps the
//! guard; `after` releases it, so the engine call in between never overlaps a pull or an Apply.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use lemusync_api::Request;
use lemusync_host::{HookFuture, Hooks, Mirror};
use tokio::sync::OwnedMutexGuard;

use super::error::{FoldersReport, HostError};

#[derive(Default)]
pub(crate) struct Gate {
    lock: Arc<tokio::sync::Mutex<()>>,
    mirrors: Mutex<BTreeMap<String, Arc<Mirror>>>,
    /// The guard of the request in flight, with the address of its `Request` (the same
    /// reference reaches `before` and `after`). `after` of a request whose `before` timed out
    /// finds a different key and releases nothing.
    held: Mutex<Option<(usize, OwnedMutexGuard<()>)>>,
}

fn plain<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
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
    /// and skipped: a revoked grant must not stop the others.
    async fn pull_all(&self, guard: OwnedMutexGuard<()>) -> Option<OwnedMutexGuard<()>> {
        let mirrors = self.all();
        // The guard travels into the blocking task: if this future is dropped (hook timeout)
        // the pull still finishes before anything else gets the lock.
        tokio::task::spawn_blocking(move || {
            for (emulator, m) in mirrors {
                match m.pull() {
                    Ok(r) if r.failed.is_empty() => {}
                    Ok(r) => tracing::warn!("pull {emulator}: {} files failed", r.failed.len()),
                    Err(e) => tracing::warn!("pull {emulator} failed: {:?}", e.kind()),
                }
            }
            guard
        })
        .await
        .ok()
    }

    /// Registers `mirror` after one pull, under the lock. A failed pull is an error, so the
    /// caller never registers a folder it cannot read.
    pub(crate) async fn add(&self, emulator: &str, mirror: Arc<Mirror>) -> Result<(), HostError> {
        let guard = self.lock.clone().lock_owned().await;
        let m = mirror.clone();
        let (_guard, pulled) = tokio::task::spawn_blocking(move || {
            let r = m.pull();
            (guard, r)
        })
        .await
        .map_err(|_| HostError::Tree)?;
        pulled.map_err(|_| HostError::Tree)?;
        self.set(emulator, mirror);
        Ok(())
    }

    /// Files waiting for the emulator's folder, over every tree.
    pub(crate) async fn pending(&self) -> Result<u32, HostError> {
        let guard = self.lock.clone().lock_owned().await;
        let mirrors = self.all();
        let (_guard, total) = tokio::task::spawn_blocking(move || {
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
            let mut ok = true;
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
                        ok = false;
                    }
                }
            }
            (guard, ok.then_some(total))
        })
        .await
        .map_err(|_| HostError::Tree)?;
        report.ok_or(HostError::Tree)
    }
}

/// The hooks `lemusync_host::serve` runs around requests that touch saves.
pub(crate) struct HostHooks(pub(crate) Arc<Gate>);

fn key(req: &Request) -> usize {
    std::ptr::from_ref(req) as usize
}

impl Hooks for HostHooks {
    fn before<'a>(&'a self, req: &'a Request) -> HookFuture<'a> {
        Box::pin(async move {
            let guard = self.0.lock.clone().lock_owned().await;
            if let Some(guard) = self.0.pull_all(guard).await {
                *plain(&self.0.held) = Some((key(req), guard));
            }
        })
    }

    fn after<'a>(&'a self, req: &'a Request) -> HookFuture<'a> {
        Box::pin(async move {
            let mut held = plain(&self.0.held);
            if held.as_ref().is_some_and(|(k, _)| *k == key(req)) {
                *held = None;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // tests: a failure here is a failed test

    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn apply_waits_for_the_request_in_flight() {
        let gate = Arc::new(Gate::default());
        let hooks = HostHooks(gate.clone());
        let req = Request::Scan;
        hooks.before(&req).await;
        let g = gate.clone();
        let apply = tokio::spawn(async move { g.apply().await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!apply.is_finished(), "apply must wait for the engine call");
        hooks.after(&req).await;
        let done = tokio::time::timeout(Duration::from_secs(5), apply).await;
        assert!(done.unwrap().unwrap().is_ok());
    }

    #[tokio::test]
    async fn a_second_request_waits_for_the_first() {
        let gate = Arc::new(Gate::default());
        let hooks = Arc::new(HostHooks(gate));
        let first = Request::Scan;
        hooks.before(&first).await;
        let h = hooks.clone();
        let second = tokio::spawn(async move {
            let r = Request::Scan;
            h.before(&r).await;
            h.after(&r).await;
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!second.is_finished());
        hooks.after(&first).await;
        tokio::time::timeout(Duration::from_secs(5), second)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn an_after_that_is_not_ours_releases_nothing() {
        let gate = Arc::new(Gate::default());
        let hooks = HostHooks(gate.clone());
        let mine = Request::Scan;
        hooks.before(&mine).await;
        // A request whose `before` timed out reaches `after` with its own address.
        let stray = Request::Scan;
        hooks.after(&stray).await;
        let g = gate.clone();
        let apply = tokio::spawn(async move { g.apply().await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!apply.is_finished());
        hooks.after(&mine).await;
        tokio::time::timeout(Duration::from_secs(5), apply)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
