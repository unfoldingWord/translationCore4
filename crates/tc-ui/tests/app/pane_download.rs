use tc_api::ids::{Epoch, JobId, ProjectRef, RequestId, Scope};
use tc_api::resources::PaneTarget;
use tc_ui::app::pane_download::{PaneDl, PaneDownloadSelection, pane_label};

fn scope(project: &str) -> Scope {
    Scope {
        project: ProjectRef::parse(project).unwrap(),
        epoch: Epoch::new(1),
    }
}

fn rid(n: u8) -> RequestId {
    RequestId::from_bytes([n; 16])
}

fn sel(project: &str, id: &str, label: &str) -> PaneDownloadSelection {
    PaneDownloadSelection {
        at: scope(project),
        target: PaneTarget::Pane {
            id: id.to_owned(),
            book: tc_core::BookId::Titus,
        },
        label: label.to_owned(),
    }
}

#[test]
fn pane_label_combines_name_and_optional_version() {
    assert_eq!(pane_label("ULT", Some("v91")), "ULT v91");
    assert_eq!(pane_label("ULT", None), "ULT");
    assert_eq!(pane_label("ULT", Some("  ")), "ULT");
}

#[test]
fn second_press_and_other_download_are_rejected_while_active() {
    let mut dl = PaneDl::default();
    let ult = sel("proj_a", "ult", "ULT v91");
    let ust = sel("proj_a", "ust", "UST v91");

    assert_eq!(dl.press(ult.clone(), rid(1), true), None);
    assert_eq!(dl, PaneDl::Idle);

    assert!(dl.press(ult.clone(), rid(1), false).is_some());
    assert!(dl.is_active());
    assert_eq!(dl.press(ust, rid(2), false), None);

    dl.started(rid(1), JobId::new(7));
    assert_eq!(dl.cancellable_job(), Some(JobId::new(7)));
    assert_eq!(dl.active(), Some(&ult));

    assert!(dl.needs_progress(JobId::new(7), "en_ult", 50, Some(200)));
    assert!(dl.progress(JobId::new(7), "en_ult".to_owned(), 50, Some(200)));
    assert_eq!(
        dl,
        PaneDl::Running {
            what: ult.clone(),
            job: JobId::new(7),
            repo: Some("en_ult".to_owned()),
            received: 50,
            size: Some(200),
            stopping: false,
        }
    );
    assert_eq!(dl.percent(), Some(25.0));
    // Duplicate report changes nothing and must not notify callers.
    assert!(!dl.needs_progress(JobId::new(7), "en_ult", 50, Some(200)));
    assert!(!dl.progress(JobId::new(7), "en_ult".to_owned(), 50, Some(200)));
    // Zero or missing total yields indeterminate progress.
    assert!(dl.progress(JobId::new(7), "en_ult".to_owned(), 50, Some(0)));
    assert_eq!(dl.percent(), None);
    assert!(dl.progress(JobId::new(7), "en_ult".to_owned(), 50, None));
    assert_eq!(dl.percent(), None);

    // Double cancel sends once; failed cancel re-arms it.
    assert_eq!(dl.cancel_pressed(), Some(JobId::new(7)));
    assert_eq!(dl.cancel_pressed(), None);
    assert_eq!(dl.cancellable_job(), None);
    dl.cancel_not_sent(JobId::new(7));
    assert_eq!(dl.cancellable_job(), Some(JobId::new(7)));

    dl.finished(JobId::new(7));
    assert!(!dl.is_active());
    assert_eq!(dl, PaneDl::Idle);
}

#[test]
fn cancel_failure_and_unanswered_retry_keep_selection_and_request_id() {
    let mut dl = PaneDl::default();
    let ult = sel("proj_a", "ult", "ULT v91");

    // Not now clears Starting.
    assert!(dl.press(ult.clone(), rid(1), false).is_some());
    dl.not_sent();
    assert_eq!(dl, PaneDl::Idle);

    // Cancel keeps Cancelled for that pane and allows retry.
    assert!(dl.press(ult.clone(), rid(2), false).is_some());
    dl.started(rid(2), JobId::new(8));
    dl.cancelled(JobId::new(8));
    assert_eq!(dl, PaneDl::Cancelled { what: ult.clone() });
    assert!(!dl.is_active());

    // Failure keeps reason and allows retry.
    assert!(dl.press(ult.clone(), rid(3), false).is_some());
    dl.started(rid(3), JobId::new(9));
    dl.failed(JobId::new(9), "not found".to_owned());
    assert_eq!(
        dl,
        PaneDl::Failed {
            what: ult.clone(),
            reason: "not found".to_owned()
        }
    );

    // Unanswered retry reuses its RequestId for the same pane, fresh id for another.
    assert!(dl.press(ult.clone(), rid(4), false).is_some());
    dl.unanswered(rid(4), "lost".to_owned());
    assert_eq!(
        dl.press(ult.clone(), rid(5), false).map(|(r, _)| r),
        Some(rid(4))
    );
    dl.unanswered(rid(4), "lost".to_owned());
    let ust = sel("proj_a", "ust", "UST v91");
    assert_eq!(dl.press(ust, rid(6), false).map(|(r, _)| r), Some(rid(6)));
}
