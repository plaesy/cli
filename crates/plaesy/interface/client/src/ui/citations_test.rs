use super::*;

fn known() -> Vec<String> {
    vec!["notas.txt".to_owned(), "sub/b.md".to_owned()]
}

#[test]
fn a_known_path_becomes_a_citation_between_text_segments() {
    let parts = segments("Isi [[notas.txt]] adalah kode.", &known());
    assert_eq!(
        parts,
        vec![
            Segment::Text("Isi ".to_owned()),
            Segment::Cite("notas.txt".to_owned()),
            Segment::Text(" adalah kode.".to_owned()),
        ]
    );
}

#[test]
fn a_path_that_was_not_read_stays_plain_text() {
    let parts = segments("Lihat [[rahasia.env]] sekarang.", &known());
    assert!(parts.iter().all(|part| matches!(part, Segment::Text(_))));
    let joined: String = parts
        .into_iter()
        .map(|part| match part {
            Segment::Text(text) => text,
            Segment::Cite(_) => unreachable!("no citation for an unread path"),
        })
        .collect();
    assert_eq!(
        joined, "Lihat [[rahasia.env]] sekarang.",
        "the marker text is kept, not dropped"
    );
}

#[test]
fn several_citations_in_one_reply_keep_their_order() {
    let parts = segments("[[notas.txt]] lalu [[sub/b.md]].", &known());
    let cites: Vec<&str> = parts
        .iter()
        .filter_map(|part| match part {
            Segment::Cite(path) => Some(path.as_str()),
            Segment::Text(_) => None,
        })
        .collect();
    assert_eq!(cites, vec!["notas.txt", "sub/b.md"]);
}

#[test]
fn an_unclosed_marker_and_plain_text_are_left_alone() {
    let text = "tanpa penutup [[notas.txt dan teks biasa";
    let joined: String = segments(text, &known())
        .into_iter()
        .map(|part| match part {
            Segment::Text(value) => value,
            Segment::Cite(_) => String::new(),
        })
        .collect();
    assert_eq!(joined, text);
    assert_eq!(
        segments("tidak ada penanda", &known()),
        vec![Segment::Text("tidak ada penanda".to_owned())]
    );
}

#[test]
fn an_empty_or_multiline_marker_is_not_a_citation() {
    assert!(segments("[[]]", &known())
        .iter()
        .all(|part| matches!(part, Segment::Text(_))));
    assert!(segments("[[notas.txt\n]]", &known())
        .iter()
        .all(|part| matches!(part, Segment::Text(_))));
}
