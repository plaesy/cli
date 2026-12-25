//! Tes tampilan web lewat Playwright (browser Chrome yang sudah terpasang).
//!
//! Butuh server web yang sudah berjalan: set `PLAESY_WEB_URL` (mis. `http://127.0.0.1:8080/`).
//! Tanpa variabel itu, tes dilewati dengan pesan jelas, sesuai konvensi tes yang butuh layanan luar.
//! Set `PLAESY_WEB_SHOT` ke path berkas PNG untuk menyimpan screenshot.

use std::path::Path;
use std::time::Duration;

use playwright_rs::{Browser, LaunchOptions, Locator, Page, Playwright, Viewport};

const POLL: Duration = Duration::from_millis(250);

/// Satu sesi browser untuk satu tes. Playwright dipegang di sini agar driver hidup selama browser.
struct Session {
    _playwright: Playwright,
    browser: Browser,
    page: Page,
}

/// Membuka `path` di server dari `PLAESY_WEB_URL`. `None` berarti tes dilewati.
async fn open(path: &str) -> Option<Session> {
    let Ok(base) = std::env::var("PLAESY_WEB_URL") else {
        eprintln!("SKIP: PLAESY_WEB_URL belum diset.");
        return None;
    };
    let url = format!("{}{path}", base.trim_end_matches('/'));
    let playwright = Playwright::launch()
        .await
        .expect("launch playwright driver");
    let browser = playwright
        .chromium()
        .launch_with_options(
            LaunchOptions::default()
                .channel("chrome".to_owned())
                .headless(true),
        )
        .await
        .expect("launch chrome");
    let page = browser.new_page().await.expect("new page");
    page.goto(&url, None).await.expect("goto web");
    Some(Session {
        _playwright: playwright,
        browser,
        page,
    })
}

/// Menyimpan screenshot bila `PLAESY_WEB_SHOT` diset, lalu menutup browser.
async fn finish(session: Session) {
    if let Ok(path) = std::env::var("PLAESY_WEB_SHOT") {
        session
            .page
            .screenshot_to_file(Path::new(&path), None)
            .await
            .expect("screenshot");
    }
    session.browser.close().await.expect("close");
}

