// SPDX-License-Identifier: MPL-2.0

//! Orbit: which displays show a fullscreen window, from COSMIC's toplevel
//! info protocol, so live wallpapers there can pause.
//!
//! A window counts while it is fullscreen, active and not minimized. Requiring
//! it to be active means a fullscreen video left on another workspace doesn't
//! pause the wallpaper on this one.

use crate::CosmicBg;
use cosmic_protocols::toplevel_info::v1::client::{
    zcosmic_toplevel_handle_v1::{self, ZcosmicToplevelHandleV1},
    zcosmic_toplevel_info_v1::{self, ZcosmicToplevelInfoV1},
};
use sctk::reexports::client::globals::GlobalList;
use sctk::reexports::client::protocol::wl_output::WlOutput;
use sctk::reexports::client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use sctk::reexports::protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};

const MAXIMIZED: u32 = 0;
const MINIMIZED: u32 = 1;
const ACTIVATED: u32 = 2;
const FULLSCREEN: u32 = 3;
const _: u32 = MAXIMIZED;

#[derive(Debug, Default)]
pub struct Toplevels {
    info: Option<ZcosmicToplevelInfoV1>,
    // Kept so the compositor keeps sending toplevels.
    _list: Option<ExtForeignToplevelListV1>,
    windows: Vec<Window>,
}

#[derive(Debug)]
struct Window {
    handle: ExtForeignToplevelHandleV1,
    cosmic: ZcosmicToplevelHandleV1,
    covering: bool,
    outputs: Vec<WlOutput>,
}

impl Toplevels {
    /// Bind the protocols, when the compositor has them (version 2 or later).
    pub fn bind(globals: &GlobalList, qh: &QueueHandle<CosmicBg>) -> Self {
        let info = globals
            .bind::<ZcosmicToplevelInfoV1, _, _>(qh, 2..=3, ())
            .ok();
        let list = info.as_ref().and_then(|_| {
            globals
                .bind::<ExtForeignToplevelListV1, _, _>(qh, 1..=1, ())
                .ok()
        });
        Self {
            info,
            _list: list,
            windows: Vec::new(),
        }
    }

    fn covered_outputs(&self) -> Vec<WlOutput> {
        let mut outputs: Vec<WlOutput> = Vec::new();
        for window in self.windows.iter().filter(|w| w.covering) {
            for output in &window.outputs {
                if !outputs.contains(output) {
                    outputs.push(output.clone());
                }
            }
        }
        outputs
    }
}

/// Fullscreen, active and visible.
fn covering(states: &[u8]) -> bool {
    let states: Vec<u32> = states
        .chunks_exact(4)
        .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    states.contains(&FULLSCREEN) && states.contains(&ACTIVATED) && !states.contains(&MINIMIZED)
}

impl CosmicBg {
    fn toplevels_changed(&mut self) {
        let covered = self.toplevels.covered_outputs();
        if covered != self.live.fullscreen_outputs {
            self.live.fullscreen_outputs = covered;
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for CosmicBg {
    fn event(
        state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event
            && let Some(info) = state.toplevels.info.as_ref()
        {
            let cosmic = info.get_cosmic_toplevel(&toplevel, qh, ());
            state.toplevels.windows.push(Window {
                handle: toplevel,
                cosmic,
                covering: false,
                outputs: Vec::new(),
            });
        }
    }

    event_created_child!(CosmicBg, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for CosmicBg {
    fn event(
        state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, ext_foreign_toplevel_handle_v1::Event::Closed) {
            if let Some(pos) = state
                .toplevels
                .windows
                .iter()
                .position(|w| w.handle == *handle)
            {
                let window = state.toplevels.windows.remove(pos);
                window.cosmic.destroy();
                window.handle.destroy();
            }
            state.toplevels_changed();
        }
    }
}

impl Dispatch<ZcosmicToplevelInfoV1, ()> for CosmicBg {
    fn event(
        _: &mut Self,
        _: &ZcosmicToplevelInfoV1,
        _: zcosmic_toplevel_info_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZcosmicToplevelHandleV1, ()> for CosmicBg {
    fn event(
        state: &mut Self,
        cosmic: &ZcosmicToplevelHandleV1,
        event: zcosmic_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(window) = state
            .toplevels
            .windows
            .iter_mut()
            .find(|w| w.cosmic.id() == cosmic.id())
        else {
            return;
        };
        match event {
            zcosmic_toplevel_handle_v1::Event::State { state: states } => {
                window.covering = covering(&states);
            }
            zcosmic_toplevel_handle_v1::Event::OutputEnter { output } => {
                if !window.outputs.contains(&output) {
                    window.outputs.push(output);
                }
            }
            zcosmic_toplevel_handle_v1::Event::OutputLeave { output } => {
                window.outputs.retain(|o| *o != output);
            }
            _ => return,
        }
        state.toplevels_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_ne_bytes()).collect()
    }

    #[test]
    fn only_active_visible_fullscreen_windows_cover() {
        assert!(covering(&states(&[FULLSCREEN, ACTIVATED])));
        assert!(!covering(&states(&[FULLSCREEN])));
        assert!(!covering(&states(&[FULLSCREEN, ACTIVATED, MINIMIZED])));
        assert!(!covering(&states(&[MAXIMIZED, ACTIVATED])));
        assert!(!covering(&[]));
    }
}
