use super::*;

#[test]
fn parses_quoted_commas_escaped_quotes_and_embedded_newlines() {
    let rows = parse("id,title\np1,\"Rapat, sprint\"\np2,\"Kata \"\"kunci\"\"\nbaris dua\"\n")
        .expect("parse");
    assert_eq!(
        rows,
        vec![
            vec!["id".to_owned(), "title".to_owned()],
            vec!["p1".to_owned(), "Rapat, sprint".to_owned()],
            vec!["p2".to_owned(), "Kata \"kunci\"\nbaris dua".to_owned()],
        ]
    );
}

#[test]
fn crlf_and_trailing_blank_lines_are_accepted() {
    let rows = parse("a,b\r\n1,2\r\n\r\n").expect("parse");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1], vec!["1".to_owned(), "2".to_owned()]);
}

#[test]
fn unterminated_quote_is_an_error() {
    assert_eq!(parse("a,\"tidak ditutup\n"), Err(CsvError));
}

#[test]
fn escape_quotes_only_what_needs_it() {
    assert_eq!(escape("biasa"), "biasa");
    assert_eq!(escape("a,b"), "\"a,b\"");
    assert_eq!(escape("say \"hi\""), "\"say \"\"hi\"\"\"");
}