/// Menunggu status "Terhubung." dari WebSocket chat. Tidak menggagalkan tes sendiri; pemanggil
/// yang memutuskan lewat assert.
async fn wait_connected(page: &Page) {
    let status = page.locator("[role=\"status\"]").first();
    for _ in 0..60 {
        let text = status
            .text_content()
            .await
            .expect("status")
            .unwrap_or_default();
        if text.contains("Terhubung.") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Membuat thread baru di halaman Chat lalu mengirim `text`.
async fn send_in_new_thread(page: &Page, text: &str) {
    page.locator("text=Thread baru")
        .click(None)
        .await
        .expect("new thread");
    page.locator("textarea[aria-label=\"Tulis pesan\"]")
        .fill(text, None)
        .await
        .expect("type message");
    page.locator("button:text-is(\"Kirim\")")
        .click(None)
        .await
        .expect("press Kirim");
}

/// Menunggu isi log chat memuat semua potongan `needles`, lalu mengembalikan teksnya. Memakai
/// `text_content` agar isi `<details>` yang tertutup ikut terbaca.
async fn wait_log(page: &Page, needles: &[&str]) -> String {
    let log = page.locator("[role=\"log\"]").first();
    let mut text = String::new();
    for _ in 0..120 {
        text = log
            .text_content()
            .await
            .expect("log text")
            .unwrap_or_default();
        if needles.iter().all(|needle| text.contains(needle)) {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    text
}

/// Menunggu sampai `locator` muncul di halaman, misalnya tombol yang hanya ada saat menunggu user.
async fn wait_for_present(locator: &Locator) {
    for _ in 0..120 {
        if locator.count().await.unwrap_or(0) > 0 {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Halaman daftar flow: heading "Flow", dokumen seed `kirim-faktur`, dan tombol "Flow baru" tampil.
#[tokio::test]
async fn web_flow_renders_real_document() {
    // Daftar flow di `/`. Dokumen seed `kirim-faktur` harus ada di daftar.
    let Some(session) = open("/").await else {
        return;
    };
    let page = &session.page;
    page.set_viewport_size(Viewport {
        width: 1000,
        height: 800,
    })
    .await
    .expect("viewport");
    page.locator("h1")
        .wait_for(None)
        .await
        .expect("heading muncul");

    let heading = page
        .locator("h1")
        .text_content()
        .await
        .expect("text")
        .unwrap_or_default();
    assert_eq!(heading, "Flow");
    let body = page
        .locator("body")
        .text_content()
        .await
        .expect("body text")
        .unwrap_or_default();
    assert!(body.contains("kirim-faktur"), "seed flow absent from list");
    assert!(body.contains("Flow baru"), "create-flow action absent");
    finish(session).await;
}

/// Halaman Task di klien flow. Dengan `plaesy web start` (loopback, tanpa OIDC), halaman harus
/// menampilkan ringkasan dan kolom status dari vault.
#[tokio::test]
async fn web_tasks_page_shows_the_board() {
    let Some(session) = open("/tasks").await else {
        return;
    };
    let page = &session.page;
    page.locator("h1")
        .wait_for(None)
        .await
        .expect("heading muncul");
    page.locator("section[aria-label=\"backlog\"]")
        .wait_for(None)
        .await
        .expect("papan task muncul");
    let heading = page
        .locator("h1")
        .first()
        .text_content()
        .await
        .expect("text")
        .unwrap_or_default();
    assert_eq!(heading, "Task");
    let body = page
        .locator("main")
        .first()
        .text_content()
        .await
        .expect("text")
        .unwrap_or_default();
    assert!(body.contains("task ·"), "{body}");
    assert!(body.contains("backlog"), "{body}");
    assert!(!body.contains("Task tidak tersedia"), "{body}");
    finish(session).await;
}

/// Layar chat di aplikasi web. Dengan `plaesy web start` (loopback, tanpa OIDC), sambungan WebSocket
/// harus tersambung ke `/v1/ws` di origin yang sama; status "Terhubung." muncul di halaman.
#[tokio::test]
async fn web_chat_page_connects_to_the_local_socket() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    let body = session
        .page
        .locator("[role=\"status\"]")
        .first()
        .text_content()
        .await
        .expect("text")
        .unwrap_or_default();
    assert!(body.contains("Terhubung."), "{body}");
    finish(session).await;
}

/// Halaman Settings menampilkan form, dan status kunci tanpa pernah menampilkan nilainya.
#[tokio::test]
async fn web_settings_page_shows_the_form_and_key_status_only() {
    let Some(session) = open("/settings").await else {
        return;
    };
    let page = &session.page;
    let mut body = String::new();
    for _ in 0..60 {
        body = page
            .locator("main")
            .first()
            .text_content()
            .await
            .expect("text")
            .unwrap_or_default();
        if body.contains("API key") || body.contains("tidak tersedia") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(body.contains("Provider"), "{body}");
    assert!(body.contains("API key"), "{body}");
    assert!(
        body.contains("sudah tersimpan") || body.contains("belum tersimpan"),
        "{body}"
    );
    finish(session).await;
}

/// Kirim pesan dari halaman Chat sampai balasan model tampil. Butuh server `plaesy web start` yang
/// pengaturannya menunjuk ke provider (lihat README uji E2E).
#[tokio::test]
async fn web_chat_send_shows_the_model_reply() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    send_in_new_thread(&session.page, "pertanyaan e2e").await;
    let log = wait_log(&session.page, &["Jawaban dari model uji."]).await;
    assert!(log.contains("pertanyaan e2e"), "message not shown: {log}");
    assert!(
        log.contains("Jawaban dari model uji."),
        "model reply not shown: {log}"
    );
    finish(session).await;
}

/// Composer punya tepat satu tingkat penalaran aktif, dan klik mengganti pilihan itu.
#[tokio::test]
async fn web_chat_thinking_level_has_one_active_choice() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    session
        .page
        .locator("text=Thread baru")
        .click(None)
        .await
        .expect("new thread");
    session
        .page
        .locator(r#"[role="radio"]:text-is("Tinggi")"#)
        .click(None)
        .await
        .expect("pick Tinggi");
    let active = session
        .page
        .locator(r#"[role="radio"][aria-checked="true"]"#);
    assert_eq!(
        active.count().await.expect("count active"),
        1,
        "exactly one level must be active"
    );
    let label = active
        .first()
        .text_content()
        .await
        .expect("label")
        .unwrap_or_default();
    assert_eq!(label.trim(), "Tinggi");
    finish(session).await;
}

/// Pemilih model di composer membuka daftar (listbox) dengan kolom pencarian.
#[tokio::test]
async fn web_chat_model_picker_opens_with_search() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    session
        .page
        .locator("text=Thread baru")
        .click(None)
        .await
        .expect("new thread");
    session
        .page
        .locator(r#"button[aria-haspopup="listbox"]"#)
        .click(None)
        .await
        .expect("open model picker");
    let list = session.page.locator(r#"[role="listbox"]"#);
    wait_for_present(&list).await;
    assert_eq!(
        list.count().await.expect("count listbox"),
        1,
        "model list must open"
    );
    let search = session.page.locator(r#"input[aria-label="Cari model"]"#);
    assert_eq!(
        search.count().await.expect("count search"),
        1,
        "search field missing"
    );
    finish(session).await;
}

/// Penanda `[[path]]` di balasan menjadi kutipan sebaris, dan tidak tampil mentah di layar.
/// Butuh provider yang menulis `[[notas.txt]]` (`fake-cite.py`).
#[tokio::test]
async fn web_chat_shows_inline_citation() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "apa isi notas.txt?").await;
    let log = wait_log(page, &["adalah kode-rahasia-42."]).await;
    assert!(!log.contains("[["), "citation marker shown raw: {log}");
    let cites = page
        .locator("[role=\"tooltip\"]")
        .count()
        .await
        .expect("count");
    assert!(cites >= 1, "no inline citation rendered: {log}");
    let tip = page
        .locator("[role=\"tooltip\"]")
        .first()
        .text_content()
        .await
        .expect("tooltip")
        .unwrap_or_default();
    assert_eq!(
        tip, "Dibaca: notas.txt",
        "citation points at the wrong source"
    );
    finish(session).await;
}

/// Kirim pesan yang memicu tool, lalu pastikan langkah tool (nama, status, hasil) tampil di layar.
/// Butuh server dengan provider yang meminta tool (lihat E2E agent loop).
#[tokio::test]
async fn web_chat_shows_tool_steps() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    send_in_new_thread(&session.page, "apa isi notas.txt?").await;
    let steps = wait_log(
        &session.page,
        &["Isi notas.txt: kode-rahasia-42", "Tool: read_file"],
    )
    .await;
    assert!(
        steps.contains("Tool: read_file"),
        "tool step not shown: {steps}"
    );
    assert!(steps.contains("selesai"), "tool status not shown: {steps}");
    assert!(
        steps.contains("kode-rahasia-42"),
        "tool output not shown: {steps}"
    );
    finish(session).await;
}

/// Dengan opsi penalaran aktif, teks thinking dari model tampil di kartu "Penalaran" dan langkah tool
/// tetap tampil. Butuh server dengan thinking aktif dan provider yang mengirim blok thinking.
#[tokio::test]
async fn web_chat_shows_reasoning_and_tool_steps() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    send_in_new_thread(&session.page, "apa isi notas.txt?").await;
    let text = wait_log(
        &session.page,
        &["Isi notas.txt: kode-rahasia-42", "Tool: read_file"],
    )
    .await;
    assert!(text.contains("Penalaran"), "reasoning card missing: {text}");
    assert!(
        text.contains("Saya baca notas dulu."),
        "reasoning text missing: {text}"
    );
    assert!(
        text.contains("Tool: read_file"),
        "tool step missing: {text}"
    );
    assert!(
        text.contains("Isi notas.txt: kode-rahasia-42"),
        "final answer missing: {text}"
    );
    finish(session).await;
}

/// Tool yang mengubah file menunggu persetujuan. Tombol "Izinkan" menjalankan tool, lalu hasilnya
/// dan jawaban akhir tampil. Butuh server dengan provider yang meminta write_file.
#[tokio::test]
async fn web_chat_approves_a_write_tool() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "tulis catatan").await;

    // Tombol persetujuan hanya ada selama tool menunggu user.
    let approve = page.locator("button:text-is(\"Izinkan\")").first();
    wait_for_present(&approve).await;
    approve.click(None).await.expect("press Izinkan");

    let text = wait_log(page, &["Selesai menulis."]).await;
    assert!(
        text.contains("Tool: write_file"),
        "tool step missing: {text}"
    );
    assert!(text.contains("selesai"), "tool not marked done: {text}");
    assert!(
        text.contains("Selesai menulis."),
        "final answer missing: {text}"
    );
    assert!(
        !text.contains("Izinkan"),
        "approval buttons still shown: {text}"
    );
    assert!(
        text.contains("Perubahan file"),
        "file change card missing: {text}"
    );
    assert!(text.contains("catatan.txt"), "changed file missing: {text}");
    finish(session).await;
}

/// Perintah terminal menunggu persetujuan. Setelah "Izinkan", keluarannya tampil di kartu langkah dan
/// jawaban akhir muncul. Butuh server dengan provider yang meminta terminal.
#[tokio::test]
async fn web_chat_runs_an_approved_terminal_command() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "jalankan perintah").await;

    let approve = page.locator("button:text-is(\"Izinkan\")").first();
    wait_for_present(&approve).await;
    let request = page
        .locator("text=Jalankan perintah: echo baris-uji-terminal")
        .first();
    assert!(
        request.count().await.unwrap_or(0) > 0,
        "command not shown before approval"
    );
    approve.click(None).await.expect("press Izinkan");

    let text = wait_log(page, &["Terminal selesai."]).await;
    assert!(text.contains("Tool: terminal"), "tool step missing: {text}");
    assert!(
        text.contains("baris-uji-terminal"),
        "terminal output missing: {text}"
    );
    assert!(
        text.contains("Terminal selesai."),
        "final answer missing: {text}"
    );
    finish(session).await;
}

/// Dua thread berturut-turut di server yang sama, dengan reload di antaranya, tidak boleh bentrok.
/// Sebelumnya thread baru diberi id `thread-N` dari hitungan lokal, sehingga bisa memakai id thread
/// lama yang masih sibuk di server ("thread sedang dipakai aliran lain"). Butuh provider yang menjawab
/// teks biasa "Jawaban dari model uji.".
#[tokio::test]
async fn web_chat_new_threads_after_reload_do_not_collide() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "pertanyaan pertama").await;
    let first = wait_log(page, &["Jawaban dari model uji."]).await;
    assert!(
        first.contains("Jawaban dari model uji."),
        "first reply missing: {first}"
    );

    page.reload(None).await.expect("reload");
    wait_connected(page).await;
    send_in_new_thread(page, "pertanyaan kedua").await;
    let second = wait_log(page, &["Jawaban dari model uji."]).await;
    assert!(
        !second.contains("sedang dipakai"),
        "thread collided: {second}"
    );
    assert!(
        second.contains("Jawaban dari model uji."),
        "second reply missing: {second}"
    );
    finish(session).await;
}

