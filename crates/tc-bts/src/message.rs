//! What a question is about, the question, and the message text built from both.

use tc_core::{BookId, ChapterNo, FrameNo, StoryNo, VerseNo};

/// What the question is about: a verse, or a frame of an Open Bible Story.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Verse {
        book: BookId,
        chapter: ChapterNo,
        verse: VerseNo,
    },
    Frame {
        story: StoryNo,
        frame: FrameNo,
    },
}

impl Place {
    /// "Titus 1:3", or "Open Bible Stories 12:3" (story, then frame). The book name is
    /// English whatever the interface language: BT Servant reads it.
    fn label(&self) -> String {
        match self {
            Self::Verse {
                book,
                chapter,
                verse,
            } => format!("{} {chapter}:{verse}", book.english_name()),
            Self::Frame { story, frame } => format!("Open Bible Stories {story}:{frame}"),
        }
    }
}

/// The longest question, in characters.
pub const MAX_QUESTION_CHARS: usize = 4_000;

/// A question as the person typed it: not blank, at most [`MAX_QUESTION_CHARS`] characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QuestionError {
    #[error("the question is empty")]
    Empty,
    #[error("the question is longer than {MAX_QUESTION_CHARS} characters")]
    TooLong,
}

impl Question {
    pub fn new(text: &str) -> Result<Self, QuestionError> {
        if text.trim().is_empty() {
            Err(QuestionError::Empty)
        } else if text.chars().count() > MAX_QUESTION_CHARS {
            Err(QuestionError::TooLong)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The `message` BT Servant gets: the place, a blank line, the question. BT Servant reads a
/// message that starts with `#word` or `@word` as a command that changes its mode or
/// language for every later question, so the place always leads
/// (INV-BTS-PLACE-LEADS-THE-MESSAGE).
pub(crate) fn message(place: &Place, question: &Question) -> String {
    format!("{}\n\n{}", place.label(), question.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn titus_1_3() -> Place {
        Place::Verse {
            book: "TIT".parse::<BookId>().expect("Titus"),
            chapter: ChapterNo::new(1).expect("1"),
            verse: VerseNo::new(3).expect("3"),
        }
    }

    #[test]
    fn the_place_is_written_book_chapter_verse_or_story_frame() {
        let question = Question::new("#notes what is this?").expect("a question");
        assert_eq!(
            message(&titus_1_3(), &question),
            "Titus 1:3\n\n#notes what is this?"
        );
        let frame = Place::Frame {
            story: StoryNo::new(12).expect("12"),
            frame: FrameNo::new(3),
        };
        let question = Question::new("@es who?").expect("a question");
        assert_eq!(
            message(&frame, &question),
            "Open Bible Stories 12:3\n\n@es who?"
        );
    }

    #[test]
    fn a_question_is_not_blank_or_too_long() {
        assert_eq!(Question::new(" \n"), Err(QuestionError::Empty));
        assert_eq!(
            Question::new(&"a".repeat(MAX_QUESTION_CHARS + 1)),
            Err(QuestionError::TooLong)
        );
        assert!(Question::new(&"é".repeat(MAX_QUESTION_CHARS)).is_ok());
    }

    fn places() -> impl Strategy<Value = Place> {
        prop_oneof![
            (1u8..=66, 1u16..200, 1u16..200).prop_map(|(book, chapter, verse)| Place::Verse {
                book: BookId::ALL[usize::from(book) - 1],
                chapter: ChapterNo::new(chapter).expect("from 1"),
                verse: VerseNo::new(verse).expect("from 1"),
            }),
            (1u8..=50, 0u16..100).prop_map(|(story, frame)| Place::Frame {
                story: StoryNo::new(story).expect("1 to 50"),
                frame: FrameNo::new(frame),
            }),
        ]
    }

    proptest! {
        #[test]
        fn inv_bts_place_leads_the_message(
            place in places(),
            lead in prop_oneof![Just("#"), Just("@"), Just(""), Just(" @")],
            rest in "\\PC{1,200}",
        ) {
            let Ok(question) = Question::new(&format!("{lead}{rest}")) else {
                return Ok(());
            };
            let sent = message(&place, &question);
            prop_assert!(
                !sent.starts_with(['#', '@']) && !sent.trim_start().starts_with(['#', '@']),
                "INV-BTS-PLACE-LEADS-THE-MESSAGE: {sent:?}"
            );
            prop_assert!(sent.ends_with(question.as_str()));
        }
    }
}
