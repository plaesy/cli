//! Bounded, workspace-confined file search for the chat agent.

use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde_json::Value;
use walkdir::WalkDir;

fn wildcard(pattern: &str, value: &str) -> bool {
    let (mut p, mut v, mut star, mut retry) = (0, 0, None, 0);
    let (pat, text) = (pattern.as_bytes(), value.as_bytes());
    while v < text.len() {
        if p < pat.len() && (pat[p] == b'?' || pat[p] == text[v]) {
            p += 1;
            v += 1;
        } else if p < pat.len() && pat[p] == b'*' {
            star = Some(p);
            p += 1;
            retry = v;
        } else if let Some(s) = star {
            p = s + 1;
            retry += 1;
            v = retry;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == b'*' {
        p += 1;
    }
    p == pat.len()
}

const MAX_RESULTS: usize = 100;
const MAX_OUTPUT_BYTES: usize = 64 * 1024;

pub(super) fn search(root: &Path, input: &Value) -> Result<String, String> {
    let pattern = input
        .get("pattern")
        .and_then(Value::as_str)
        .ok_or_else(|| "argumen 'pattern' wajib berupa teks".to_owned())?;
    if pattern.is_empty() {
        return Err("pattern tidak boleh kosong".to_owned());
    }
    let target = input
        .get("target")
        .and_then(Value::as_str)
        .unwrap_or("content");
    if !matches!(target, "content" | "files") {
        return Err("target harus 'content' atau 'files'".to_owned());
    }
    let root = fs::canonicalize(root).map_err(|_| "folder kerja tidak tersedia".to_owned())?;
    let base = input.get("path").and_then(Value::as_str).unwrap_or(".");
    let base = resolve(&root, base)?;
    let limit = input
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(50)
        .clamp(1, MAX_RESULTS as u64) as usize;
    let offset = input.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let output_mode = input
        .get("output_mode")
        .and_then(Value::as_str)
        .unwrap_or("content");
    if !matches!(output_mode, "content" | "files_only" | "count") {
        return Err("output_mode harus 'content', 'files_only', atau 'count'".to_owned());
    }
    if target == "files" && output_mode != "content" {
        return Err("output_mode hanya berlaku untuk target content".to_owned());
    }
    let regex = if target == "content" {
        Some(Regex::new(pattern).map_err(|_| "pattern regex tidak valid".to_owned())?)
    } else {
        None
    };
    let file_filter = input.get("file_glob").and_then(Value::as_str);
    if let Some(filter) = file_filter {
        if filter.is_empty() {
            return Err("file_glob tidak boleh kosong".to_owned());
        }
    }

    let mut rows = Vec::new();
    let walker = WalkDir::new(&base).follow_links(false).into_iter();
    for entry in walker.filter_entry(|entry| entry.depth() == 0 || !entry.file_type().is_symlink())
    {
        let entry = entry.map_err(|_| "tidak bisa membaca folder workspace".to_owned())?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let relative = path
            .strip_prefix(&root)
            .map_err(|_| "path keluar dari folder kerja".to_owned())?;
        let shown = relative.to_string_lossy().replace('\\', "/");
        if let Some(filter) = file_filter {
            if !wildcard(filter, &shown)
                && !wildcard(
                    filter,
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .as_ref(),
                )
            {
                continue;
            }
        }
        if target == "files" {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if wildcard(pattern, name.as_ref()) || wildcard(pattern, &shown) {
                rows.push(shown);
            }
        } else if fs::metadata(path).is_ok_and(|metadata| metadata.len() <= 1024 * 1024) {
            let Ok(bytes) = fs::read(path) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let matches: Vec<(usize, &str)> = text
                .lines()
                .enumerate()
                .filter(|(_, line)| regex.as_ref().is_some_and(|re| re.is_match(line)))
                .take(offset.saturating_add(limit).saturating_add(1))
                .collect();
            match output_mode {
                "files_only" if !matches.is_empty() => rows.push(shown),
                "count" if !matches.is_empty() => rows.push(format!("{shown}: {}", matches.len())),
                "content" => rows.extend(
                    matches
                        .into_iter()
                        .map(|(index, line)| format!("{shown}:{}:{line}", index + 1)),
                ),
                _ => {}
            }
        }
        if rows.len() >= offset.saturating_add(limit).saturating_add(1) {
            break;
        }
    }
    let total = rows.len();
    let page: Vec<_> = rows.into_iter().skip(offset).take(limit).collect();
    let mut output = page.join("\n");
    if total > offset.saturating_add(limit) {
        output.push_str("\n[terpotong: gunakan offset untuk hasil berikutnya]");
    }
    if output.len() > MAX_OUTPUT_BYTES {
        let mut end = MAX_OUTPUT_BYTES;
        while !output.is_char_boundary(end) {
            end -= 1;
        }
        output.truncate(end);
        output.push_str("\n[terpotong: batas output pencarian]");
    }
    if output.is_empty() {
        output.push_str("(tidak ada hasil)");
    }
    Ok(output)
}

fn resolve(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if path
        .components()
        .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err("path harus relatif dan tidak boleh keluar dari folder kerja".to_owned());
    }
    let resolved =
        fs::canonicalize(root.join(path)).map_err(|_| "path tidak ditemukan".to_owned())?;
    if !resolved.starts_with(root) {
        return Err("path keluar dari folder kerja".to_owned());
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn searches_content_and_filename_under_root() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/a.txt"), "alpha\nbeta alpha\n").unwrap();
        assert!(search(dir.path(), &json!({"pattern":"alpha"}))
            .unwrap()
            .contains("sub/a.txt:1:alpha"));
        assert_eq!(
            search(dir.path(), &json!({"pattern":"*.txt","target":"files"})).unwrap(),
            "sub/a.txt"
        );
        assert_eq!(
            search(
                dir.path(),
                &json!({"pattern":"alpha","output_mode":"count"})
            )
            .unwrap(),
            "sub/a.txt: 2"
        );
    }

    #[test]
    fn refuses_escape_and_invalid_patterns() {
        let dir = tempfile::tempdir().unwrap();
        assert!(search(dir.path(), &json!({"pattern":"x","path":"../"})).is_err());
        assert!(search(dir.path(), &json!({"pattern":"["})).is_err());
    }
}
