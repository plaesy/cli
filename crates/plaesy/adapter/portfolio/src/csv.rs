//! Parser dan penulis CSV sederhana (RFC 4180): kutip ganda, `""` sebagai kutip, dan baris baru dalam kutip.

/// Galat parsing CSV.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("tanda kutip tidak ditutup sebelum akhir berkas")]
pub struct CsvError;

/// Memecah teks CSV menjadi baris dan kolom. Baris kosong di akhir dilewati.
///
/// # Errors
///
/// [`CsvError`] bila ada kutip yang tidak ditutup.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            other => field.push(other),
        }
    }
    if in_quotes {
        return Err(CsvError);
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    Ok(rows)
}

/// Menulis satu kolom. Kolom yang berisi koma, kutip, atau baris baru diberi kutip.
#[must_use]
pub fn escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

#[cfg(test)]
#[path = "csv_test.rs"]
mod csv_test;
