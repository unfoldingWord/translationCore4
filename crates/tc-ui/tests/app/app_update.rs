//! The app update's dialog (J31) as a value with transitions: every row of its table, and the
//! promises a translator relies on. Nothing reaches GitHub before the press and the internet's
//! yes; "Not now" sends nothing; nothing is installed or saved to Downloads without the press of
//! "Close and install" or "Save to Downloads" (INV-UI-APP-UPDATE-FLOW).

use proptest::prelude::*;
use tc_api::account::WebUrl;
use tc_api::app_update::{
    AppUpdateOffer, AppUpdateStatus, AppUpdateView, InstallerKind, ReadyUpdate, ReleaseVersion,
    Sha256Hex,
};
use tc_api::ids::JobId;
use tc_ui::app::app_update::{
    AppUpdateEvent as E, AppUpdateFlow as F, CheckId, Effect, InstallAnswer, InstallRefusal,
    ShellCaps, install_label, ready_text, step,
};
use tc_ui::app::latest::Latest;
use tc_ui::i18n::keys;

const SHELL: ShellCaps = ShellCaps { can_install: true };
const BROWSER: ShellCaps = ShellCaps { can_install: false };

fn v(text: &str) -> ReleaseVersion {
    ReleaseVersion::parse(text).unwrap()
}

/// The `n`th check a page begins (from 1), as the glue numbers them.
fn check(n: u64) -> CheckId {
    let checks = Latest::new();
    let mut attempt = checks.begin();
    for _ in 1..n {
        attempt = checks.begin();
    }
    CheckId::new(attempt)
}

fn job(n: u64) -> JobId {
    JobId::new(n)
}

fn offer() -> AppUpdateOffer {
    AppUpdateOffer {
        version: v("4.2.0"),
        notes: WebUrl::parse(
            "https://github.com/unfoldingWord/translationCore4/releases/tag/v4.2.0",
        )
        .unwrap(),
        installer: InstallerKind::LinuxZip,
        file_name: "translationCore4-4.2.0-linux-x64.zip".into(),
        size: 300_000,
    }
}

fn ready(installer: InstallerKind) -> ReadyUpdate {
    ReadyUpdate {
        version: v("4.2.0"),
        path: "/data/updates/translationCore4-4.2.0-linux-x64.zip".into(),
        file_name: "translationCore4-4.2.0-linux-x64.zip".into(),
        size: 300_000,
        sha256: Sha256Hex::parse(&"ab".repeat(32)).unwrap(),
        installer,
    }
}

fn downloading(job: Option<JobId>, done: u64) -> F {
    F::Downloading {
        version: v("4.2.0"),
        job,
        done,
        total: Some(300_000),
    }
}

fn cancelling(job: JobId) -> F {
    F::Cancelling {
        version: v("4.2.0"),
        job,
        done: 10,
        total: Some(300_000),
    }
}

/// One row: from `from`, `event` gives `to` and `effects`.
fn row(from: F, event: E, to: F, effects: Vec<Effect>) {
    let (next, did) = step(&from, event.clone(), SHELL);
    assert_eq!(
        (&next, &did),
        (&to, &effects),
        "INV-UI-APP-UPDATE-FLOW: {from:?} + {event:?}"
    );
}

/// The state stays as it is and nothing is done.
fn stays(from: F, event: E) {
    row(from.clone(), event, from, Vec::new());
}

