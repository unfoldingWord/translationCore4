//! The ask's transition function over generated event orders.

use proptest::prelude::*;
use tc_bts::BtsError;
use tc_bts::machine::{AskEvent, AskState, Frame, StreamEvent, step};

fn events() -> impl Strategy<Value = AskEvent> {
    prop_oneof![
        "[a-z ]{0,8}".prop_map(|text| AskEvent::Frame(Frame::Progress { text })),
        prop_oneof![Just("status_queued"), Just("status_thinking")]
            .prop_map(|key| AskEvent::Frame(Frame::Status { key: key.into() })),
        proptest::option::of("[a-z]{1,8}")
            .prop_map(|answer| AskEvent::Frame(Frame::Complete { answer })),
        Just(AskEvent::Frame(Frame::Error)),
        Just(AskEvent::Frame(Frame::Keepalive)),
        Just(AskEvent::Frame(Frame::Ignored)),
        Just(AskEvent::Closed),
        Just(AskEvent::TimeUp),
        Just(AskEvent::Stop),
        Just(AskEvent::Broke(BtsError::Offline)),
    ]
}

proptest! {
    #[test]
    fn inv_bts_answer_is_whole_or_marked(order in proptest::collection::vec(events(), 0..30)) {
        let mut state = AskState::Waiting;
        let mut pieces = String::new();
        let mut completes = 0;
        let mut ended_by: Option<AskEvent> = None;
        for event in order {
            let was_ended = state.has_ended();
            let (next, told) = step(state.clone(), event.clone());
            if was_ended {
                prop_assert_eq!(&next, &state, "an ended answer takes no event");
                prop_assert_eq!(told, None);
                continue;
            }
            match &told {
                Some(StreamEvent::Piece(text)) => pieces.push_str(text),
                Some(StreamEvent::Complete(answer)) => {
                    completes += 1;
                    prop_assert_eq!(&next, &AskState::Done(answer.clone()));
                }
                _ => {}
            }
            if next.has_ended() {
                ended_by = Some(event);
            }
            state = next;
        }
        match &state {
            AskState::Done(answer) => {
                prop_assert!(
                    matches!(ended_by, Some(AskEvent::Frame(Frame::Complete { .. }))),
                    "INV-BTS-ANSWER-IS-WHOLE-OR-MARKED: done without complete"
                );
                prop_assert_eq!(completes, 1);
                if let Some(AskEvent::Frame(Frame::Complete { answer: None })) = &ended_by {
                    prop_assert_eq!(answer, &pieces);
                }
            }
            AskState::Stopped { so_far } | AskState::Failed { so_far, .. } => {
                prop_assert_eq!(completes, 0, "INV-BTS-ANSWER-IS-WHOLE-OR-MARKED");
                prop_assert_eq!(so_far, &pieces, "the text so far is every piece");
            }
            AskState::Waiting | AskState::Queued | AskState::Streaming { .. } => {
                prop_assert_eq!(completes, 0);
                prop_assert_eq!(state.so_far(), pieces.as_str());
            }
        }
    }
}
