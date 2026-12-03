//! Checks that the desktop and mobile client targets (ADR 0011) are present on this branch (FTR-UI-001).

#[test]
fn gap_ftr_ui_001_desktop_and_mobile_scaffolding_is_present() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        root.join("src/platform/desktop/mod.rs").is_file(),
        "platform/desktop is missing"
    );
    assert!(
        root.join("src/platform/mobile/mod.rs").is_file(),
        "platform/mobile is missing"
    );
    let manifest =
        std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml is readable");
    assert!(
        manifest
            .lines()
            .any(|line| line.starts_with("desktop = [") && line != "desktop = []"),
        "the desktop feature is an empty stub"
    );
    assert!(
        manifest.lines().any(|line| line.starts_with("mobile = [")),
        "the mobile feature is not declared"
    );
}