/// INV-UI-APP-UPDATE-FLOW: every row of the table in the design (§10.1).
#[test]
fn the_app_update_flow_follows_its_table() {
    let r = ready(InstallerKind::LinuxZip);
    let running = v("4.1.0");
    let failed = |m: &str| F::DownloadFailed {
        version: v("4.2.0"),
        message: m.into(),
    };

    // Opening reads what this run holds, with no network.
    row(
        F::Closed,
        E::Open {
            other_modal_open: false,
            check: check(1),
        },
        F::Opening { check: check(1) },
        vec![Effect::ReadStatus],
    );
    stays(
        F::Closed,
        E::Open {
            other_modal_open: true,
            check: check(1),
        },
    );
    for open in [
        F::Opening { check: check(1) },
        F::Checking { check: check(1) },
        F::Offer {
            running: running.clone(),
            offer: offer(),
        },
        downloading(Some(job(1)), 5),
        F::Ready { ready: r.clone() },
    ] {
        stays(
            open,
            E::Open {
                other_modal_open: false,
                check: check(1),
            },
        );
    }

    // The status: nothing held asks the question; a download is followed; a ready file waits.
    row(
        F::Opening { check: check(1) },
        E::Status(AppUpdateStatus::Idle),
        F::Checking { check: check(1) },
        vec![Effect::AskThenCheck(check(1))],
    );
    row(
        F::Opening { check: check(1) },
        E::Status(AppUpdateStatus::Downloading {
            version: v("4.2.0"),
            job: job(7),
        }),
        F::Downloading {
            version: v("4.2.0"),
            job: Some(job(7)),
            done: 0,
            total: None,
        },
        vec![Effect::Follow(job(7))],
    );
    row(
        F::Opening { check: check(1) },
        E::Status(AppUpdateStatus::Ready(r.clone())),
        F::Ready { ready: r.clone() },
        vec![],
    );
    row(
        F::Opening { check: check(1) },
        E::StatusFailed("no".into()),
        F::CheckFailed {
            message: "no".into(),
        },
        vec![],
    );

    // The check.
    row(
        F::Checking { check: check(1) },
        E::CheckDeclined { check: check(1) },
        F::Closed,
        vec![],
    );
    row(
        F::Checking { check: check(1) },
        E::Checked {
            check: check(1),
            view: AppUpdateView {
                running: running.clone(),
                offer: None,
            },
        },
        F::Current {
            running: running.clone(),
        },
        vec![],
    );
    row(
        F::Checking { check: check(1) },
        E::Checked {
            check: check(1),
            view: AppUpdateView {
                running: running.clone(),
                offer: Some(offer()),
            },
        },
        F::Offer {
            running: running.clone(),
            offer: offer(),
        },
        vec![],
    );
    row(
        F::Checking { check: check(1) },
        E::CheckRefused {
            check: check(1),
            message: "down".into(),
        },
        F::CheckFailed {
            message: "down".into(),
        },
        vec![],
    );

    // The download.
    row(
        F::Offer {
            running: running.clone(),
            offer: offer(),
        },
        E::DownloadPressed,
        downloading(None, 0),
        vec![Effect::AskThenDownload(v("4.2.0"))],
    );
    row(downloading(None, 0), E::DownloadDeclined, F::Closed, vec![]);
    // The job ended `NeedsInternet` and the question asked again was dropped at once.
    row(
        downloading(Some(job(3)), 10),
        E::DownloadDeclined,
        F::Closed,
        vec![],
    );
    row(
        downloading(None, 0),
        E::DownloadStarted(job(3)),
        downloading(Some(job(3)), 0),
        vec![Effect::Follow(job(3))],
    );
    row(
        downloading(None, 0),
        E::DownloadRefused("x".into()),
        failed("x"),
        vec![],
    );
    row(
        downloading(Some(job(3)), 0),
        E::Progress {
            job: job(3),
            done: 1_000,
            total: Some(300_000),
        },
        downloading(Some(job(3)), 1_000),
        vec![],
    );
    row(
        downloading(Some(job(3)), 1_000),
        E::JobReady {
            job: job(3),
            ready: r.clone(),
        },
        F::Ready { ready: r.clone() },
        vec![],
    );
    row(
        downloading(Some(job(3)), 1_000),
        E::JobFailed {
            job: job(3),
            message: "m".into(),
        },
        failed("m"),
        vec![],
    );
    row(
        downloading(Some(job(3)), 1_000),
        E::JobNeedsInternet { job: job(3) },
        downloading(None, 0),
        vec![],
    );
    row(
        downloading(Some(job(3)), 1_000),
        E::JobCancelled { job: job(3) },
        F::Closed,
        vec![],
    );
    for press in [E::CancelPressed, E::Close] {
        row(
            downloading(Some(job(3)), 10),
            press.clone(),
            cancelling(job(3)),
            vec![Effect::CancelJob(job(3))],
        );
        // No job to cancel yet: the button shows disabled, and nothing is sent.
        stays(downloading(None, 0), press);
    }

    // The cancel.
    for end in [
        E::JobCancelled { job: job(3) },
        E::JobFailed {
            job: job(3),
            message: "m".into(),
        },
        E::JobNeedsInternet { job: job(3) },
    ] {
        row(cancelling(job(3)), end, F::Closed, vec![]);
    }
    row(
        cancelling(job(3)),
        E::JobReady {
            job: job(3),
            ready: r.clone(),
        },
        F::Ready { ready: r.clone() },
        vec![],
    );
    row(
        cancelling(job(3)),
        E::CancelNotSent { job: job(3) },
        downloading(Some(job(3)), 10),
        vec![],
    );

    // The install.
    for from in [
        F::Ready { ready: r.clone() },
        F::InstallRefused {
            ready: r.clone(),
            why: InstallRefusal::Unsaved,
        },
    ] {
        row(
            from,
            E::InstallPressed,
            F::Installing { ready: r.clone() },
            vec![Effect::Install(r.clone())],
        );
    }
    row(
        F::Installing { ready: r.clone() },
        E::InstallAnswered(InstallAnswer::Quitting),
        F::Quitting,
        vec![],
    );
    row(
        F::Installing { ready: r.clone() },
        E::InstallAnswered(InstallAnswer::Saved {
            file: "/home/t/Downloads/x.zip".into(),
        }),
        F::Saved {
            ready: r.clone(),
            file: "/home/t/Downloads/x.zip".into(),
        },
        vec![],
    );
    for why in [
        InstallRefusal::Refused,
        InstallRefusal::Mismatch,
        InstallRefusal::Unsaved,
        InstallRefusal::Failed,
        InstallRefusal::Busy,
    ] {
        row(
            F::Installing { ready: r.clone() },
            E::InstallAnswered(InstallAnswer::Refused(why)),
            F::InstallRefused {
                ready: r.clone(),
                why,
            },
            vec![],
        );
    }
    row(
        failed("m"),
        E::DownloadPressed,
        F::Downloading {
            version: v("4.2.0"),
            job: None,
            done: 0,
            total: None,
        },
        vec![Effect::AskThenDownload(v("4.2.0"))],
    );
    // "Download again" after the shell found the kept file gone or changed: a new download
    // of the same version, which the server checks against the kept file first.
    for why in [InstallRefusal::Refused, InstallRefusal::Mismatch] {
        row(
            F::InstallRefused {
                ready: r.clone(),
                why,
            },
            E::DownloadPressed,
            F::Downloading {
                version: v("4.2.0"),
                job: None,
                done: 0,
                total: Some(300_000),
            },
            vec![Effect::AskThenDownload(v("4.2.0"))],
        );
    }
    // Downloading again cannot help a refusal that is not about the file.
    for why in [
        InstallRefusal::Unsaved,
        InstallRefusal::Failed,
        InstallRefusal::Busy,
    ] {
        stays(
            F::InstallRefused {
                ready: r.clone(),
                why,
            },
            E::DownloadPressed,
        );
    }

    // Close.
    for from in [
        F::Checking { check: check(1) },
        F::CheckFailed {
            message: "m".into(),
        },
        F::Current {
            running: running.clone(),
        },
        F::Offer {
            running: running.clone(),
            offer: offer(),
        },
        F::Ready { ready: r.clone() },
        F::InstallRefused {
            ready: r.clone(),
            why: InstallRefusal::Busy,
        },
        failed("m"),
        F::Saved {
            ready: r.clone(),
            file: "f".into(),
        },
    ] {
        assert!(from.closable(), "{from:?} closes");
        row(from, E::Close, F::Closed, vec![]);
    }
    for from in [
        F::Installing { ready: r.clone() },
        F::Quitting,
        F::Opening { check: check(1) },
        cancelling(job(3)),
        downloading(None, 0),
    ] {
        assert!(!from.closable(), "{from:?} does not close");
        stays(from, E::Close);
    }

    // A late event of another job, or with no job followed, changes nothing.
    let others = [
        E::Progress {
            job: job(9),
            done: 1,
            total: None,
        },
        E::JobReady {
            job: job(9),
            ready: r.clone(),
        },
        E::JobFailed {
            job: job(9),
            message: "m".into(),
        },
        E::JobNeedsInternet { job: job(9) },
        E::JobCancelled { job: job(9) },
        E::CancelNotSent { job: job(9) },
    ];
    for event in others {
        for from in [
            downloading(Some(job(3)), 10),
            downloading(None, 0),
            cancelling(job(3)),
            F::Ready { ready: r.clone() },
            F::Closed,
        ] {
            stays(from, event.clone());
        }
    }
}

