//! Fitur chat (ADR 0011): thread, pesan, dan aliran balasan di atas JSON-RPC WebSocket.
//! `state` murni (tanpa I/O). Adapter WebSocket dan UI ada di luar folder ini.

pub mod model_prefs;
pub mod state;
