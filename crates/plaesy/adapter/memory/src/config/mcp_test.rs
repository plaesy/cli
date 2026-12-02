use super::*;

/// Regresi BUG-MEM-001: app yang tidak dikenal menghasilkan galat bertipe dengan kode keluar 2.
/// Fungsi ini tidak boleh memanggil `process::exit`, karena itu akan menghentikan proses tes.
#[test]
fn gap_bug_mem_001() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let error = runtime
        .block_on(run(
            Some("tidak-ada".to_owned()),
            false,
            "plaesy".to_owned(),
            "notes".to_owned(),
            None,
        ))
        .unwrap_err();
    match error {
        crate::memory::MemoryError::Exit { code, message } => {
            assert_eq!(code, 2);
            assert!(message.contains("unknown app 'tidak-ada'"), "{message}");
        }
        other => panic!("galat tidak terduga: {other:?}"),
    }
}