/// "Not now" on the question closes everything, and nothing was asked of GitHub: the only
/// effects before it are reading this run's own status and asking the question.
#[test]
fn not_now_on_the_question_closes_and_sends_nothing() {
    let (opening, first) = step(
        &F::Closed,
        E::Open {
            other_modal_open: false,
            check: check(1),
        },
        SHELL,
    );
    let (checking, second) = step(&opening, E::Status(AppUpdateStatus::Idle), SHELL);
    let (closed, third) = step(&checking, E::CheckDeclined { check: check(1) }, SHELL);
    assert_eq!(first, vec![Effect::ReadStatus]);
    assert_eq!(second, vec![Effect::AskThenCheck(check(1))]);
    assert_eq!((closed, third), (F::Closed, vec![]));
    // The download's question too: Not now closes the dialog, with no download.
    let offered = F::Offer {
        running: v("4.1.0"),
        offer: offer(),
    };
    let (asked, _) = step(&offered, E::DownloadPressed, SHELL);
    assert_eq!(
        step(&asked, E::DownloadDeclined, SHELL),
        (F::Closed, vec![])
    );
}

/// A check GitHub does not answer never holds the app: the dialog closes while it waits, and
/// the check's late answer, whichever it is, finds it closed and does nothing.
#[test]
fn a_check_that_waits_can_be_closed_and_its_late_answer_changes_nothing() {
    assert!(F::Checking { check: check(1) }.closable());
    let (closed, effects) = step(&F::Checking { check: check(1) }, E::Close, SHELL);
    assert_eq!((&closed, &effects), (&F::Closed, &vec![]));
    for late in [
        E::Checked {
            check: check(1),
            view: AppUpdateView {
                running: v("4.1.0"),
                offer: Some(offer()),
            },
        },
        E::Checked {
            check: check(1),
            view: AppUpdateView {
                running: v("4.1.0"),
                offer: None,
            },
        },
        E::CheckRefused {
            check: check(1),
            message: "GitHub cannot be reached".into(),
        },
        E::CheckDeclined { check: check(1) },
    ] {
        assert_eq!(step(&closed, late, SHELL), (F::Closed, vec![]));
    }
}

