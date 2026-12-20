//! The Android engine host (D62): opens the engine over the app's files folder, serves the
//! IPC socket the Dart side already speaks, and keeps the emulators' mirrors in step.
//! Plain Rust, so it runs in Linux tests. Spec: docs/specs/platforms/android.md §Engine host.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use lemusync_api::{Request, Response};
use lemusync_engine::{
    Engine, EngineEnv, EngineError, KdfParams, Locations, NoProcesses, SecretStore, Service,
    ServiceConfig, ServiceHandle, mirror_scope,
};
use lemusync_host::{Mirror, TreeFs};
use lemusync_ipc::Server;

use super::error::{FoldersReport, HostError};
use super::hooks::{Gate, HostHooks};
use super::{SecretsAdapter, TreeAdapter};
use crate::link;
use crate::native::{ForeignSecrets, ForeignTree};

/// Longest socket path the host binds (`sockaddr_un.sun_path` is 108 on Linux and Android).
const MAX_SOCKET_PATH: usize = 100;

pub(crate) struct Host {
    gate: Arc<Gate>,
    handle: ServiceHandle,
    files_dir: PathBuf,
    socket: PathBuf,
}

fn engine_err(e: &EngineError) -> HostError {
    match e {
        EngineError::Locked(_) => HostError::EngineLocked,
        EngineError::Secrets(_) | EngineError::SecretsUnavailable(_) => HostError::Secrets,
        _ => HostError::Config,
    }
}

fn mirror_for(
    files_dir: &Path,
    emulator: &str,
    tree: Arc<dyn TreeFs>,
) -> Result<Mirror, HostError> {
    let scope = mirror_scope(emulator).map_err(|e| engine_err(&e))?;
    let mirror_dir = files_dir.join("trees").join(emulator);
    let state_dir = files_dir.join("data/lemusync/mirror").join(emulator);
    std::fs::create_dir_all(&mirror_dir).map_err(|_| HostError::Config)?;
    std::fs::create_dir_all(&state_dir).map_err(|_| HostError::Config)?;
    Mirror::new(tree, mirror_dir, scope, state_dir).map_err(|_| HostError::Config)
}

impl Host {
    /// Opens the engine, recovers and pulls every tree, binds `<files_dir>/run/daemon.sock`
    /// and starts the service (no background work) and the serve loop.
    pub(crate) fn start(
        files_dir: &Path,
        secrets: Arc<dyn SecretStore>,
        trees: Vec<(String, Arc<dyn TreeFs>)>,
        kdf: KdfParams,
    ) -> Result<Self, HostError> {
        if !files_dir.is_absolute() {
            return Err(HostError::Config);
        }
        let rt = link::runtime().map_err(|_| HostError::Config)?;
        let env = EngineEnv {
            locations: Locations::android(files_dir),
            secrets,
            processes: Arc::new(NoProcesses),
            kdf,
        };
        let engine = Engine::open(env).map_err(|e| engine_err(&e))?;
        let gate = Arc::new(Gate::default());
        for (emulator, tree) in trees {
            let mirror = match mirror_for(files_dir, &emulator, tree) {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("tree {emulator} skipped: {e}");
                    continue;
                }
            };
            // Interrupted Apply first, then the pull. A folder that fails now (revoked grant)
            // must not keep the app from starting: the next pull reports it.
            if let Err(e) = mirror.recover().and_then(|_| mirror.pull()) {
                tracing::warn!("mirror {emulator} not ready: {:?}", e.kind());
            }
            gate.set(&emulator, Arc::new(mirror));
        }
        let socket = files_dir.join("run/daemon.sock");
        // `sun_path` holds about 108 bytes; stay clear of the limit.
        if socket.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(HostError::BindFailed);
        }
        let _entered = rt.enter();
        let server = Server::bind(&socket).map_err(|_| HostError::BindFailed)?;
        let (service, handle) = Service::new(
            engine,
            ServiceConfig {
                background: false,
                ..ServiceConfig::default()
            },
        );
        // The thread owns the engine; it ends when the process does.
        drop(service.spawn().map_err(|_| HostError::Config)?);
        let (quit, _) = tokio::sync::mpsc::channel(1);
        rt.spawn(lemusync_host::serve(
            server,
            handle.clone(),
            Arc::new(HostHooks(gate.clone())),
            quit,
        ));
        Ok(Self {
            gate,
            handle,
            files_dir: files_dir.to_owned(),
            socket,
        })
    }

    /// Stores the tree, creates its mirror, pulls, then grants the mirror folder (the user
    /// picked the emulator's folder: B2).
    pub(crate) async fn add_tree(
        &self,
        emulator: &str,
        tree: Arc<dyn TreeFs>,
    ) -> Result<(), HostError> {
        let mirror = Arc::new(mirror_for(&self.files_dir, emulator, tree)?);
        let dir = self.files_dir.join("trees").join(emulator);
        self.gate.pull_once(mirror.clone()).await?;
        let granted = self
            .handle
            .call(Request::GrantAdd {
                path: dir.to_string_lossy().into_owned(),
            })
            .await;
        match granted {
            // Registered only now: a refused grant leaves no half-added folder.
            Response::Path(_) => {
                self.gate.set(emulator, mirror);
                Ok(())
            }
            _ => Err(HostError::Config),
        }
    }

    pub(crate) async fn pending(&self) -> Result<u32, HostError> {
        self.gate.pending().await
    }

    pub(crate) async fn apply(&self) -> Result<FoldersReport, HostError> {
        self.gate.apply().await
    }

    #[cfg(all(test, unix))]
    pub(crate) fn socket(&self) -> &Path {
        &self.socket
    }
}

static HOST: OnceLock<Host> = OnceLock::new();
static STARTING: Mutex<()> = Mutex::new(());

/// The running host, once `host_start` succeeded.
pub(crate) fn hosted() -> Option<&'static Host> {
    HOST.get()
}

fn adapt(trees: HashMap<String, Arc<dyn ForeignTree>>) -> Vec<(String, Arc<dyn TreeFs>)> {
    trees
        .into_iter()
        .map(|(k, t)| (k, Arc::new(TreeAdapter::new(t)) as Arc<dyn TreeFs>))
        .collect()
}

/// `host_start` for Kotlin. Idempotent: a second call does nothing.
pub(crate) fn start_global(
    files_dir: &str,
    secrets: Arc<dyn ForeignSecrets>,
    trees: HashMap<String, Arc<dyn ForeignTree>>,
    kdf: KdfParams,
) -> Result<(), HostError> {
    let _one_at_a_time = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if HOST.get().is_some() {
        return Ok(());
    }
    let host = Host::start(
        Path::new(files_dir),
        Arc::new(SecretsAdapter::new(secrets)),
        adapt(trees),
        kdf,
    )?;
    // Set before the host: nothing asks `default_socket` until `host_start` returned.
    let _ = link::HOSTED.set(host.socket.clone());
    let _ = link::HOSTED_ART_ROOT.set(lemusync_engine::art_root_of(&Locations::android(
        Path::new(files_dir),
    )));
    let _ = HOST.set(host);
    Ok(())
}

/// `host_add_tree` for Kotlin.
pub(crate) fn add_tree_global(emulator: &str, tree: Arc<dyn ForeignTree>) -> Result<(), HostError> {
    let host = hosted().ok_or(HostError::Config)?;
    let rt = link::runtime().map_err(|_| HostError::Config)?;
    rt.block_on(host.add_tree(emulator, Arc::new(TreeAdapter::new(tree))))
}

#[cfg(all(test, unix))]
mod tests;
