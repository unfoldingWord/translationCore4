//! One value of every refusal variant. `assert_every_variant` checks each list against the
//! variants serde knows, so a new variant fails the tests until it has a sample here.

use tc_api::app_update::ReleaseVersion;
use tc_api::refusal::PinFailure;
use tc_api::refusal::{
    AppUpdateRefusal, BtsRefusal, CreateRefusal, ExchangeRefusal, ExportRefusal, FeedbackRefusal,
    ImportRefusal, LockHolder, NewerFormat, OpenDoor43Refusal, OpenRefusal, PrefsRefusal, Refusal,
    ResourceRefusal, SettingsRefusal, ShareRefusal, SignInRefusal, SyncBlock, SyncFailure,
    SyncRefusal, UploadRefusal,
};

fn s(text: &str) -> String {
    text.to_owned()
}

pub fn open() -> Vec<OpenRefusal> {
    vec![
        OpenRefusal::NewerFormat { format: 2 },
        OpenRefusal::NotAProject,
        OpenRefusal::Unreadable {
            reason: s("Access is denied. (os error 5)"),
        },
        OpenRefusal::LockHeld {
            holder: Some(LockHolder {
                host: s("DESKTOP-7Q2"),
                pid: 4242,
            }),
        },
        OpenRefusal::LockHeld { holder: None },
    ]
}

pub fn create() -> Vec<CreateRefusal> {
    vec![
        CreateRefusal::NameInUse { abbr: s("kr_ulb") },
        CreateRefusal::NameRequired,
        CreateRefusal::CodeRequired,
        CreateRefusal::AbbrRequired,
        CreateRefusal::CodeNotHeld {
            code: s("acm-x-lebarabic"),
            reason: s("a language tag part is longer than eight letters"),
        },
        CreateRefusal::MetadataNotHeld {
            reason: s("copyright statement must not be empty"),
        },
        CreateRefusal::Failed {
            reason: s("No space left on device (os error 28)"),
        },
        CreateRefusal::CopyUnsafe {
            reason: tc_api::write::ReadOnlyReason::CloudSynced,
        },
        CreateRefusal::BurritoForReceive,
        CreateRefusal::BurritoTc4,
        CreateRefusal::BurritoFlavor {
            flavor: s("gloss/textStories"),
        },
        CreateRefusal::BurritoUnusable {
            reason: s("This file is damaged. Ask for a new copy."),
        },
        CreateRefusal::GatewayNotDownloaded {
            language: s("Bahasa Indonesia"),
            owner: s("bahtraku"),
        },
    ]
}

pub fn settings() -> Vec<SettingsRefusal> {
    vec![
        SettingsRefusal::Changed,
        SettingsRefusal::DirectionNotSaved {
            reason: s("No space left on device (os error 28)"),
        },
        SettingsRefusal::FontNotSaved {
            reason: s("No space left on device (os error 28)"),
            direction_saved: false,
        },
        SettingsRefusal::FontNotSaved {
            reason: s("No space left on device (os error 28)"),
            direction_saved: true,
        },
    ]
}

pub fn import() -> Vec<ImportRefusal> {
    let file = || s("cfm_fbt_tit_book.zip");
    vec![
        ImportRefusal::WriteFailed,
        ImportRefusal::NameExists,
        ImportRefusal::NotZip { file: file() },
        ImportRefusal::CorruptEntry {
            file: file(),
            entry: s("tit/1.json"),
        },
        ImportRefusal::NoManifest { file: file() },
        ImportRefusal::NoText { file: file() },
        ImportRefusal::Languages {
            languages: vec![s("cfm"), s("es-419")],
        },
        ImportRefusal::Twice { code: s("TIT") },
        ImportRefusal::Unreadable {
            file: file(),
            problem: s("tit/1.json: expected value at line 1 column 1"),
        },
        ImportRefusal::TextChanged { book: s("TIT") },
        ImportRefusal::UpdateUnreadable {
            file: s("TIT.usfm"),
            line: 5,
            problem: s("verse 1:1 appears twice"),
        },
        ImportRefusal::UpdateOtherBook {
            file: s("TIT.usfm"),
            named: s("PHM"),
            chosen: s("TIT"),
        },
        ImportRefusal::UpdateNotWritten {
            reason: s("No space left on device (os error 28)"),
        },
        ImportRefusal::UpdateReviewNotWritten {
            reason: s("No space left on device (os error 28)"),
        },
    ]
}