/// Agen memperbarui rencana dan antrean. Keduanya tampil sebagai kartu Rencana dan Antrean, dan
/// tidak sebagai langkah tool. Butuh provider yang memanggil update_plan lalu update_queue.
#[tokio::test]
async fn web_chat_shows_plan_and_queue() {
    let Some(session) = open("/chat").await else {
        return;
    };
    wait_connected(&session.page).await;
    send_in_new_thread(&session.page, "rencanakan pekerjaan ini").await;
    let text = wait_log(&session.page, &["Rencana dan antrean sudah dicatat."]).await;
    assert!(text.contains("Rencana"), "plan card missing: {text}");
    assert!(text.contains("Baca file"), "plan item missing: {text}");
    assert!(
        text.contains("Tulis ringkasan"),
        "plan item missing: {text}"
    );
    assert!(text.contains("Antrean"), "queue card missing: {text}");
    assert!(text.contains("Tersisa (1)"), "queue split missing: {text}");
    assert!(
        !text.contains("Tool: update_plan"),
        "plan must not appear as a tool step: {text}"
    );
    assert!(
        text.contains("Konteks: 3 token"),
        "context usage missing: {text}"
    );
    finish(session).await;
}

/// Terminal menjalankan perintah yang mencetak ringkasan tes di akhir keluaran yang panjang. Setelah
/// Izinkan, kartu Hasil tes menampilkan jumlah lulus. Butuh provider yang meminta terminal berisi
/// baris `test result:`.
#[tokio::test]
async fn web_chat_shows_test_results() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "jalankan tes").await;
    let approve = page.locator("button:text-is(\"Izinkan\")").first();
    wait_for_present(&approve).await;
    approve.click(None).await.expect("press Izinkan");

    let text = wait_log(page, &["Tes selesai."]).await;
    assert!(
        text.contains("Hasil tes"),
        "test results card missing: {text}"
    );
    assert!(
        text.contains("4 lulus, 0 gagal, 0 dilewati"),
        "test totals missing: {text}"
    );
    finish(session).await;
}

