//! Tes tampilan web lewat Playwright (browser Edge yang sudah terpasang).
//!
//! Butuh server web yang sudah berjalan: set `PLAESY_WEB_URL` (mis. `http://127.0.0.1:8080/`).
//! Tanpa variabel itu, tes dilewati dengan pesan jelas, sesuai konvensi tes yang butuh layanan luar.
//! Set `PLAESY_WEB_SHOT` ke path berkas PNG untuk menyimpan screenshot.

use playwright_rs::{LaunchOptions, Playwright};

#[tokio::test]
async fn web_flow_renders_real_document() {
    let Ok(url) = std::env::var("PLAESY_WEB_URL") else {
        eprintln!("SKIP: PLAESY_WEB_URL belum diset; jalankan `dx serve` lalu set variabelnya.");
        return;
    };

    let playwright = Playwright::launch()
        .await
        .expect("launch playwright driver");
    let browser = playwright
        .chromium()
        .launch_with_options(
            LaunchOptions::default()
                .channel("msedge".to_owned())
                .headless(true),
        )
        .await
        .expect("launch msedge");
    let page = browser.new_page().await.expect("new page");
    page.set_viewport_size(playwright_rs::Viewport {
        width: 1000,
        height: 800,
    })
    .await
    .expect("viewport");
    page.goto(&format!("{url}flows/flw_01J9Z3K8"), None)
        .await
        .expect("goto web flow");
    page.locator("h1")
        .wait_for(None)
        .await
        .expect("heading muncul");
    page.locator("#save-flow")
        .wait_for(None)
        .await
        .expect("tombol simpan muncul");
    let status = page.locator(".status-line");
    let mut status_text = String::new();
    for _ in 0..20 {
        status_text = status.inner_text().await.expect("status editor");
        if status_text.contains("Tersimpan ke server HTTP") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(
        status_text.contains("Tersimpan ke server HTTP"),
        "server API belum siap: {status_text}"
    );
    page.locator("#run-flow")
        .click(None)
        .await
        .expect("jalankan flow lokal");
    let mut run_status = String::new();
    for _ in 0..20 {
        run_status = status.inner_text().await.expect("status runtime");
        if run_status.contains("Flow selesai") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(
        run_status.contains("Flow selesai") && run_status.contains("sha256:"),
        "runtime API belum menghasilkan evidence: {run_status}"
    );
    assert_eq!(
        page.locator("header.topbar").count().await.expect("topbar"),
        1
    );
    assert_eq!(
        page.locator("nav.nav-tabs").count().await.expect("navbar"),
        1
    );
    assert_eq!(
        page.locator(".flow-menu").count().await.expect("flow menu"),
        1
    );
    assert_eq!(
        page.locator("button.flow-menu-back")
            .count()
            .await
            .expect("flow menu back"),
        1
    );

    let heading = page
        .locator("h1")
        .text_content()
        .await
        .expect("text")
        .unwrap_or_default();
    assert_eq!(heading, "kirim-faktur");
    assert_eq!(page.locator("section").count().await.expect("count"), 4);
    assert_eq!(
        page.locator("section h2")
            .first()
            .text_content()
            .await
            .expect("h2")
            .unwrap_or_default(),
        "Modul"
    );
    assert_eq!(
        page.locator("section[aria-label='Kode Rust'] h2")
            .text_content()
            .await
            .expect("codegen h2")
            .unwrap_or_default(),
        "Kode Rust"
    );

    let initial_modules = page
        .locator("button.module-card")
        .count()
        .await
        .expect("module cards");
    assert!(
        initial_modules > 0,
        "fixture harus menampilkan minimal satu modul"
    );
    let first_module = page.locator("button.module-card").nth(0);
    let before_nudge = first_module
        .get_attribute("style")
        .await
        .expect("style modul sebelum nudge")
        .expect("style modul tersedia");
    first_module.click(None).await.expect("pilih modul pertama");
    first_module
        .press("ArrowRight", None)
        .await
        .expect("geser modul dengan keyboard");
    let after_nudge = first_module
        .get_attribute("style")
        .await
        .expect("style modul sesudah nudge")
        .expect("style modul tersedia sesudah nudge");
    assert_ne!(
        before_nudge, after_nudge,
        "nudge keyboard harus mengubah posisi"
    );
    let before_pointer_drag = first_module
        .get_attribute("style")
        .await
        .expect("style modul sebelum drag")
        .expect("style modul tersedia sebelum drag");
    let box_before_drag = first_module
        .bounding_box()
        .await
        .expect("kotak modul sebelum drag")
        .expect("kotak modul tersedia sebelum drag");
    let start_x = box_before_drag.x + box_before_drag.width / 2.0;
    let start_y = box_before_drag.y + box_before_drag.height / 2.0;
    page.mouse()
        .move_to(start_x, start_y, None)
        .await
        .expect("arahkan pointer ke modul");
    page.mouse().down(None).await.expect("mulai drag modul");
    page.mouse()
        .move_to(start_x + 40.0, start_y + 20.0, None)
        .await
        .expect("geser pointer modul");
    page.mouse().up(None).await.expect("akhiri drag modul");
    let after_pointer_drag = first_module
        .get_attribute("style")
        .await
        .expect("style modul sesudah drag")
        .expect("style modul tersedia sesudah drag");
    assert_ne!(
        before_pointer_drag, after_pointer_drag,
        "drag pointer harus mengubah posisi"
    );
    let second_module = page.locator("button.module-card").nth(1);
    second_module.click(None).await.expect("pilih modul tujuan");
    page.locator("#connect-input")
        .fill("invoice", None)
        .await
        .expect("isi nama input koneksi");
    page.locator("#connect-module")
        .select_option("m1", None)
        .await
        .expect("pilih modul sumber koneksi");
    page.locator("#connect-path")
        .fill("invoice.id", None)
        .await
        .expect("isi path sumber koneksi");
    page.locator(".connect-form button")
        .click(None)
        .await
        .expect("sambungkan modul");
    assert!(
        second_module
            .inner_text()
            .await
            .expect("teks modul tersambung")
            .contains("invoice ← m1.invoice.id"),
        "koneksi baru harus tampil pada kartu modul"
    );
    assert_eq!(
        page.locator(".palette > button.palette-item")
            .count()
            .await
            .expect("palette items"),
        5,
        "palette workflow harus menampilkan lima jenis node"
    );
    page.locator(".palette > button.palette-item")
        .first()
        .click(None)
        .await
        .expect("tambah node dari palette");
    assert_eq!(
        page.locator("button.module-card")
            .count()
            .await
            .expect("module cards after add"),
        initial_modules + 1,
        "menambah node dari palette harus memperbarui canvas"
    );
    page.locator("#undo-flow")
        .click(None)
        .await
        .expect("batalkan penambahan node");
    assert_eq!(
        page.locator("button.module-card")
            .count()
            .await
            .expect("module cards after undo"),
        initial_modules,
        "undo harus menghapus perubahan terakhir"
    );
    page.locator("#redo-flow")
        .click(None)
        .await
        .expect("ulangi penambahan node");
    assert_eq!(
        page.locator("button.module-card")
            .count()
            .await
            .expect("module cards after redo"),
        initial_modules + 1,
        "redo harus mengembalikan perubahan terakhir"
    );
    page.locator("#save-flow")
        .click(None)
        .await
        .expect("simpan flow");
    page.reload(None).await.expect("reload halaman flow");
    page.locator("h1")
        .wait_for(None)
        .await
        .expect("heading setelah reload");
    assert_eq!(
        page.locator("button.module-card")
            .count()
            .await
            .expect("module cards after reload"),
        initial_modules + 1,
        "node yang disimpan harus tetap ada setelah reload"
    );
    assert!(
        page.locator("button.module-card")
            .nth(1)
            .inner_text()
            .await
            .expect("teks koneksi setelah reload")
            .contains("invoice ← m1.invoice.id"),
        "koneksi yang disimpan harus tetap ada setelah reload"
    );

    if let Ok(path) = std::env::var("PLAESY_WEB_SHOT") {
        page.screenshot_to_file(std::path::Path::new(&path), None)
            .await
            .expect("screenshot");
    }
    browser.close().await.expect("close");
}