/// The glue asks this before a check sends its listing, and again before its answer or refusal
/// does anything: a check closed or replaced while GitHub answered, whose refusal is
/// `NeedsInternet`, does not ask the internet question again or send the listing anew.
#[test]
fn only_the_check_the_dialog_waits_for_may_send_or_ask_again() {
    let waiting = F::Checking { check: check(2) };
    assert!(waiting.awaits_check(check(2)));
    assert!(
        !waiting.awaits_check(check(1)),
        "a replaced check is dropped"
    );
    let (closed, _) = step(&waiting, E::Close, SHELL);
    assert!(!closed.awaits_check(check(2)), "a closed check is dropped");
    for other in [
        F::Opening { check: check(2) },
        F::Current {
            running: v("4.1.0"),
        },
        F::CheckFailed {
            message: "GitHub cannot be reached".into(),
        },
    ] {
        assert!(!other.awaits_check(check(2)), "{other:?}");
    }
}

/// INV-UI-APP-UPDATE-FLOW: the dialog closed while a check waits and opened again starts a
/// second check; the first check's late answer, whichever it is, leaves the second one waiting,
/// and the second check's answer is the one shown.
#[test]
fn a_late_answer_of_an_earlier_check_does_not_replace_the_current_one() {
    let open = |n| E::Open {
        other_modal_open: false,
        check: check(n),
    };
    let (opening, _) = step(&F::Closed, open(1), SHELL);
    let (first, asked) = step(&opening, E::Status(AppUpdateStatus::Idle), SHELL);
    assert_eq!(
        (&first, &asked),
        (
            &F::Checking { check: check(1) },
            &vec![Effect::AskThenCheck(check(1))]
        )
    );
    let (closed, _) = step(&first, E::Close, SHELL);
    let (opening, _) = step(&closed, open(2), SHELL);
    let (second, asked) = step(&opening, E::Status(AppUpdateStatus::Idle), SHELL);
    assert_eq!(
        (&second, &asked),
        (
            &F::Checking { check: check(2) },
            &vec![Effect::AskThenCheck(check(2))]
        )
    );

    let (after_late, effects) = step(
        &second,
        E::CheckRefused {
            check: check(1),
            message: "GitHub cannot be reached".into(),
        },
        SHELL,
    );
    assert_eq!(
        (&after_late, &effects),
        (&second, &vec![]),
        "INV-UI-APP-UPDATE-FLOW: the first check's refusal leaves the second one waiting"
    );
    for late in [
        E::Checked {
            check: check(1),
            view: AppUpdateView {
                running: v("4.1.0"),
                offer: None,
            },
        },
        E::CheckDeclined { check: check(1) },
    ] {
        stays(second.clone(), late);
    }

    let (answered, effects) = step(
        &after_late,
        E::Checked {
            check: check(2),
            view: AppUpdateView {
                running: v("4.1.0"),
                offer: Some(offer()),
            },
        },
        SHELL,
    );
    assert_eq!(
        (answered, effects),
        (
            F::Offer {
                running: v("4.1.0"),
                offer: offer(),
            },
            vec![]
        )
    );
}

