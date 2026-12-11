use proptest::prelude::*;
use std::collections::BTreeSet;
use tc_api::create::{BurritoBookReview, UsfmVerdict};
use tc_api::create::{BurritoFound, BurritoMeta, Details, UsfmProblem};
use tc_api::ids::BurritoReviewId;
use tc_api::ids::{RequestId, UploadId};
use tc_api::shown::Direction;
use tc_core::BookId;
use tc_ui::app::burrito_books::*;

fn request(n: u8) -> RequestId {
    RequestId::from_bytes([n; 16])
}
fn review() -> Box<BurritoBookReview> {
    Box::new(BurritoBookReview {
        review: BurritoReviewId::parse(&"0".repeat(64)).unwrap(),
        differences: vec![],
        references: vec![],
        found: BurritoFound {
            details: Details {
                name: "Fixture".into(),
                language_name: "English".into(),
                code: "en".into(),
                door43_code: None,
                direction: Direction::Ltr,
                font: "Noto Sans (default)".into(),
            },
            meta: BurritoMeta::default(),
            guess: None,
            books: vec![BookId::Titus, BookId::Jonah],
            carried: vec![],
        },
        rows: vec![
            UsfmVerdict::Book {
                book: BookId::Titus,
            },
            UsfmVerdict::Refused(UsfmProblem::Exists {
                book: BookId::Jonah,
            }),
        ],
    })
}
fn read(pick: u32) -> Event {
    Event::Read {
        pick,
        result: Ok((UploadId::parse(&"0".repeat(32)).unwrap(), review())),
    }
}
fn ready() -> State {
    next(
        next(
            State::Empty,
            Event::Pick {
                name: "fixture.zip".into(),
                pick: 1,
            },
        ),
        read(1),
    )
}

#[test]
fn cancelled_or_replaced_pick_never_accepts_a_late_review() {
    let reading = next(
        State::Empty,
        Event::Pick {
            name: "first.zip".into(),
            pick: 1,
        },
    );
    assert_eq!(
        next(next(reading.clone(), Event::Back), read(1)),
        State::Empty
    );
    let replaced = next(
        reading,
        Event::Pick {
            name: "second.zip".into(),
            pick: 2,
        },
    );
    assert_eq!(next(replaced.clone(), read(1)), replaced);
}

proptest! {
    #[test]
    fn a_lost_add_retries_the_same_body_and_existing_books_cannot_be_selected(retries in 1usize..30) {
        let mut state = ready();
        state.transition(Event::Toggle(BookId::Titus));
        state.transition(Event::Toggle(BookId::Jonah));
        prop_assert_eq!(&state.ready().unwrap().selected, &BTreeSet::from([BookId::Titus]));
        state.transition(Event::Add(request(1)));
        let expected = state.clone();
        for _ in 0..retries {
            state.transition(Event::Toggle(BookId::Titus));
            prop_assert_eq!(&state, &expected);
            state.transition(Event::Lost("no answer".into()));
            state.transition(Event::Add(request(2)));
            prop_assert_eq!(&state, &expected, "INV-BURRITO-RETRY: lost answers keep the request and its selected books");
        }
    }
}

#[test]
fn a_zip_with_two_missing_books_requires_an_explicit_choice() {
    let mut found = review();
    found.rows[1] = UsfmVerdict::Book {
        book: BookId::Jonah,
    };
    let mut state = next(
        next(
            State::Empty,
            Event::Pick {
                name: "two-books.zip".into(),
                pick: 1,
            },
        ),
        Event::Read {
            pick: 1,
            result: Ok((UploadId::parse(&"0".repeat(32)).unwrap(), found)),
        },
    );
    assert!(
        state.ready().unwrap().selected.is_empty(),
        "INV-BURRITO-CHOICE: picking a ZIP selects no books"
    );
    assert!(
        !state.can_add(),
        "INV-BURRITO-CHOICE: Add waits for the person's choice"
    );
    state.transition(Event::Add(request(1)));
    assert!(matches!(state, State::Ready { .. }));
    state.transition(Event::Toggle(BookId::Titus));
    state.transition(Event::Add(request(2)));
    let State::Adding { form, .. } = state else {
        panic!("the chosen book can add")
    };
    assert_eq!(
        form.selected,
        BTreeSet::from([BookId::Titus]),
        "INV-BURRITO-CHOICE: only the chosen book is sent"
    );
}