/// Setelah tulisan disetujui, kartu Checkpoint muncul. Tombol Kembalikan memulihkan file dan memberi
/// notifikasi. Butuh provider `fake-write.py`, yang menulis `catatan.txt`.
#[tokio::test]
async fn web_chat_restores_a_checkpoint() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    send_in_new_thread(page, "tulis catatan").await;
    let approve = page.locator("button:text-is(\"Izinkan\")").first();
    wait_for_present(&approve).await;
    approve.click(None).await.expect("press Izinkan");
    wait_log(page, &["Selesai menulis."]).await;

    let restore = page.locator("button:text-is(\"Kembalikan file\")").first();
    wait_for_present(&restore).await;
    restore.click(None).await.expect("press Kembalikan file");

    // Notifikasi berada di luar `role="log"`, jadi dibaca dari `role="status"`.
    let status = page.locator("[role=\"status\"]").last();
    let mut text = String::new();
    for _ in 0..120 {
        text = status
            .text_content()
            .await
            .expect("status text")
            .unwrap_or_default();
        if text.contains("dikembalikan.") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    // Nomor checkpoint bertambah tiap run (penyimpanannya bertahan), jadi hanya polanya yang dicek.
    assert!(
        text.contains("Checkpoint cp-") && text.contains(" dikembalikan."),
        "restore notice missing: {text}"
    );
    finish(session).await;
}