/// Without the shell's `installUpdate` (a browser), the press does nothing: the dialog offers
/// the download page in its place.
#[test]
fn a_browser_without_the_shell_offers_the_download_page() {
    for installer in [
        InstallerKind::WindowsExe,
        InstallerKind::MacosPkg,
        InstallerKind::LinuxZip,
    ] {
        let at = F::Ready {
            ready: ready(installer),
        };
        assert_eq!(step(&at, E::InstallPressed, BROWSER), (at.clone(), vec![]));
    }
}

/// Without the shell's `installUpdate` (a browser), nothing is downloaded: an installer the app
/// cannot hand to a shell is of no use, so the offer and every retry point to the download page
/// and a press of the download button changes nothing and asks nothing.
#[test]
fn a_browser_without_the_shell_downloads_nothing() {
    let r = ready(InstallerKind::LinuxZip);
    for at in [
        F::Offer {
            running: v("4.1.0"),
            offer: offer(),
        },
        F::DownloadFailed {
            version: v("4.2.0"),
            message: "m".into(),
        },
        F::InstallRefused {
            ready: r.clone(),
            why: InstallRefusal::Refused,
        },
        F::InstallRefused {
            ready: r.clone(),
            why: InstallRefusal::Mismatch,
        },
    ] {
        assert_eq!(
            step(&at, E::DownloadPressed, BROWSER),
            (at.clone(), vec![]),
            "INV-UI-APP-UPDATE-FLOW: no download without the shell, from {at:?}"
        );
    }
}