pub fn export() -> Vec<ExportRefusal> {
    vec![
        ExportRefusal::CheckpointFailed {
            error: s("the change log could not be written"),
        },
        ExportRefusal::ReadFailed {
            error: s("picture images/obs-en-01-01.jpg could not be read"),
        },
        ExportRefusal::WriteFailed {
            error: s("No space left on device (os error 28)"),
        },
        ExportRefusal::PrintFailed,
        ExportRefusal::PrintFailedPictures,
        ExportRefusal::NothingDrafted {
            error: s("Titus has no drafted verse yet, so the PDF has nothing to print."),
        },
    ]
}

pub fn sync_blocks() -> Vec<SyncBlock> {
    vec![
        SyncBlock::NotShared,
        SyncBlock::ProjectMismatch,
        SyncBlock::NeedsNewerApp(NewerFormat::Major { major: 2 }),
        SyncBlock::NeedsNewerApp(NewerFormat::ReaderMinor {
            major: 1,
            min_reader_minor: 4,
        }),
        SyncBlock::Tc4TeamRepository,
    ]
}

pub fn sync_refusals() -> Vec<SyncRefusal> {
    vec![
        SyncRefusal::Offline,
        SyncRefusal::NotSignedIn,
        SyncRefusal::AuthFailed,
        SyncRefusal::NoWriteAccess {
            server_message: s("user does not have write access"),
        },
        SyncRefusal::RefRejected {
            server_message: s("protected branch hook declined"),
        },
        SyncRefusal::Busy { attempts: 3 },
        SyncRefusal::RemoteMissing,
        SyncRefusal::Unreachable,
        SyncRefusal::ReadOnly,
        SyncRefusal::Io {
            reason: s("No space left on device (os error 28)"),
        },
    ]
}

/// Every failure a sync can end with: each block, and each step's refusal before and after
/// the received work was kept.
pub fn sync() -> Vec<SyncFailure> {
    let mut all: Vec<SyncFailure> = sync_blocks()
        .into_iter()
        .map(SyncFailure::Blocked)
        .collect();
    all.extend(sync_refusals().into_iter().map(SyncFailure::BeforeIntake));
    all.extend(sync_refusals().into_iter().map(SyncFailure::AfterIntake));
    all
}

pub fn share() -> Vec<ShareRefusal> {
    vec![
        ShareRefusal::NameExists,
        ShareRefusal::AlreadyShared,
        ShareRefusal::Offline,
        ShareRefusal::AuthFailed,
        ShareRefusal::CreateRejected {
            server_message: s("repository quota exceeded"),
        },
        ShareRefusal::PushFailed {
            reason: s("the connection was reset"),
        },
    ]
}

pub fn open_door43() -> Vec<OpenDoor43Refusal> {
    vec![
        OpenDoor43Refusal::AlreadyHere {
            project: tc_api::ids::ProjectRef::parse("es-419_tit_equipo").unwrap(),
        },
        OpenDoor43Refusal::NameExists,
        OpenDoor43Refusal::NoJournal,
        OpenDoor43Refusal::Removed,
        pin_not_downloaded(PinFailure::NotOnDoor43),
        pin_not_downloaded(PinFailure::NotThePinnedVersion),
        pin_not_downloaded(PinFailure::Unreachable),
        pin_not_downloaded(PinFailure::NotSaved),
        pin_not_downloaded(PinFailure::Other),
    ]
}

pub fn sign_in() -> Vec<SignInRefusal> {
    vec![
        SignInRefusal::AuthFailed,
        SignInRefusal::Offline,
        SignInRefusal::ServerUnavailable,
        SignInRefusal::Rejected {
            reason: s("a token with this name exists"),
        },
    ]
}

pub fn resources() -> Vec<ResourceRefusal> {
    vec![
        ResourceRefusal::CatalogUnreadable {
            reason: s("the catalog answered 502"),
        },
        ResourceRefusal::SomeFailed {
            list: s("en_ult, en_tn"),
        },
        ResourceRefusal::FixFailed {
            reason: s("the archive is damaged"),
        },
        ResourceRefusal::UpdateCheckFailed {
            why: tc_api::refusal::UpdateCheckFailure::Unreachable,
        },
        ResourceRefusal::UpgradeFailed {
            reason: s("the archive is damaged"),
        },
        ResourceRefusal::GatewayFailed {
            reason: "the notes of Titus could not be read".to_owned(),
        },
        ResourceRefusal::GatewayBlocked {
            books: s("Titus, Ruth"),
        },
        ResourceRefusal::AdoptFailed {
            error: s("resources.json is read-only"),
        },
        ResourceRefusal::PackagePinned {
            projects: s("Sample Bible"),
        },
        ResourceRefusal::PackageRemoveFailed {
            reason: s("Access is denied"),
        },
        ResourceRefusal::PackageUpdateFailed {
            reason: s("Door43 did not answer"),
        },
    ]
}

