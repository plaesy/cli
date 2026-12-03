use super::*;

fn slide(title: &str) -> Slide {
    Slide {
        title: Some(title.to_owned()),
        ..Slide::default()
    }
}

#[test]
fn empty_deck_is_valid() {
    assert_eq!(validate(&Deck::default()), Ok(()));
}

#[test]
fn deck_at_slide_limit_is_valid() {
    let deck = Deck {
        slides: vec![Slide::default(); MAX_SLIDES],
        ..Deck::default()
    };
    assert_eq!(validate(&deck), Ok(()));
}

#[test]
fn deck_over_slide_limit_is_rejected() {
    let deck = Deck {
        slides: vec![Slide::default(); MAX_SLIDES + 1],
        ..Deck::default()
    };
    assert_eq!(
        validate(&deck),
        Err(DeckError::TooManySlides {
            count: MAX_SLIDES + 1,
            max: MAX_SLIDES,
        })
    );
}

#[test]
fn oversized_notes_name_their_slide() {
    let deck = Deck {
        slides: vec![
            slide("ok"),
            Slide {
                notes: Some("x".repeat(MAX_TEXT_BYTES + 1)),
                ..Slide::default()
            },
        ],
        ..Deck::default()
    };
    assert_eq!(
        validate(&deck),
        Err(DeckError::TextTooLong {
            slide: 2,
            bytes: MAX_TEXT_BYTES + 1,
            max: MAX_TEXT_BYTES,
        })
    );
}

#[test]
fn json_round_trip_keeps_every_field() {
    let deck = Deck {
        theme: Some("Tema A".to_owned()),
        slides: vec![Slide {
            layout: Some("Judul dan isi".to_owned()),
            title: Some("Halo".to_owned()),
            body: vec!["satu".to_owned(), "dua".to_owned()],
            notes: Some("catatan".to_owned()),
        }],
        lost: vec![Loss {
            slide: Some(1),
            kind: "picture".to_owned(),
            detail: "gambar tidak didukung".to_owned(),
        }],
    };
    let text = serde_json::to_string(&deck).expect("encode deck");
    let back: Deck = serde_json::from_str(&text).expect("decode deck");
    assert_eq!(back, deck);
}
