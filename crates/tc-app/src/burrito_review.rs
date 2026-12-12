//! The review of a foreign Burrito against the receiving project's immutable snapshot.

use ring::digest;
use std::collections::{BTreeMap, BTreeSet};
use tc_api::create::{
    BurritoBookReview, BurritoDifference, BurritoDifferenceKind as Kind,
    BurritoReferenceDifference, BurritoReferenceProblem as Problem, Claims, UsfmVerdict,
};
use tc_api::ids::{BurritoReviewId, ProjectId};
use tc_api::refusal::CreateRefusal;
use tc_api::{ApiError, Refusal};
use tc_journal::{Record, RecordKey};
use tc_versification::{BookCode, Scheme, StandardScheme, VerseRef, Versification};

use crate::burrito::Burrito;
use crate::counters::CountingSnapshot;

fn failed(reason: impl ToString) -> ApiError {
    ApiError::Refused(Refusal::Create(CreateRefusal::Failed {
        reason: reason.to_string(),
    }))
}

fn words(value: &tc_journal::Json) -> String {
    match value {
        tc_journal::Json::Str(text) => text.to_string(),
        _ => String::from_utf8_lossy(&value.to_canonical()).into_owned(),
    }
}

fn fields(records: &[Record]) -> BTreeMap<String, (Kind, tc_journal::Json)> {
    let mut out = BTreeMap::new();
    for record in records {
        match record {
            Record::ProjectMeta {
                field,
                value: Some(value),
            } => {
                let field = field.path();
                let kind = if field == "languages" {
                    Kind::Language
                } else if field.starts_with("identification.")
                    && field != "identification.description"
                {
                    Kind::Identity
                } else {
                    Kind::Metadata
                };
                out.insert(field, (kind, value.clone()));
            }
            Record::Setting {
                key,
                value: Some(value),
            } => {
                out.insert(
                    format!("settings.{}", key.as_str()),
                    (Kind::Settings, value.clone()),
                );
            }
            Record::Pins { group, value } => {
                for (slot, value) in &value.0 {
                    out.insert(
                        format!("{group:?}.{}", slot.as_str()),
                        (Kind::Sources, value.0.clone()),
                    );
                }
            }
            Record::ResourcesExtra {
                key,
                value: Some(value),
            } => {
                out.insert(
                    format!("resources.{key:?}"),
                    (Kind::Metadata, value.clone()),
                );
            }
            _ => {}
        }
    }
    out
}

fn scheme(records: &[Record], guessed: Option<&str>) -> Result<(String, Versification), ApiError> {
    if let Some(value) = records.iter().find_map(|record| match record {
        Record::Versification { value } => Some(value),
        _ => None,
    }) {
        let vrs = Versification::from_json(&value.bytes).map_err(failed)?;
        Ok((value.name.as_deref().unwrap_or("vrs.json").to_owned(), vrs))
    } else {
        let scheme = guessed
            .and_then(StandardScheme::from_name)
            .unwrap_or(StandardScheme::DEFAULT);
        Ok((
            scheme.name().to_owned(),
            scheme.scheme().versification().clone(),
        ))
    }
}

fn sidecar_sources(records: &[Record], context: &[Record]) -> Vec<BurritoDifference> {
    use tc_journal::keys::PinGroup;
    use tc_journal::pins::{Collection, Ladder, LanguageSets, SlotPin};
    use tc_journal::record::CheckValue;
    let group = |wanted| {
        context.iter().find_map(|record| match record {
            Record::Pins { group, value } if *group == wanted => Some(value),
            _ => None,
        })
    };
    let ladder = LanguageSets {
        primary: group(PinGroup::Primary).cloned(),
        fallback: group(PinGroup::Fallback).cloned(),
    };
    let mut distinct = BTreeSet::new();
    for record in records {
        let compared = match record {
            Record::Check {
                key,
                value: CheckValue::Decision(decision),
            } => key.book().and_then(|book| {
                let target = ladder.resolution(key.tool, Collection::Book(book));
                let resource = target.as_ref().and_then(|target| target.resource());
                (!resource.is_some_and(|resource| resource.same_resource(&decision.resource))).then(
                    || {
                        (
                            format!("{} · {:?}", book.code(), key.tool),
                            resource.map(ToString::to_string),
                            Some(decision.resource.to_string()),
                        )
                    },
                )
            }),
            Record::Alignment { book, value, .. } => {
                let slot = match book.testament() {
                    tc_core::Testament::Old => "ot",
                    tc_core::Testament::New => "nt",
                };
                let pin = group(PinGroup::OriginalLanguage)
                    .and_then(|group| group.slot(slot))
                    .and_then(SlotPin::read);
                let pin = pin.as_ref().and_then(SlotPin::usable);
                let matches = value
                    .source
                    .as_ref()
                    .zip(pin)
                    .is_some_and(|(source, pin)| source.same_resource(&pin.resource));
                let has_source =
                    pin.is_some() || value.source.is_some() || !value.source_version.is_empty();
                (has_source && !matches).then(|| {
                    (
                        format!("{} · Alignment", book.code()),
                        pin.map(|pin| pin.resource.to_string()),
                        value.source.as_ref().map(ToString::to_string).or_else(|| {
                            (!value.source_version.is_empty())
                                .then(|| value.source_version.to_string())
                        }),
                    )
                })
            }
            _ => None,
        };
        if let Some(row) = compared {
            distinct.insert(row);
        }
    }
    distinct
        .into_iter()
        .map(|(field, current, incoming)| BurritoDifference {
            kind: Kind::Sources,
            field,
            current,
            incoming,
        })
        .collect()
}