/// Riwayat bertahan setelah reload: thread yang sudah dijawab muncul lagi di daftar riwayat, dan
/// dibuka dengan pesan serta jawabannya. Butuh provider yang menjawab \"Jawaban dari model uji.\".
#[tokio::test]
async fn web_chat_history_survives_reload() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let question = format!("riwayat uji {stamp}");
    send_in_new_thread(page, &question).await;
    let before = wait_log(page, &["Jawaban dari model uji."]).await;
    assert!(
        before.contains("Jawaban dari model uji."),
        "reply missing before reload: {before}"
    );

    page.reload(None).await.expect("reload");
    wait_connected(page).await;
    let row = page.locator(format!("text={question}")).first();
    wait_for_present(&row).await;
    assert!(
        row.count().await.expect("count") > 0,
        "thread missing from history after reload"
    );
    row.click(None).await.expect("open the stored thread");
    let after = wait_log(page, &["Jawaban dari model uji."]).await;
    assert!(after.contains(&question), "question not restored: {after}");
    assert!(
        after.contains("Jawaban dari model uji."),
        "answer not restored: {after}"
    );
    finish(session).await;
}

/// Structured tool transcript survives a browser reload, not only user/assistant text.
#[tokio::test]
async fn web_chat_tool_transcript_survives_reload() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    let question = "apa isi notas.txt?";
    send_in_new_thread(page, question).await;
    let before = wait_log(page, &["Tool: read_file", "kode-rahasia-42"]).await;
    assert!(
        before.contains("Tool: read_file"),
        "tool step missing before reload: {before}"
    );

    page.reload(None).await.expect("reload");
    wait_connected(page).await;
    let row = page.locator(format!("aside >> text={question}")).first();
    wait_for_present(&row).await;
    row.click(None).await.expect("open stored tool transcript");
    let after = wait_log(page, &["Tool: read_file", "kode-rahasia-42"]).await;
    assert!(
        after.contains("Tool: read_file"),
        "tool step missing after reload: {after}"
    );
    assert!(
        after.contains("kode-rahasia-42"),
        "tool output missing after reload: {after}"
    );
    finish(session).await;
}