pub fn exchange() -> Vec<ExchangeRefusal> {
    vec![
        ExchangeRefusal::Damaged,
        ExchangeRefusal::NewerFormat(NewerFormat::Major { major: 2 }),
        ExchangeRefusal::NewerFormat(NewerFormat::ReaderMinor {
            major: 1,
            min_reader_minor: 4,
        }),
        ExchangeRefusal::VerifyFailed,
        ExchangeRefusal::OtherProject {
            name: "Tito".into(),
        },
        ExchangeRefusal::NotTranslationCore,
        ExchangeRefusal::NameExists,
        ExchangeRefusal::PartlyReceived {
            reason: "disk full".into(),
        },
        ExchangeRefusal::NotWritten {
            reason: s("the drive is full"),
        },
        ExchangeRefusal::Unreadable {
            reason: s("the drive was removed"),
        },
    ]
}

pub fn feedback() -> Vec<FeedbackRefusal> {
    vec![
        FeedbackRefusal::NoDesktop,
        FeedbackRefusal::NotConfigured,
        FeedbackRefusal::Offline,
        FeedbackRefusal::Timeout,
        FeedbackRefusal::Refused,
    ]
}

pub fn prefs() -> Vec<PrefsRefusal> {
    vec![PrefsRefusal::LocaleNotSaved]
}

pub fn upload() -> Vec<UploadRefusal> {
    vec![UploadRefusal::NotWritten {
        reason: s("No space left on device (os error 28)"),
    }]
}

pub fn app_update() -> Vec<AppUpdateRefusal> {
    let version = || ReleaseVersion::parse("4.2.0").expect("a version");
    vec![
        AppUpdateRefusal::Unreachable,
        AppUpdateRefusal::RateLimited,
        AppUpdateRefusal::Server,
        AppUpdateRefusal::NoInstaller { version: version() },
        AppUpdateRefusal::NoDigest { version: version() },
        AppUpdateRefusal::NotOffered { version: version() },
        AppUpdateRefusal::Mismatch,
        AppUpdateRefusal::Interrupted,
        AppUpdateRefusal::Disk {
            reason: s(
                "/home/ana/.local/share/translationCore4/updates: No space left on device (os error 28)",
            ),
        },
        AppUpdateRefusal::VersionUnknown,
    ]
}

pub fn bts() -> Vec<BtsRefusal> {
    vec![
        BtsRefusal::NeedsNotice,
        BtsRefusal::NotSetUp,
        BtsRefusal::Busy,
        BtsRefusal::StoriesDisabled,
        BtsRefusal::WrongProjectKind,
        BtsRefusal::ClearFailed {
            reason: s("/home/ana/.local/share/translationCore4/bts: permission denied"),
        },
    ]
}

/// Every refusal of every family.
pub fn refusals() -> Vec<Refusal> {
    let mut all = Vec::new();
    all.extend(open().into_iter().map(Refusal::Open));
    all.extend(create().into_iter().map(Refusal::Create));
    all.extend(settings().into_iter().map(Refusal::Settings));
    all.extend(import().into_iter().map(Refusal::Import));
    all.extend(export().into_iter().map(Refusal::Export));
    all.extend(sync().into_iter().map(Refusal::Sync));
    all.extend(share().into_iter().map(Refusal::Share));
    all.extend(open_door43().into_iter().map(Refusal::OpenDoor43));
    all.extend(sign_in().into_iter().map(Refusal::SignIn));
    all.extend(resources().into_iter().map(Refusal::Resources));
    all.extend(exchange().into_iter().map(Refusal::Exchange));
    all.extend(feedback().into_iter().map(Refusal::Feedback));
    all.extend(prefs().into_iter().map(Refusal::Prefs));
    all.extend(upload().into_iter().map(Refusal::Upload));
    all.extend(app_update().into_iter().map(Refusal::AppUpdate));
    all.extend(bts().into_iter().map(Refusal::Bts));
    all
}

fn pin_not_downloaded(why: tc_api::refusal::PinFailure) -> OpenDoor43Refusal {
    OpenDoor43Refusal::PinNotDownloaded {
        pin: tc_api::resources::PinLabel {
            repo_path: "git.door43.org/es-419_gl/es-419_twl".into(),
            version: Some("v18".into()),
            sha: "c2d9547ec9".repeat(4),
        },
        why,
        detail: "GET /es-419_gl/es-419_twl/sb/v18.zip: not found".into(),
    }
}