pub(crate) fn review(
    burrito: &Burrito,
    snapshot: &CountingSnapshot,
    project: &ProjectId,
) -> Result<(BurritoBookReview, Vec<Record>), ApiError> {
    let context = snapshot.book_import_context();
    let current = fields(&context);
    let incoming = fields(&burrito.records);
    let keys: BTreeSet<_> = current.keys().chain(incoming.keys()).collect();
    let mut differences = Vec::new();
    for key in keys {
        let left = current.get(key);
        let right = incoming.get(key);
        if left != right
            && let Some((kind, _)) = right.or(left)
        {
            differences.push(BurritoDifference {
                kind: *kind,
                field: key.clone(),
                current: left.map(|(_, value)| words(value)),
                incoming: right.map(|(_, value)| words(value)),
            });
        }
    }
    differences.extend(sidecar_sources(&burrito.records, &context));
    let (source_name, source_vrs) = scheme(
        &burrito.records,
        burrito
            .found
            .guess
            .as_ref()
            .map(|guess| guess.scheme.as_str()),
    )?;
    let (target_name, target_vrs) = scheme(&context, None)?;
    let mut references = Vec::new();
    let renumbers = source_vrs != target_vrs;
    if renumbers {
        differences.push(BurritoDifference {
            kind: Kind::Versification,
            field: "versification".into(),
            current: Some(target_name),
            incoming: Some(source_name),
        });
    }
    // Equal schemes do not prove the books fit: a book can hold verses its own scheme lacks,
    // and those stay as written under the project's versification, so every reference is
    // checked. Only a different scheme can number a verse elsewhere or lose part of it.
    let source = Scheme::new("burrito", source_vrs).map_err(failed)?;
    let target = Scheme::new("project", target_vrs).map_err(failed)?;
    for text in &burrito.texts {
        let parts = tc_usfm::codec::decompose(&text.usfm).map_err(failed)?;
        let code = BookCode::new(text.book.code()).map_err(failed)?;
        for (chapter, parts) in parts.chapters {
            for (verse, part) in parts.verses {
                let last = match part {
                    tc_usfm::codec::VersePart::Text(part) => part.last,
                    tc_usfm::codec::VersePart::Covered { .. } => continue,
                };
                for verse in verse..=last {
                    let reference = VerseRef::new(code, chapter, verse);
                    let mapped = tc_versification::map_verse(&source, &target, reference);
                    let targets: Vec<_> = mapped.targets().collect();
                    let problem = if !target.versification().contains(reference) {
                        Some(Problem::Missing)
                    } else if !renumbers {
                        None
                    } else if targets != [reference] {
                        Some(Problem::NumberedElsewhere)
                    } else if !mapped.losses.is_empty() {
                        Some(Problem::NeedsReview)
                    } else {
                        None
                    };
                    if let Some(problem) = problem {
                        references.push(BurritoReferenceDifference {
                            book: text.book,
                            reference: reference.to_string(),
                            mapped_to: targets.into_iter().map(|r| r.to_string()).collect(),
                            problem,
                        });
                    }
                }
            }
        }
    }
    let mut hash = digest::Context::new(&digest::SHA256);
    hash.update(burrito.digest.as_ref());
    hash.update(project.as_str().as_bytes());
    // This stamp is not part of the project format. Sorting the
    // typed context keeps unrelated verse/history changes out of the review's identity.
    hash.update(format!("{context:?}").as_bytes());
    let mut claims = Claims::default();
    let rows = burrito
        .found
        .books
        .iter()
        .map(|book| {
            let heads = snapshot.heads(&RecordKey::BookPresence(*book));
            hash.update(format!("{book:?}:{heads:?}").as_bytes());
            match claims.claim(book.code(), *book, !heads.is_empty()) {
                Ok(book) => UsfmVerdict::Book { book },
                Err(problem) => UsfmVerdict::Refused(problem),
            }
        })
        .collect();
    let hex: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let review = BurritoReviewId::parse(&hex).map_err(failed)?;
    Ok((
        BurritoBookReview {
            found: burrito.found.clone(),
            rows,
            differences,
            references,
            review,
        },
        context,
    ))
}