/// Tombol hapus di riwayat menghapus thread dari daftar dan dari server: tetap hilang setelah reload.
#[tokio::test]
async fn web_chat_history_delete_removes_the_thread() {
    let Some(session) = open("/chat").await else {
        return;
    };
    let page = &session.page;
    wait_connected(page).await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let question = format!("hapus uji {stamp}");
    send_in_new_thread(page, &question).await;
    wait_log(page, &["Jawaban dari model uji."]).await;

    page.reload(None).await.expect("reload");
    wait_connected(page).await;
    let row_text = page.locator(format!("aside >> text={question}")).first();
    wait_for_present(&row_text).await;
    assert!(
        row_text.count().await.expect("count") > 0,
        "thread missing from history before delete"
    );

    let delete = format!(
        "aside div.items-center.gap-1:has-text(\"{question}\") >> button[aria-label=\"Hapus thread dari riwayat\"]"
    );
    page.locator(&delete)
        .first()
        .click(None)
        .await
        .expect("press hapus");
    assert_gone(page, &question).await;

    page.reload(None).await.expect("reload after delete");
    wait_connected(page).await;
    tokio::time::sleep(POLL * 4).await;
    assert_eq!(
        page.locator(format!("aside >> text={question}"))
            .count()
            .await
            .expect("count after reload"),
        0,
        "thread came back after reload"
    );
    finish(session).await;
}

/// Menunggu sampai teks `question` tidak lagi ada di sidebar (paling lama ~15 detik).
async fn assert_gone(page: &Page, question: &str) {
    let locator = page.locator(format!("aside >> text={question}"));
    for _ in 0..60 {
        if locator.count().await.unwrap_or(1) == 0 {
            return;
        }
        tokio::time::sleep(POLL).await;
    }
    panic!("thread still listed after delete");
}