/// Linux: a finished download, whether the job just ended or the dialog opened on it, stops at
/// Ready with nothing done; only "Save to Downloads" hands it to the shell.
#[test]
fn linux_saves_to_downloads_only_on_the_press() {
    let r = ready(InstallerKind::LinuxZip);
    let ended = step(
        &downloading(Some(job(1)), 9),
        E::JobReady {
            job: job(1),
            ready: r.clone(),
        },
        SHELL,
    );
    let reopened = step(
        &F::Opening { check: check(1) },
        E::Status(AppUpdateStatus::Ready(r.clone())),
        SHELL,
    );
    for (at, effects) in [ended, reopened] {
        assert_eq!(
            (&at, effects),
            (&F::Ready { ready: r.clone() }, vec![]),
            "INV-UI-APP-UPDATE-FLOW: nothing is saved before the press"
        );
        assert_eq!(
            step(&at, E::InstallPressed, SHELL).1,
            vec![Effect::Install(r.clone())]
        );
    }
    assert_eq!(
        install_label(InstallerKind::LinuxZip),
        keys::app_update::SAVE_TO_DOWNLOADS
    );
    assert_eq!(
        ready_text(InstallerKind::LinuxZip),
        keys::app_update::ready::LINUX
    );
    for installer in [InstallerKind::WindowsExe, InstallerKind::MacosPkg] {
        assert_eq!(
            install_label(installer),
            keys::app_update::CLOSE_AND_INSTALL
        );
    }
    assert_eq!(
        ready_text(InstallerKind::WindowsExe),
        keys::app_update::ready::WINDOWS
    );
    assert_eq!(
        ready_text(InstallerKind::MacosPkg),
        keys::app_update::ready::MAC
    );
}

/// The macOS app menu's item opens nothing over another dialog, and nothing over this one.
#[test]
fn the_macos_menu_does_nothing_behind_another_dialog() {
    assert_eq!(
        step(
            &F::Closed,
            E::Open {
                other_modal_open: true,
                check: check(1),
            },
            SHELL
        ),
        (F::Closed, vec![])
    );
    let offered = F::Offer {
        running: v("4.1.0"),
        offer: offer(),
    };
    assert_eq!(
        step(
            &offered,
            E::Open {
                other_modal_open: false,
                check: check(1),
            },
            SHELL
        ),
        (offered.clone(), vec![])
    );
}

/// The shell's answer, as the contract (SHELL.md v3) describes it; anything else is `failed`.
#[test]
fn the_shell_answer_is_read_by_the_contract() {
    let of = |ok, action, file: Option<&str>, reason| {
        InstallAnswer::of_shell(ok, action, file.map(str::to_owned), reason)
    };
    assert_eq!(
        of(Some(true), Some("quitting"), None, None),
        InstallAnswer::Quitting
    );
    assert_eq!(
        of(Some(true), Some("saved"), Some("/d/x.zip"), None),
        InstallAnswer::Saved {
            file: "/d/x.zip".into()
        }
    );
    let refused = |why| InstallAnswer::Refused(why);
    assert_eq!(
        of(Some(true), Some("saved"), None, None),
        refused(InstallRefusal::Failed)
    );
    assert_eq!(
        of(Some(true), Some("saved"), Some(""), None),
        refused(InstallRefusal::Failed)
    );
    assert_eq!(
        of(Some(true), Some("other"), None, None),
        refused(InstallRefusal::Failed)
    );
    for (reason, why) in [
        ("refused", InstallRefusal::Refused),
        ("mismatch", InstallRefusal::Mismatch),
        ("unsaved", InstallRefusal::Unsaved),
        ("failed", InstallRefusal::Failed),
        ("busy", InstallRefusal::Busy),
        ("anything", InstallRefusal::Failed),
    ] {
        assert_eq!(of(Some(false), None, None, Some(reason)), refused(why));
    }
    assert_eq!(of(None, None, None, None), refused(InstallRefusal::Failed));
    assert_eq!(
        of(Some(false), Some("quitting"), None, None),
        refused(InstallRefusal::Failed)
    );
}

