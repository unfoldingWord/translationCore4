//! The conversation so far, as BT Servant gets it with each question.

use serde::Serialize;

/// The most pairs sent.
pub const MAX_PAIRS: usize = 10;
/// The longest question or answer of a pair, in UTF-16 units: BT Servant refuses a longer
/// one with `400` (`src/utils/history-validation.ts`).
pub const MAX_PAIR_FIELD_UNITS: usize = 16_000;
/// The most UTF-16 units of all pairs together. Chosen at definition (#1115): it keeps BT
/// Servant's own request to its model under its 200,000-byte cap, with room for its prompt.
pub const MAX_TOTAL_UNITS: usize = 60_000;

/// One finished question and its whole answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    #[serde(rename = "user_message")]
    pub question: String,
    #[serde(rename = "assistant_response")]
    pub answer: String,
}

impl Pair {
    /// One finished turn as BT Servant stores and expects it in `history`:
    /// `user_message` is formatted with the leading place, matching `Ask`.
    pub fn from_turn(place: &crate::Place, question: &crate::Question, answer: String) -> Self {
        Self {
            question: crate::message::message(place, question),
            answer,
        }
    }

    fn units(&self) -> usize {
        units(&self.question) + units(&self.answer)
    }

    fn fits(&self) -> bool {
        let fits = |text: &str| !text.is_empty() && units(text) <= MAX_PAIR_FIELD_UNITS;
        fits(&self.question) && fits(&self.answer)
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The history sent with a question, oldest first, always within BT Servant's limits.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct History(Vec<Pair>);

impl History {
    /// An empty history: a new conversation. It is still sent, as `[]`.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The history of finished `pairs`, oldest first. A pair with an empty or too long
    /// question or answer is left out; then only the newest [`MAX_PAIRS`] are kept, and the
    /// oldest are dropped until all together are at most [`MAX_TOTAL_UNITS`].
    pub fn from_finished(pairs: impl IntoIterator<Item = Pair>) -> Self {
        let fitting: Vec<Pair> = pairs.into_iter().filter(Pair::fits).collect();
        let mut kept = fitting[fitting.len().saturating_sub(MAX_PAIRS)..].to_vec();
        let mut total: usize = kept.iter().map(Pair::units).sum();
        let mut drop = 0;
        while total > MAX_TOTAL_UNITS {
            total -= kept[drop].units();
            drop += 1;
        }
        kept.drain(..drop);
        Self(kept)
    }

    pub fn pairs(&self) -> &[Pair] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn pair(q: usize, a: usize) -> Pair {
        Pair {
            question: "q".repeat(q),
            answer: "a".repeat(a),
        }
    }

    #[test]
    fn an_empty_history_is_sent_as_an_empty_array() {
        assert_eq!(
            serde_json::to_string(&History::empty()).ok().as_deref(),
            Some("[]")
        );
        let one = History::from_finished([pair(1, 2)]);
        assert_eq!(
            serde_json::to_string(&one).ok().as_deref(),
            Some(r#"[{"user_message":"q","assistant_response":"aa"}]"#)
        );
    }

    #[test]
    fn a_pair_past_a_field_limit_is_left_out_and_the_rest_kept() {
        let history = History::from_finished([
            pair(1, 1),
            pair(1, MAX_PAIR_FIELD_UNITS + 1),
            pair(0, 1),
            pair(2, 2),
        ]);
        assert_eq!(history.pairs(), &[pair(1, 1), pair(2, 2)]);
    }

    proptest! {
        #[test]
        fn history_keeps_the_newest_fitting_pairs_within_every_limit(
            sizes in proptest::collection::vec((0usize..17_000, 0usize..17_000), 0..20)
        ) {
            let pairs: Vec<Pair> = sizes.iter().map(|(q, a)| pair(*q, *a)).collect();
            let history = History::from_finished(pairs.clone());
            let kept = history.pairs();
            prop_assert!(kept.len() <= MAX_PAIRS);
            prop_assert!(kept.iter().map(Pair::units).sum::<usize>() <= MAX_TOTAL_UNITS);
            prop_assert!(kept.iter().all(Pair::fits));
            // What is kept is the newest run of the fitting pairs, in order.
            let fitting: Vec<Pair> = pairs.into_iter().filter(Pair::fits).collect();
            prop_assert!(fitting.ends_with(kept));
            // And no older fitting pair would have fit too.
            if let Some(older) = fitting.len().checked_sub(kept.len() + 1).map(|i| &fitting[i]) {
                let with = kept.iter().map(Pair::units).sum::<usize>() + older.units();
                prop_assert!(kept.len() == MAX_PAIRS || with > MAX_TOTAL_UNITS);
            }
            // The history reads back as BT Servant's array of entries.
            let json: serde_json::Value = serde_json::to_value(&history).expect("serializes");
            prop_assert_eq!(json.as_array().map(Vec::len), Some(kept.len()));
        }
    }
}
