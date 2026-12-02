use std::fs;
use std::process::Command;

use tempfile::TempDir;

const DECK: &str = r#"{"theme":"Biru","slides":[{"layout":"Judul","title":"Halo","body":["satu"],"notes":"catatan"}],"lost":[{"slide":1,"kind":"chart","detail":"grafik tidak didukung"}]}"#;

#[test]
fn export_then_render_and_import_keep_the_deck() {
    let dir = TempDir::new().expect("create temporary directory");
    let binary = env!("CARGO_BIN_EXE_plaesy");
    let deck = dir.path().join("deck.json");
    let pptx = dir.path().join("deck.pptx");
    let imported = dir.path().join("imported.json");
    fs::write(&deck, DECK).expect("write deck");

    let export = Command::new(binary)
        .args(["presentation", "export"])
        .arg(&deck)
        .arg("--out")
        .arg(&pptx)
        .output()
        .expect("run presentation export");
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let stderr = String::from_utf8_lossy(&export.stderr);
    assert!(
        stderr.contains("tidak didukung: slide 1: chart (grafik tidak didukung)"),
        "bagian hilang harus dilaporkan: {stderr}"
    );

    let render = Command::new(binary)
        .args(["presentation", "render"])
        .arg(&pptx)
        .output()
        .expect("run presentation render");
    assert!(
        render.status.success(),
        "{}",
        String::from_utf8_lossy(&render.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&render.stdout),
        "# Tema: Biru\n\n## Slide 1: Halo\nLayout: Judul\n- satu\nCatatan: catatan\n"
    );

    let import = Command::new(binary)
        .args(["presentation", "import"])
        .arg(&pptx)
        .arg("--out")
        .arg(&imported)
        .output()
        .expect("run presentation import");
    assert!(
        import.status.success(),
        "{}",
        String::from_utf8_lossy(&import.stderr)
    );
    let text = fs::read_to_string(&imported).expect("read imported deck");
    let value: serde_json::Value = serde_json::from_str(&text).expect("imported deck is JSON");
    assert_eq!(value["slides"][0]["title"], "Halo");
    assert_eq!(value["slides"][0]["notes"], "catatan");
    assert_eq!(value["theme"], "Biru");
}

#[test]
fn render_rejects_a_file_that_is_not_a_presentation() {
    let dir = TempDir::new().expect("create temporary directory");
    let bogus = dir.path().join("bogus.pptx");
    fs::write(&bogus, b"bukan zip").expect("write bogus file");
    let output = Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .args(["presentation", "render"])
        .arg(&bogus)
        .output()
        .expect("run presentation render");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("bukan arsip ZIP"));
}