fn any_event() -> impl Strategy<Value = E> {
    let job = (1u64..4).prop_map(JobId::new);
    let check = (1u64..3).prop_map(check);
    let installer = prop_oneof![
        Just(InstallerKind::WindowsExe),
        Just(InstallerKind::MacosPkg),
        Just(InstallerKind::LinuxZip),
    ];
    prop_oneof![
        (any::<bool>(), check.clone()).prop_map(|(other_modal_open, check)| E::Open {
            other_modal_open,
            check
        }),
        Just(E::Status(AppUpdateStatus::Idle)),
        (job.clone()).prop_map(|job| E::Status(AppUpdateStatus::Downloading {
            version: v("4.2.0"),
            job
        })),
        installer
            .clone()
            .prop_map(|i| E::Status(AppUpdateStatus::Ready(ready(i)))),
        Just(E::StatusFailed("s".into())),
        check.clone().prop_map(|check| E::CheckDeclined { check }),
        Just(E::DownloadDeclined),
        (check.clone(), any::<bool>()).prop_map(|(check, newer)| E::Checked {
            check,
            view: AppUpdateView {
                running: v("4.1.0"),
                offer: newer.then(offer),
            }
        }),
        check.prop_map(|check| E::CheckRefused {
            check,
            message: "c".into()
        }),
        Just(E::DownloadPressed),
        job.clone().prop_map(E::DownloadStarted),
        Just(E::DownloadRefused("d".into())),
        (job.clone(), 0u64..300_000).prop_map(|(job, done)| E::Progress {
            job,
            done,
            total: Some(300_000)
        }),
        (job.clone(), installer).prop_map(|(job, i)| E::JobReady {
            job,
            ready: ready(i)
        }),
        job.clone().prop_map(|job| E::JobFailed {
            job,
            message: "f".into()
        }),
        job.clone().prop_map(|job| E::JobNeedsInternet { job }),
        job.clone().prop_map(|job| E::JobCancelled { job }),
        job.prop_map(|job| E::CancelNotSent { job }),
        Just(E::CancelPressed),
        Just(E::InstallPressed),
        Just(E::InstallAnswered(InstallAnswer::Quitting)),
        Just(E::InstallAnswered(InstallAnswer::Saved {
            file: "f".into()
        })),
        Just(E::InstallAnswered(InstallAnswer::Refused(
            InstallRefusal::Unsaved
        ))),
        Just(E::Close),
    ]
}

proptest! {
    /// INV-UI-APP-UPDATE-FLOW: whatever happens in whatever order, only the press of the install
    /// button hands a file to the shell, only from Ready or a refused install, only with the
    /// shell's member, and only the file shown; a request to GitHub is only ever asked for
    /// (the question first), an installer is downloaded only with the shell's member, and a job
    /// is only followed when its id came from the server.
    #[test]
    fn nothing_installs_without_a_press(
        events in proptest::collection::vec(any_event(), 0..40),
        can_install in any::<bool>(),
    ) {
        let shell = ShellCaps { can_install };
        let mut flow = F::Closed;
        for event in events {
            let (next, effects) = step(&flow, event.clone(), shell);
            for effect in &effects {
                if let Effect::Install(file) = effect {
                    prop_assert!(can_install);
                    prop_assert_eq!(&event, &E::InstallPressed);
                    match &flow {
                        F::Ready { ready } | F::InstallRefused { ready, .. } => {
                            prop_assert_eq!(ready, file);
                        }
                        other => prop_assert!(false, "an install from {:?}", other),
                    }
                }
                if let Effect::AskThenDownload(_) = effect {
                    prop_assert!(can_install, "a download without the shell, from {:?}", flow);
                }
                if let Effect::AskThenCheck(asked) = effect {
                    prop_assert_eq!(&flow, &F::Opening { check: *asked });
                }
            }
            if flow == F::Closed {
                prop_assert!(
                    effects.is_empty() || effects == vec![Effect::ReadStatus],
                    "a closed dialog only ever reads its status: {:?}", effects
                );
            }
            flow = next;
        }
    }
}
