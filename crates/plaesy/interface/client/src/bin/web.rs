//! Titik masuk web editor flow (fitur `web`). Dijalankan lewat `dx serve --bin plaesy-web`.
//!
//! Bin dipakai alih-alih example karena `dx` membangun example dengan dev-dependency
//! (`playwright-rs` menarik `openssl-sys`, yang tidak bisa dibangun untuk wasm).

fn main() {
    plaesy_interface_client::platform::web::run();
}
