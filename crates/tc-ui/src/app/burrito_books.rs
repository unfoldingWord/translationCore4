//! Add a book from a Burrito: the pure upload/review/add lifecycle.
pub mod words;

use std::collections::BTreeSet;
use tc_api::create::{BurritoBookReview, UsfmVerdict};
use tc_api::ids::{RequestId, UploadId};
use tc_core::BookId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ready {
    pub upload: UploadId,
    pub name: String,
    pub review: Box<BurritoBookReview>,
    pub selected: BTreeSet<BookId>,
}

impl Ready {
    fn refreshed(mut self, review: Box<BurritoBookReview>) -> Self {
        let available = available(&review);
        self.selected.retain(|book| available.contains(book));
        self.review = review;
        self
    }
}

fn available(review: &BurritoBookReview) -> BTreeSet<BookId> {
    review
        .rows
        .iter()
        .filter_map(|row| match row {
            UsfmVerdict::Book { book } => Some(*book),
            UsfmVerdict::Refused(_) => None,
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Empty,
    Reading {
        name: String,
        pick: u32,
    },
    Refused {
        name: String,
        error: String,
    },
    Ready {
        form: Ready,
        error: Option<String>,
    },
    Adding {
        form: Ready,
        request: RequestId,
    },
    Lost {
        form: Ready,
        request: RequestId,
        error: String,
    },
    Done,
}

pub enum Event {
    Pick {
        name: String,
        pick: u32,
    },
    Read {
        pick: u32,
        result: Result<(UploadId, Box<BurritoBookReview>), String>,
    },
    Toggle(BookId),
    Add(RequestId),
    Refresh {
        review: Box<BurritoBookReview>,
        error: String,
    },
    Lost(String),
    Refused(String),
    Done,
    Back,
}

impl State {
    pub fn ready(&self) -> Option<&Ready> {
        match self {
            Self::Ready { form, .. } | Self::Adding { form, .. } | Self::Lost { form, .. } => {
                Some(form)
            }
            _ => None,
        }
    }
    pub fn busy(&self) -> bool {
        matches!(self, Self::Reading { .. } | Self::Adding { .. })
    }
    pub fn can_add(&self) -> bool {
        matches!(self, Self::Ready { form, .. } | Self::Lost { form, .. } if !form.selected.is_empty())
    }
    pub fn waits(&self, pick: u32) -> bool {
        matches!(self, Self::Reading { pick: held, .. } if *held == pick)
    }
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Refused { error, .. } | Self::Lost { error, .. } => Some(error),
            Self::Ready { error, .. } => error.as_deref(),
            _ => None,
        }
    }
    pub fn transition(&mut self, event: Event) {
        *self = next(std::mem::take(self), event);
    }
}

#[must_use]
pub fn next(state: State, event: Event) -> State {
    match (state, event) {
        (
            state @ State::Adding { .. },
            Event::Pick { .. } | Event::Back | Event::Toggle(_) | Event::Add(_),
        ) => state,
        (_, Event::Pick { name, pick }) => State::Reading { name, pick },
        (State::Reading { name, pick: held }, Event::Read { pick, result }) if held == pick => {
            match result {
                Ok((upload, review)) => State::Ready {
                    form: Ready {
                        upload,
                        name,
                        selected: BTreeSet::new(),
                        review,
                    },
                    error: None,
                },
                Err(error) => State::Refused { name, error },
            }
        }
        (State::Ready { mut form, .. } | State::Lost { mut form, .. }, Event::Toggle(book)) => {
            if available(&form.review).contains(&book) && !form.selected.remove(&book) {
                form.selected.insert(book);
            }
            State::Ready { form, error: None }
        }
        (State::Ready { form, .. }, Event::Add(request)) if !form.selected.is_empty() => {
            State::Adding { form, request }
        }
        (State::Lost { form, request, .. }, Event::Add(_)) => State::Adding { form, request },
        (State::Adding { form, .. }, Event::Refresh { review, error }) => State::Ready {
            form: form.refreshed(review),
            error: Some(error),
        },
        (State::Adding { form, request }, Event::Lost(error)) => State::Lost {
            form,
            request,
            error,
        },
        (State::Adding { form, .. }, Event::Refused(error)) => State::Ready {
            form,
            error: Some(error),
        },
        (State::Adding { .. }, Event::Done) => State::Done,
        (_, Event::Back) => State::Empty,
        (state, _) => state,
    }
}
