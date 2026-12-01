//! Titik masuk per platform (ADR 0011). Hanya platform `web` yang sudah ada.

#[cfg(feature = "web")]
pub mod web;

#[cfg(feature = "web")]
pub mod web_admin;
