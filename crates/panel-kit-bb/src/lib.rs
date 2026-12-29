//! The bb engine: panel-kit panels inside the bb app shell.
//!
//! Compiles panel-kit's real Dioxus web components to wasm32 and launches
//! them into a host element: the workspace shell (chrome, traffic lights,
//! tiling drags, dock, persistence) with a real `DataTable`, a real swimlane
//! `Trace`, and `TraceRail` history rails beside host-filled ticket, review,
//! chat, and settings slots. Hosts call `mount`, feed data through `update`,
//! and receive every interaction as JSON via `on_event` — see [`mount`].

pub mod mount;
