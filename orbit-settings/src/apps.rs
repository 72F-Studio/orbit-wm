// SPDX-License-Identifier: GPL-3.0-only

//! The app IDs of open windows, so a window rule can be added with a click
//! instead of typing an ID nobody knows.
//!
//! Runs a small Wayland client on its own thread, listening to the toplevel
//! list, and sends the sorted, de-duplicated IDs whenever they change.

use cctk::{
    sctk::{
        self,
        reexports::{calloop, calloop_wayland_source::WaylandSource, client as wayland_client},
        registry::{ProvidesRegistryState, RegistryState},
    },
    toplevel_info::{ToplevelInfoHandler, ToplevelInfoState},
    wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1,
    workspace::{WorkspaceHandler, WorkspaceState},
};
use cosmic::iced::{
    Subscription,
    futures::{SinkExt, channel::mpsc, executor::block_on},
    stream,
};
use std::os::{
    fd::{FromRawFd, RawFd},
    unix::net::UnixStream,
};
use wayland_client::{Connection, QueueHandle, globals::registry_queue_init};

#[derive(Debug, Clone)]
pub enum AppsUpdate {
    Open(Vec<String>),
    /// The list couldn't be read. Adding by typing an ID still works.
    Unavailable(String),
}

pub fn open_apps() -> Subscription<AppsUpdate> {
    Subscription::run_with(std::any::TypeId::of::<AppsUpdate>(), |_| {
        stream::channel(8, move |mut output: mpsc::Sender<AppsUpdate>| async move {
            let (tx, mut rx) = mpsc::channel(8);
            if let Err(err) = spawn(tx) {
                let _ = output.send(AppsUpdate::Unavailable(err)).await;
                return;
            }
            use cosmic::iced::futures::StreamExt;
            while let Some(update) = rx.next().await {
                if output.send(update).await.is_err() {
                    return;
                }
            }
        })
    })
}

fn spawn(tx: mpsc::Sender<AppsUpdate>) -> Result<(), String> {
    // Applets get a privileged socket from the panel when one is set up.
    let socket = std::env::var("X_PRIVILEGED_WAYLAND_SOCKET")
        .ok()
        .and_then(|fd| fd.parse::<RawFd>().ok())
        .map(|fd| unsafe { UnixStream::from_raw_fd(fd) });
    let conn = match socket {
        Some(socket) => Connection::from_socket(socket),
        None => Connection::connect_to_env(),
    }
    .map_err(|e| format!("connect: {e}"))?;

    std::thread::spawn(move || {
        let mut tx = tx;
        let result = (|| -> Result<(), String> {
            let mut event_loop =
                calloop::EventLoop::<State>::try_new().map_err(|e| format!("event loop: {e}"))?;
            let (globals, event_queue) =
                registry_queue_init(&conn).map_err(|e| format!("registry: {e}"))?;
            let qhandle = event_queue.handle();
            WaylandSource::new(conn, event_queue)
                .insert(event_loop.handle())
                .map_err(|e| format!("wayland source: {e}"))?;
            let registry_state = RegistryState::new(&globals);
            let mut state = State {
                workspace_state: WorkspaceState::new(&registry_state, &qhandle),
                toplevel_info_state: ToplevelInfoState::new(&registry_state, &qhandle),
                registry_state,
                tx: tx.clone(),
                last: Vec::new(),
            };
            loop {
                event_loop
                    .dispatch(None, &mut state)
                    .map_err(|e| format!("dispatch: {e}"))?;
            }
        })();
        if let Err(err) = result {
            tracing::error!(%err, "Open app list stopped");
            let _ = block_on(tx.send(AppsUpdate::Unavailable(err)));
        }
    });
    Ok(())
}

struct State {
    registry_state: RegistryState,
    workspace_state: WorkspaceState,
    toplevel_info_state: ToplevelInfoState,
    tx: mpsc::Sender<AppsUpdate>,
    last: Vec<String>,
}

impl State {
    fn report(&mut self) {
        let mut ids: Vec<String> = self
            .toplevel_info_state
            .toplevels()
            .map(|info| info.app_id.clone())
            .filter(|id| !id.is_empty())
            .collect();
        ids.sort_by_key(|id| id.to_lowercase());
        ids.dedup();
        if ids != self.last {
            self.last = ids.clone();
            let _ = block_on(self.tx.send(AppsUpdate::Open(ids)));
        }
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    sctk::registry_handlers![];
}

impl WorkspaceHandler for State {
    fn workspace_state(&mut self) -> &mut WorkspaceState {
        &mut self.workspace_state
    }

    fn done(&mut self) {}
}

impl ToplevelInfoHandler for State {
    fn toplevel_info_state(&mut self) -> &mut ToplevelInfoState {
        &mut self.toplevel_info_state
    }

    fn new_toplevel(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _toplevel: &ExtForeignToplevelHandleV1,
    ) {
        self.report();
    }

    fn update_toplevel(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _toplevel: &ExtForeignToplevelHandleV1,
    ) {
        self.report();
    }

    fn toplevel_closed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _toplevel: &ExtForeignToplevelHandleV1,
    ) {
        self.report();
    }
}

cctk::delegate_toplevel_info!(State);
cctk::delegate_workspace!(State);
sctk::delegate_registry!(State);
