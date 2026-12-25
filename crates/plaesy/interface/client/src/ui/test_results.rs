//! Ringkasan hasil tes dari keluaran tool terminal (AI Elements: Test Results). Hanya membaca baris
//! `test result:` dan `test ... FAILED` yang dicetak `cargo test`; tidak ada angka yang dibuat.

use dioxus::prelude::*;

/// Hasil tes yang dijumlahkan dari semua `test result:` dalam satu keluaran.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TestSummary {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
    pub failed_tests: Vec<String>,
}

/// Membaca ringkasan tes dari keluaran. `None` bila keluaran tidak memuat baris `test result:`.
#[must_use]
pub fn parse_summary(output: &str) -> Option<TestSummary> {
    let mut summary = TestSummary::default();
    let mut found = false;
    for line in output.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("test result:") {
            found = true;
            // Setiap bagian berbentuk "<status>. N <jenis>", mis. "ok. 21 passed". Yang dibaca hanya
            // dua kata terakhir, sehingga kata status di depan diabaikan.
            for part in rest.split(';') {
                let words: Vec<&str> = part.split_whitespace().collect();
                if let [.., count, kind] = words.as_slice() {
                    if let Ok(n) = count.parse::<usize>() {
                        match *kind {
                            "passed" => summary.passed += n,
                            "failed" => summary.failed += n,
                            "ignored" => summary.ignored += n,
                            _ => {}
                        }
                    }
                }
            }
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|rest| rest.strip_suffix(" FAILED"))
        {
            let name = name.split(" ...").next().unwrap_or(name).trim();
            summary.failed_tests.push(name.to_owned());
        }
    }
    found.then_some(summary)
}

/// Ringkasan hasil tes: jumlah lulus, gagal, dan dilewati, serta nama tes yang gagal.
#[component]
pub fn TestResults(summary: TestSummary) -> Element {
    let tone = if summary.failed == 0 {
        "text-muted-foreground"
    } else {
        "text-destructive"
    };
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Hasil tes",
            p { class: "font-medium", "Hasil tes" }
            p { class: "mt-1 text-xs {tone}",
                "{summary.passed} lulus, {summary.failed} gagal, {summary.ignored} dilewati"
            }
            if !summary.failed_tests.is_empty() {
                ul { class: "mt-2 flex list-none flex-col gap-1 p-0 font-mono text-xs text-destructive",
                    for (index, name) in summary.failed_tests.into_iter().enumerate() {
                        li { key: "{index}", class: "break-all", "{name}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_every_result_line_of_a_run() {
        let output = "running 2 tests\n\
            test a::one ... ok\n\
            test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.2s\n\
            test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.1s\n";
        let summary = parse_summary(output).expect("summary");
        assert_eq!(
            (summary.passed, summary.failed, summary.ignored),
            (24, 0, 1)
        );
        assert!(summary.failed_tests.is_empty());
    }

    #[test]
    fn names_the_failed_tests() {
        let output = "test bagus::lulus ... ok\n\
            test rusak::gagal ... FAILED\n\
            test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.0s\n";
        let summary = parse_summary(output).expect("summary");
        assert_eq!((summary.passed, summary.failed), (1, 1));
        assert_eq!(summary.failed_tests, vec!["rusak::gagal".to_owned()]);
    }

    #[test]
    fn output_without_a_result_line_has_no_summary() {
        assert_eq!(
            parse_summary("Compiling plaesy v0.0.1\nFinished dev profile\n"),
            None
        );
    }
}