/// Masa simpan riwayat di Settings: nilai yang disimpan terbaca lagi setelah reload, lalu dikembalikan ke 90.
#[tokio::test]
async fn web_settings_retention_is_saved_and_kept() {
    let Some(session) = open("/settings").await else {
        return;
    };
    let page = &session.page;
    let field = page.locator("#retention-days");
    wait_for_present(&field).await;
    field.fill("30", None).await.expect("type 30");
    page.locator("#retention-days >> xpath=../button")
        .click(None)
        .await
        .expect("press Simpan");
    let status = page.locator("#retention-days >> xpath=../span[@role=\"status\"]");
    let mut text = String::new();
    for _ in 0..60 {
        text = status
            .text_content()
            .await
            .expect("status")
            .unwrap_or_default();
        if text.contains("Disimpan: 30") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(text.contains("Disimpan: 30"), "save not confirmed: {text}");

    page.reload(None).await.expect("reload");
    let field = page.locator("#retention-days");
    wait_for_present(&field).await;
    let mut value = String::new();
    for _ in 0..60 {
        value = field.input_value(None).await.expect("value");
        if value == "30" {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert_eq!(value, "30", "retention not kept after reload");

    field.fill("90", None).await.expect("restore 90");
    page.locator("#retention-days >> xpath=../button")
        .click(None)
        .await
        .expect("press Simpan again");
    finish(session).await;
}

/// Personality di Settings: teks yang disimpan terbaca lagi setelah reload, lalu dikosongkan kembali.
#[tokio::test]
async fn web_settings_personality_is_saved_and_kept() {
    let Some(session) = open("/settings").await else {
        return;
    };
    let page = &session.page;
    let field = page.locator("#personality-text");

    wait_for_present(&field).await;

    field
        .fill("Jawab singkat.", None)
        .await
        .expect("type personality");

    page.locator("#personality-text ~ div > button")
        .click(None)
        .await
        .expect("press Simpan");
    let status = page.locator("#personality-text ~ div > span[role=\"status\"]");
    let mut text = String::new();
    for _ in 0..60 {
        text = status
            .text_content()
            .await
            .expect("status")
            .unwrap_or_default();
        if text.contains("Personality disimpan") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(
        text.contains("Personality disimpan"),
        "save not confirmed: {text}"
    );

    page.reload(None).await.expect("reload");
    let field = page.locator("#personality-text");

    wait_for_present(&field).await;

    let mut value = String::new();
    for _ in 0..60 {
        value = field.input_value(None).await.expect("value");
        if value == "Jawab singkat." {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert_eq!(value, "Jawab singkat.", "personality not kept after reload");

    field.fill("", None).await.expect("clear");

    page.locator("#personality-text ~ div > button")
        .click(None)
        .await
        .expect("press Simpan to clear");

    finish(session).await;
}

/// File konteks di Settings: path yang disimpan terbaca lagi setelah reload, lalu dinonaktifkan kembali.
#[tokio::test]
async fn web_settings_context_file_is_saved_and_kept() {
    let Some(session) = open("/settings").await else {
        return;
    };
    let page = &session.page;
    let field = page.locator("#context-path");
    wait_for_present(&field).await;
    field.fill("AGENTS.md", None).await.expect("type path");
    page.locator("#context-path ~ button")
        .click(None)
        .await
        .expect("press Simpan");
    let status = page.locator("#context-path ~ span[role=\"status\"]");
    let mut text = String::new();
    for _ in 0..60 {
        text = status
            .text_content()
            .await
            .expect("status")
            .unwrap_or_default();
        if text.contains("Konteks disimpan: AGENTS.md") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(
        text.contains("Konteks disimpan: AGENTS.md"),
        "save not confirmed: {text}"
    );

    page.reload(None).await.expect("reload");
    let field = page.locator("#context-path");
    wait_for_present(&field).await;
    let mut value = String::new();
    for _ in 0..60 {
        value = field.input_value(None).await.expect("value");
        if value == "AGENTS.md" {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert_eq!(value, "AGENTS.md", "context path not kept after reload");

    field.fill("", None).await.expect("clear");
    page.locator("#context-path ~ button")
        .click(None)
        .await
        .expect("press Simpan to disable");
    finish(session).await;
}

/// Halaman Skills: buat skill, isi, simpan, buka lagi setelah reload, lalu hapus (dua klik).
#[tokio::test]
async fn web_skills_create_edit_and_delete() {
    let Some(session) = open("/skills").await else {
        return;
    };
    let page = &session.page;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!("uji-skill-{stamp}");
    let input = page.locator("#skill-new-name");
    wait_for_present(&input).await;
    input.fill(&name, None).await.expect("type name");
    page.locator("#skill-new-name ~ button")
        .click(None)
        .await
        .expect("press Buat");

    let content = page.locator("#skill-content");
    wait_for_present(&content).await;
    content
        .fill(
            "---\ndescription: Skill uji otomatis\n---\n# Uji\nIsi uji.",
            None,
        )
        .await
        .expect("type content");
    page.locator("#skill-save")
        .click(None)
        .await
        .expect("press Simpan");
    let status = page.locator("#skill-save ~ span[role=\"status\"]");
    let mut text = String::new();
    for _ in 0..60 {
        text = status
            .text_content()
            .await
            .expect("status")
            .unwrap_or_default();
        if text.contains("Tersimpan") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(
        text.contains(&format!("Tersimpan: {name}")),
        "save not confirmed: {text}"
    );

    page.reload(None).await.expect("reload");
    let row = page.locator(format!("button:has-text(\"{name}\")")).first();
    wait_for_present(&row).await;
    row.click(None).await.expect("open skill");
    let editor = page.locator("#skill-content");
    wait_for_present(&editor).await;
    let mut value = String::new();
    for _ in 0..60 {
        value = editor.input_value(None).await.expect("value");
        if value.contains("Isi uji.") {
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(
        value.contains("Isi uji."),
        "content not restored after reload: {value}"
    );

    page.locator("#skill-delete")
        .click(None)
        .await
        .expect("first hapus click");
    page.locator("#skill-delete")
        .click(None)
        .await
        .expect("confirm hapus");
    let mut gone = false;
    for _ in 0..60 {
        if page
            .locator(format!("button:has-text(\"{name}\")"))
            .count()
            .await
            .unwrap_or(1)
            == 0
        {
            gone = true;
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    assert!(gone, "skill still listed after delete");
    finish(session).await;
}
