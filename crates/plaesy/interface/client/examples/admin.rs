//! Admin onboarding entrypoint. Build with `--example admin --features web`.
fn main() {
    plaesy_interface_client::platform::web_admin::run();
}
