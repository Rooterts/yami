// Композитор без своего IPC (labwc, wayfire, river и прочие на wlroots): окна — по протоколу
// wlr-foreign-toplevel-management, на нити Wayland. Столов этот протокол не знает: у каждого монитора
// один «стол», окна на нём — те, что на этом мониторе. Шелл получает то же, что прислал бы niri
// (Msg::Niri), а действия niri (FocusWindow, CloseWindow, свернуть…), что niri.rs откладывает в
// `pending`, выполняются здесь: activate, close, set_minimized — по-настоящему, руками композитора.

use crate::app::{App, Msg};
use serde_json::{json, Value};
use smithay_client_toolkit::reexports::client::{event_created_child, protocol::wl_output, Connection, Dispatch, Proxy, QueueHandle};
use std::collections::HashSet;
use wayland_protocols_wlr::foreign_toplevel::v1::client::{zwlr_foreign_toplevel_handle_v1 as top, zwlr_foreign_toplevel_manager_v1 as mgr};

#[derive(Default)]
pub struct Top {
    h: Option<top::ZwlrForeignToplevelHandleV1>,
    id: u64,
    title: String,
    app_id: String,
    outputs: Vec<wl_output::WlOutput>,
    active: bool,
    min: bool,
    max: bool,
    full: bool,
    /// пришёл первый done: окно описано целиком
    ready: bool,
    /// порядок фокуса: больше — позже
    ts: u64,
}

#[derive(Default)]
pub struct Wlr {
    pub mgr: Option<mgr::ZwlrForeignToplevelManagerV1>,
    tops: Vec<Top>,
    known: Option<HashSet<u64>>,
    clock: u64,
}

impl App {
    /// протокол есть и шелл не под niri/Hyprland/sway: окна отсюда
    pub fn wlr_bind(&mut self, globals: &smithay_client_toolkit::reexports::client::globals::GlobalList) {
        if self.st.niri.comp != crate::comp::Comp::Other {
            return;
        }
        self.wlr.mgr = globals.bind(&self.qh, 1..=3, ()).ok();
    }

    /// окна и «столы» (по монитору) словами niri — шелл разберёт их как события niri
    fn wlr_sync(&mut self) {
        let outs: Vec<String> = self.output_names();
        let focus_out = self.wlr.tops.iter().filter(|t| t.active).flat_map(|t| t.outputs.iter()).find_map(|o| self.outputs.info(o).and_then(|i| i.name)).or_else(|| outs.first().cloned()).unwrap_or_default();
        let ws: Vec<Value> = outs.iter().enumerate().map(|(i, o)| json!({"id": i as u64 + 1, "idx": 1, "name": null, "output": o, "is_active": true, "is_focused": *o == focus_out, "is_urgent": false})).collect();
        let wins: Vec<Value> = self
            .wlr
            .tops
            .iter()
            .filter(|t| t.ready)
            .map(|t| {
                let out = t.outputs.iter().find_map(|o| self.outputs.info(o).and_then(|i| i.name)).unwrap_or_else(|| focus_out.clone());
                let ws = outs.iter().position(|o| *o == out).map(|i| i as u64 + 1);
                json!({"id": t.id, "title": t.title, "app_id": t.app_id, "workspace_id": ws, "is_floating": false, "is_focused": t.active, "is_urgent": false, "is_fullscreen": t.full, "focus_timestamp": {"secs": t.ts as f64, "nanos": 0}, "layout": {"tile_size": [0, 0]}, "is_minimized": t.min})
            })
            .collect();
        let _ = self.tx.send(Msg::Niri(json!({"WorkspacesChanged": {"workspaces": ws}})));
        let ids: HashSet<u64> = wins.iter().filter_map(|w| w["id"].as_u64()).collect();
        match &self.wlr.known {
            None => {
                let _ = self.tx.send(Msg::Niri(json!({"WindowsChanged": {"windows": wins}})));
            }
            Some(k) => {
                let (old, new): (Vec<Value>, Vec<Value>) = wins.into_iter().partition(|w| w["id"].as_u64().is_some_and(|i| k.contains(&i)));
                let _ = self.tx.send(Msg::Niri(json!({"WindowsChanged": {"windows": old}})));
                for w in new {
                    let _ = self.tx.send(Msg::Niri(json!({"WindowOpenedOrChanged": {"window": w}})));
                }
            }
        }
        self.wlr.known = Some(ids);
    }

    /// отложенные действия niri.rs — руками протокола (зовётся из flush)
    pub fn wlr_apply(&mut self) {
        let acts: Vec<Value> = std::mem::take(&mut *self.st.niri.pending.borrow_mut());
        if acts.is_empty() {
            return;
        }
        let seat = self.seat.seats().next();
        for a in acts {
            let Value::Object(m) = &a else { continue };
            let Some((k, v)) = m.iter().next() else { continue };
            let id = v["id"].as_u64().or(v["window_id"].as_u64()).unwrap_or(0);
            let Some(t) = self.wlr.tops.iter().find(|t| if id > 0 { t.id == id } else { t.active }) else { continue };
            let Some(h) = &t.h else { continue };
            match k.as_str() {
                "FocusWindow" | "YamiRestore" => {
                    if t.min {
                        h.unset_minimized();
                    }
                    if let Some(s) = &seat {
                        h.activate(s);
                    }
                }
                "CloseWindow" => h.close(),
                "YamiMinimize" => h.set_minimized(),
                "FullscreenWindow" => {
                    if t.full {
                        h.unset_fullscreen();
                    } else {
                        h.set_fullscreen(None);
                    }
                }
                "MaximizeWindowToEdges" | "MaximizeColumn" => {
                    if t.max {
                        h.unset_maximized();
                    } else {
                        h.set_maximized();
                    }
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<mgr::ZwlrForeignToplevelManagerV1, ()> for App {
    fn event(app: &mut Self, _: &mgr::ZwlrForeignToplevelManagerV1, e: mgr::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            mgr::Event::Toplevel { toplevel } => {
                let id = toplevel.id().protocol_id() as u64;
                app.wlr.tops.push(Top { h: Some(toplevel), id, ..Default::default() });
            }
            mgr::Event::Finished => app.wlr.mgr = None,
            _ => {}
        }
    }

    event_created_child!(App, mgr::ZwlrForeignToplevelManagerV1, [
        mgr::EVT_TOPLEVEL_OPCODE => (top::ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<top::ZwlrForeignToplevelHandleV1, ()> for App {
    fn event(app: &mut Self, h: &top::ZwlrForeignToplevelHandleV1, e: top::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let id = h.id().protocol_id() as u64;
        if let top::Event::Closed = e {
            app.wlr.tops.retain(|t| t.id != id);
            h.destroy();
            app.wlr_sync();
            return;
        }
        app.wlr.clock += 1;
        let clock = app.wlr.clock;
        let Some(t) = app.wlr.tops.iter_mut().find(|t| t.id == id) else { return };
        match e {
            top::Event::Title { title } => t.title = title,
            top::Event::AppId { app_id } => t.app_id = app_id,
            top::Event::OutputEnter { output } => t.outputs.push(output),
            top::Event::OutputLeave { output } => t.outputs.retain(|o| *o != output),
            top::Event::State { state } => {
                // массив u32 в порядке байт машины: 0 maximized, 1 minimized, 2 activated, 3 fullscreen
                let st: Vec<u32> = state.as_chunks::<4>().0.iter().map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect();
                let was = t.active;
                t.max = st.contains(&0);
                t.min = st.contains(&1);
                t.active = st.contains(&2);
                t.full = st.contains(&3);
                if t.active && !was {
                    t.ts = clock;
                }
            }
            top::Event::Done => {
                t.ready = true;
                app.wlr_sync();
            }
            _ => {}
        }
    }
}
