//! The gateway languages a project can check against: tC4's registry of 18
//! (language, owner) pairs, and how each owner names its repositories.
//!
//! A gateway language is a (language, owner) pair, never a language alone: `fr` is
//! published by both Xenizo and MVHS. tC4 built the list from a Door43 catalog
//! intersection of released tN, tW and tA under one owner (2026-08-03, `gateways.ts`),
//! because its platform had no catalog-wide search. The flags record what each owner
//! publishes beyond that, as tC4 verified it (2026-08-27 and 2026-10-12):
//!
//! - `has_twl`: whether the owner publishes `<lang>_twl`. An owner without one pins the
//!   bundled English `en_twl` with its own `<lang>_tw` (D97 ruling 7; `ml` and `ur-deva`).
//!   This is the one flag that changes what is pinned.
//! - `has_bible`, `has_simplified` and `has_tq` record what the owner published when tC4
//!   looked. They are never gates, as in tC4: a set and the source panes take whatever
//!   `<lang>_ult`/`_glt`, `<lang>_ust`/`_gst` and `<lang>_tq` is installed, because a flag
//!   goes stale the day an owner publishes.
//! - `literal` and `simplified`: a Bible's own repository name, before the suffix names
//!   (BSOJ publishes `ar_avd` and `ar_arst`; `ru_gl` publishes `ru_rlob` and `ru_rsob`;
//!   #1048). The names remain language/owner-specific.
//!
//! One entry differs from tC4 on purpose: ur-deva reads left to right and is named in
//! Devanagari (tC4 #701).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use tc_door43::{AccountName, CatalogEntry, CatalogRef, RepoName, RepoRef};

use crate::pin::ResourcePin;
use crate::sets::{GatewayLanguage, LanguageSet, ProjectKind, SetSlot};
use crate::suite;

/// File name of the build-time gateway registry shipped inside a release bundle.
pub const BUNDLED_GATEWAYS_FILE: &str = "gateways.json";
/// Format version of `gateways.json`.
pub const BUNDLED_GATEWAYS_SCHEMA_VERSION: u32 = 1;

/// The direction the helps of a gateway language read in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

/// One gateway language package: a language and the Door43 owner that publishes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per resource a gateway package publishes; any mix is published"
)]
pub struct Gateway {
    /// BCP 47, as Door43 reports it.
    pub language: Cow<'static, str>,
    pub owner: Cow<'static, str>,
    /// The English name.
    pub name: Cow<'static, str>,
    /// The language's own name, which every screen shows first (D94).
    pub autonym: Cow<'static, str>,
    /// The direction of the language's script, which its helps read in. Where the installed
    /// helps' own manifest states a direction, a helps pane prefers it
    /// (`tc_helps::metadata::ResourceIdentity::direction`; unit B3, tC4 #701).
    pub direction: Direction,
    pub has_twl: bool,
    pub has_bible: bool,
    pub has_tq: bool,
    pub has_simplified: bool,
    /// The literal Bible's repository when it is not `<lang>_ult` or `<lang>_glt`.
    pub literal: Option<Cow<'static, str>>,
    /// The simplified Bible's repository when it is not `<lang>_ust` or `<lang>_gst`.
    pub simplified: Option<Cow<'static, str>>,
    /// The releases of the owner's notes, words and academy that tC4 saw when it built the
    /// list (`seen`). Get source texts shows them under a package only for what is not
    /// installed (`installed_release`, tC4 #833.5).
    pub seen: Seen,
}

/// The releases of a package's notes, words and academy, as tC4's registry records them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Seen {
    pub tn: Cow<'static, str>,
    pub tw: Cow<'static, str>,
    pub ta: Cow<'static, str>,
}

const fn gl(
    language: &'static str,
    owner: &'static str,
    name: &'static str,
    autonym: &'static str,
    direction: Direction,
    (tn, tw, ta): (&'static str, &'static str, &'static str),
) -> Gateway {
    Gateway {
        language: Cow::Borrowed(language),
        owner: Cow::Borrowed(owner),
        name: Cow::Borrowed(name),
        autonym: Cow::Borrowed(autonym),
        direction,
        has_twl: true,
        has_bible: true,
        has_tq: true,
        has_simplified: true,
        literal: None,
        simplified: None,
        seen: Seen {
            tn: Cow::Borrowed(tn),
            tw: Cow::Borrowed(tw),
            ta: Cow::Borrowed(ta),
        },
    }
}

#[derive(Clone, Copy)]
struct Overrides {
    has_twl: bool,
    has_bible: bool,
    has_simplified: bool,
    literal: Option<&'static str>,
    simplified: Option<&'static str>,
}

const fn gl_full(
    language: &'static str,
    owner: &'static str,
    name: &'static str,
    autonym: &'static str,
    direction: Direction,
    overrides: Overrides,
    (tn, tw, ta): (&'static str, &'static str, &'static str),
) -> Gateway {
    Gateway {
        language: Cow::Borrowed(language),
        owner: Cow::Borrowed(owner),
        name: Cow::Borrowed(name),
        autonym: Cow::Borrowed(autonym),
        direction,
        has_twl: overrides.has_twl,
        has_bible: overrides.has_bible,
        has_tq: true,
        has_simplified: overrides.has_simplified,
        literal: match overrides.literal {
            Some(s) => Some(Cow::Borrowed(s)),
            None => None,
        },
        simplified: match overrides.simplified {
            Some(s) => Some(Cow::Borrowed(s)),
            None => None,
        },
        seen: Seen {
            tn: Cow::Borrowed(tn),
            tw: Cow::Borrowed(tw),
            ta: Cow::Borrowed(ta),
        },
    }
}

const BCS: &str = "translationCore-Create-BCS";

/// tC4's registry (`gateways.ts`), in its order.
pub static GATEWAYS: [Gateway; 18] = [
    gl(
        "en",
        "unfoldingWord",
        "English",
        "English",
        Direction::Ltr,
        ("v89", "v89", "v89"),
    ),
    gl(
        "es-419",
        "es-419_gl",
        "Spanish (Latin American)",
        "Español (Latinoamérica)",
        Direction::Ltr,
        ("v66", "v37", "v4"),
    ),
    gl_full(
        "fr",
        "Xenizo",
        "French",
        "Français",
        Direction::Ltr,
        Overrides {
            has_twl: true,
            has_bible: false,
            has_simplified: false,
            literal: None,
            simplified: None,
        },
        ("v2.0", "v2.0", "v2.0"),
    ),
    gl(
        "fr",
        "MVHS",
        "French",
        "Français",
        Direction::Ltr,
        ("v0.0.2", "v0.0.1", "v0.0.2"),
    ),
    gl_full(
        "ru",
        "ru_gl",
        "Russian",
        "Русский",
        Direction::Ltr,
        Overrides {
            has_twl: true,
            has_bible: true,
            has_simplified: false,
            literal: Some("ru_rlob"),
            simplified: Some("ru_rsob"),
        },
        ("v60.1", "v14.2", "v13.3"),
    ),
    gl(
        "fa",
        "fa_gl",
        "Persian",
        "فارسی",
        Direction::Rtl,
        ("v9", "v9", "v7.8"),
    ),
    gl_full(
        "ar",
        "BSOJ",
        "Arabic",
        "العربية",
        Direction::Rtl,
        Overrides {
            has_twl: true,
            has_bible: true,
            has_simplified: true,
            literal: Some("ar_avd"),
            simplified: Some("ar_arst"),
        },
        ("v6.1", "v5", "v3"),
    ),
    gl(
        "id",
        "bahtraku",
        "Indonesian",
        "Bahasa Indonesia",
        Direction::Ltr,
        ("v25", "v26", "v30"),
    ),
    gl(
        "hi",
        BCS,
        "Hindi",
        "हिन्दी",
        Direction::Ltr,
        ("v9", "v8", "v7"),
    ),
    gl(
        "bn",
        BCS,
        "Bengali",
        "বাংলা",
        Direction::Ltr,
        ("v6", "v4", "v5.0"),
    ),
    gl(
        "gu",
        BCS,
        "Gujarati",
        "ગુજરાતી",
        Direction::Ltr,
        ("v6", "v4", "v4"),
    ),
    gl(
        "kn",
        BCS,
        "Kannada",
        "ಕನ್ನಡ",
        Direction::Ltr,
        ("v6", "v4", "v4"),
    ),
    gl(
        "mr",
        BCS,
        "Marathi",
        "मराठी",
        Direction::Ltr,
        ("v6", "v4", "v4"),
    ),
    gl(
        "ne",
        BCS,
        "Nepali",
        "नेपाली",
        Direction::Ltr,
        ("v7", "v5", "v5"),
    ),
    gl("or", BCS, "Odia", "ଓଡ଼ିଆ", Direction::Ltr, ("v5", "v4", "v4")),
    gl(
        "te",
        BCS,
        "Telugu",
        "తెలుగు",
        Direction::Ltr,
        ("v6", "v4", "v4"),
    ),
    gl_full(
        "ml",
        "Door43-Catalog",
        "Malayalam",
        "മലയാളം",
        Direction::Ltr,
        Overrides {
            has_twl: false,
            has_bible: true,
            has_simplified: false,
            literal: None,
            simplified: None,
        },
        ("v14.2", "v8.2", "v10.3"),
    ),
    // tC4 lists ur-deva as right to left and names it اردو, in Arabic script. Devanagari reads
    // left to right, and the language's name in it is उर्दू (tC4 #701; docs/DIFFERENCES.md).
    gl_full(
        "ur-deva",
        "Door43-Catalog",
        "Urdu (Devanagari)",
        "उर्दू",
        Direction::Ltr,
        Overrides {
            has_twl: false,
            has_bible: true,
            has_simplified: false,
            literal: None,
            simplified: None,
        },
        ("v14.1", "v8.3", "v10.1"),
    ),
];

/// The registry key of a gateway: `<language>::<owner>` (tC4 `gatewayKey`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GatewayKey(String);

impl fmt::Display for GatewayKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The helps suffixes a repository name carries after `<language>_` (tC4 `orgForRepoName`).
const SUFFIXES: [&str; 11] = [
    "tn", "tw", "twl", "ta", "tq", "gst", "ust", "obs", "obs-tn", "obs-twl", "obs-tq",
];

impl Gateway {
    pub fn key(&self) -> GatewayKey {
        GatewayKey(format!("{}::{}", self.language, self.owner))
    }

    /// The parsed Door43 owner account name, if valid.
    #[must_use]
    pub fn owner_account(&self) -> Option<AccountName> {
        self.owner.as_ref().parse().ok()
    }

    /// The gateway as a language set names it.
    pub fn gateway_language(&self) -> GatewayLanguage {
        GatewayLanguage {
            language: self.language.as_ref().to_owned(),
            owner: account(self.owner.as_ref()),
        }
    }

    /// The repository this owner publishes under `name`.
    fn repo(&self, name: &str) -> Option<RepoRef> {
        Some(RepoRef::new(self.owner_account()?, name.parse().ok()?))
    }

    fn named(&self, suffix: &str) -> Option<RepoRef> {
        self.repo(&format!("{}_{suffix}", self.language))
    }

    /// The repository a language set of this gateway pins in `slot`, by the owner's
    /// naming. `None` when the owner publishes nothing for the slot. The words links of
    /// an owner without `_twl` are the bundled English `en_twl` (D97 ruling 7). The
    /// image pack has no name rule: it is chosen by flavor.
    pub fn repo_for(&self, slot: SetSlot) -> Option<RepoRef> {
        match slot {
            SetSlot::TranslationNotes => self.named("tn"),
            SetSlot::TranslationWordsLinks if self.has_twl => self.named("twl"),
            SetSlot::TranslationWordsLinks => Some(suite::english_twl().repo.repo().clone()),
            SetSlot::TranslationWords => self.named("tw"),
            SetSlot::TranslationAcademy => self.named("ta"),
            SetSlot::TranslationQuestions => self.named("tq"),
            SetSlot::SimplifiedText => self.simplified_candidates().into_iter().next(),
            SetSlot::Obs => self.named("obs"),
            SetSlot::ObsNotes => self.named("obs-tn"),
            SetSlot::ObsWordsLinks => self.named("obs-twl"),
            SetSlot::ObsQuestions => self.named("obs-tq"),
            SetSlot::ObsImages => None,
        }
    }

    /// The names the literal Bible may have, most specific first: the registry's own
    /// name, then `<lang>_ult`, then `<lang>_glt` (tC4 `gatewayBiblesFromInstalled`).
    pub fn literal_candidates(&self) -> Vec<RepoRef> {
        self.bible_candidates(self.literal.as_deref(), ["ult", "glt"])
    }

    /// The simplified Bible's names, most specific first: the registry's own name,
    /// then `<lang>_ust`, then `<lang>_gst`.
    pub fn simplified_candidates(&self) -> Vec<RepoRef> {
        self.bible_candidates(self.simplified.as_deref(), ["ust", "gst"])
    }

    fn bible_candidates(&self, name: Option<&str>, suffixes: [&str; 2]) -> Vec<RepoRef> {
        name.and_then(|name| self.repo(name))
            .into_iter()
            .chain(suffixes.into_iter().filter_map(|suffix| self.named(suffix)))
            .collect()
    }
}

pub(crate) fn account(name: &str) -> AccountName {
    match name.parse() {
        Ok(owner) => owner,
        #[expect(
            clippy::unreachable,
            reason = "every owner in GATEWAYS is a valid Door43 account name; the unit test every_registry_name_parses proves it"
        )]
        Err(_) => unreachable!("registry owner {name} must parse"),
    }
}

/// Whether `set` names `gateway` (matching owner without regard to ASCII case).
#[must_use]
pub fn matches_set(set: &LanguageSet, gateway: &Gateway) -> bool {
    set.gateway.named().is_some_and(|named| {
        named.language.eq_ignore_ascii_case(&gateway.language)
            && named.owner.as_str().eq_ignore_ascii_case(&gateway.owner)
    })
}

/// The gateway with this language and owner in `list`. Language and owner compare without
/// regard to ASCII case, as Door43 resolves them.
#[must_use]
pub fn find_in<'a>(list: &'a [Gateway], language: &str, owner: &str) -> Option<&'a Gateway> {
    list.iter()
        .find(|g| g.language.eq_ignore_ascii_case(language) && g.owner.eq_ignore_ascii_case(owner))
}

/// The gateway with this language and owner in the built-in registry. The owner compares
/// without regard to case, as Door43 resolves it.
pub fn find(language: &str, owner: &str) -> Option<&'static Gateway> {
    GATEWAYS
        .iter()
        .find(|g| g.language == language && g.owner.eq_ignore_ascii_case(owner))
}

/// The gateway a language set names, when `list` has it.
#[must_use]
pub fn of_set_in<'a>(list: &'a [Gateway], set: &LanguageSet) -> Option<&'a Gateway> {
    let gateway = set.gateway.named()?;
    find_in(list, &gateway.language, gateway.owner.as_str())
}

/// The gateway a language set names, when the registry has it.
pub fn of_set(set: &LanguageSet) -> Option<&'static Gateway> {
    let gateway = set.gateway.named()?;
    find(&gateway.language, gateway.owner.as_str())
}

/// English, the bundled suite's language and the fallback rung's (D30.2).
pub fn english() -> &'static Gateway {
    &GATEWAYS[0]
}

/// The one name screens show for a gateway language in `list`: its autonym. A language the
/// list does not name shows its tag (tC4 `gatewayDisplayName`).
#[must_use]
pub fn display_name_in(list: &[Gateway], language: &str) -> String {
    list.iter()
        .find(|g| g.language.eq_ignore_ascii_case(language))
        .map_or_else(|| language.to_owned(), |g| g.autonym.as_ref().to_owned())
}

/// The one name screens show for a gateway language: its autonym. A language the
/// registry does not name shows its tag (tC4 `gatewayDisplayName`).
pub fn display_name(language: &str) -> String {
    display_name_in(&GATEWAYS, language)
}

/// Whether a complete package for `gateway` is installed on this computer.
///
/// With `Some(kind)`, checks that specific project kind. With `None`, returns `true` when
/// either a Bible or an OBS package is completely installed.
#[must_use]
pub fn is_downloaded(
    installed: &[ResourcePin],
    gateway: &Gateway,
    kind: Option<ProjectKind>,
) -> bool {
    match kind {
        Some(kind) => language_set_from_installed(installed, gateway, kind).is_some(),
        None => {
            language_set_from_installed(installed, gateway, ProjectKind::Bible).is_some()
                || language_set_from_installed(installed, gateway, ProjectKind::Obs).is_some()
        }
    }
}

/// The owner that publishes a helps repository of this name, when exactly one registry
/// owner publishes its language (tC4 `orgForRepoName`). `fr_tn` is published by two
/// owners, so it names none. A Door43 export's metadata records the owner at export time,
/// which an organization rename makes stale (`Idiomas-Puentes`); the registry owner is
/// the address to use where it is unambiguous.
pub fn owner_for_repo_name(name: &RepoName) -> Option<&'static str> {
    let name = name.as_str();
    let language = SUFFIXES.iter().find_map(|suffix| {
        name.strip_suffix(suffix)
            .and_then(|rest| rest.strip_suffix('_'))
            .filter(|lang| !lang.is_empty())
    })?;
    let mut owners: Vec<&'static str> = GATEWAYS
        .iter()
        .filter(|g| g.language == language)
        .filter_map(|g| match &g.owner {
            Cow::Borrowed(s) => Some(*s),
            Cow::Owned(_) => None,
        })
        .collect();
    owners.dedup();
    match owners.as_slice() {
        [one] => Some(one),
        _ => None,
    }
}

fn default_true() -> bool {
    true
}

/// A gateway language discovered from Door43 or shipped in a release bundle (`gateways.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredGateway {
    pub language: String,
    pub owner: AccountName,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub autonym: String,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default = "default_true")]
    pub has_twl: bool,
    #[serde(default)]
    pub seen_tn: String,
    #[serde(default)]
    pub seen_tw: String,
    #[serde(default)]
    pub seen_ta: String,
}

impl StoredGateway {
    /// Lowercase `(language, owner)` key used to deduplicate gateway entries.
    #[must_use]
    pub fn key_lower(&self) -> (String, String) {
        (
            self.language.to_ascii_lowercase(),
            self.owner.as_str().to_ascii_lowercase(),
        )
    }

    /// Converts this stored entry into a [`Gateway`], preserving built-in metadata overrides
    /// (such as `ar_avd`/`ru_rlob` and `ur-deva`'s Devanagari autonym and direction) when it
    /// matches one of the 18 built-in entries.
    #[must_use]
    pub fn to_gateway(&self) -> Gateway {
        if let Some(builtin) = GATEWAYS.iter().find(|g| {
            g.language.eq_ignore_ascii_case(&self.language)
                && g.owner.eq_ignore_ascii_case(self.owner.as_str())
        }) {
            let mut merged = builtin.clone();
            merged.has_twl = self.has_twl;
            if !self.seen_tn.is_empty() {
                merged.seen.tn = Cow::Owned(self.seen_tn.clone());
            }
            if !self.seen_tw.is_empty() {
                merged.seen.tw = Cow::Owned(self.seen_tw.clone());
            }
            if !self.seen_ta.is_empty() {
                merged.seen.ta = Cow::Owned(self.seen_ta.clone());
            }
            return merged;
        }
        let autonym = if self.autonym.is_empty() {
            self.language.clone()
        } else {
            self.autonym.clone()
        };
        let name = if !self.name.is_empty() {
            self.name.clone()
        } else if let Some(known) = GATEWAYS
            .iter()
            .find(|g| g.language.eq_ignore_ascii_case(&self.language))
        {
            known.name.as_ref().to_owned()
        } else {
            String::new()
        };
        Gateway {
            language: Cow::Owned(self.language.clone()),
            owner: Cow::Owned(self.owner.as_str().to_owned()),
            name: Cow::Owned(name),
            autonym: Cow::Owned(autonym),
            direction: self.direction,
            has_twl: self.has_twl,
            has_bible: true,
            has_tq: true,
            has_simplified: true,
            literal: None,
            simplified: None,
            seen: Seen {
                tn: Cow::Owned(self.seen_tn.clone()),
                tw: Cow::Owned(self.seen_tw.clone()),
                ta: Cow::Owned(self.seen_ta.clone()),
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundledGatewaysFile {
    schema_version: u32,
    gateways: Vec<StoredGateway>,
}

/// Parses a release bundle's `gateways.json` file.
///
/// # Errors
///
/// Returns a message if the JSON is invalid, has an unsupported schema version, or contains
/// an empty language tag.
pub fn parse_bundled_gateways(bytes: &[u8]) -> Result<Vec<StoredGateway>, String> {
    let parsed: BundledGatewaysFile =
        serde_json::from_slice(bytes).map_err(|e| format!("invalid gateways.json: {e}"))?;
    if parsed.schema_version != BUNDLED_GATEWAYS_SCHEMA_VERSION {
        return Err(format!(
            "unsupported gateways.json schema version {}",
            parsed.schema_version
        ));
    }
    for entry in &parsed.gateways {
        if entry.language.trim().is_empty() {
            return Err(format!(
                "gateway entry for owner {} has an empty language tag",
                entry.owner
            ));
        }
    }
    Ok(parsed.gateways)
}

#[derive(Clone, Copy)]
enum DiscoveredSlot {
    Tn,
    Tw,
    Ta,
    Twl,
}

#[derive(Default)]
struct SlotRelease {
    tag: String,
    released: String,
    title: String,
    direction: Option<Direction>,
}

#[derive(Default)]
struct DiscoveredAcc {
    language: String,
    owner: Option<AccountName>,
    tn: Option<SlotRelease>,
    tw: Option<SlotRelease>,
    ta: Option<SlotRelease>,
    twl: Option<SlotRelease>,
}

fn is_obs_repo(repo_lower: &str, subject_lower: &str) -> bool {
    repo_lower.contains("_obs-")
        || repo_lower.ends_with("_obs")
        || subject_lower.starts_with("tsv obs")
        || subject_lower.starts_with("obs ")
}

fn discovered_slot(entry: &CatalogEntry, lang_lower: &str) -> Option<DiscoveredSlot> {
    let repo_lower = entry.repo.name.as_str().to_ascii_lowercase();
    let subject_lower = entry.subject.to_ascii_lowercase();
    if is_obs_repo(&repo_lower, &subject_lower) {
        return None;
    }
    // Match only the canonical repo names that `Gateway::repo_for` can actually fetch.
    let prefix = format!("{lang_lower}_");
    let suffix = repo_lower.strip_prefix(&prefix)?;
    match suffix {
        "tn" => Some(DiscoveredSlot::Tn),
        "tw" => Some(DiscoveredSlot::Tw),
        "ta" => Some(DiscoveredSlot::Ta),
        "twl" => Some(DiscoveredSlot::Twl),
        _ => None,
    }
}

fn update_slot(target: &mut Option<SlotRelease>, candidate: SlotRelease) {
    let replace = target.as_ref().is_none_or(|held| {
        (candidate.released.as_str(), candidate.tag.as_str())
            > (held.released.as_str(), held.tag.as_str())
    });
    if replace {
        *target = Some(candidate);
    }
}

/// Discovers gateway languages from Door43 catalog entries using tC4's rule:
/// one owner publishes released `stage=prod` tags for tN, tW, and tA in the same language.
/// OBS repositories are ignored; `has_twl` records whether `<lang>_twl` is also published.
#[must_use]
pub fn discover_gateways(entries: &[CatalogEntry]) -> Vec<StoredGateway> {
    let mut by_key: BTreeMap<(String, String), DiscoveredAcc> = BTreeMap::new();
    for entry in entries {
        if !matches!(entry.git_ref, CatalogRef::Tag(_)) || !entry.stage.eq_ignore_ascii_case("prod")
        {
            continue;
        }
        let language = entry.language.trim();
        if language.is_empty() {
            continue;
        }
        let lang_lower = language.to_ascii_lowercase();
        let Some(slot) = discovered_slot(entry, &lang_lower) else {
            continue;
        };
        let CatalogRef::Tag(ref tag) = entry.git_ref else {
            continue;
        };
        let owner_lower = entry.repo.owner.as_str().to_ascii_lowercase();
        let key = (lang_lower, owner_lower);
        let acc = by_key.entry(key).or_insert_with(|| {
            if let Some(builtin) = GATEWAYS.iter().find(|g| {
                g.language.eq_ignore_ascii_case(language)
                    && g.owner.eq_ignore_ascii_case(entry.repo.owner.as_str())
            }) {
                DiscoveredAcc {
                    language: builtin.language.as_ref().to_owned(),
                    owner: builtin.owner_account(),
                    ..DiscoveredAcc::default()
                }
            } else {
                DiscoveredAcc {
                    language: language.to_owned(),
                    owner: Some(entry.repo.owner.clone()),
                    ..DiscoveredAcc::default()
                }
            }
        });
        let direction = if entry.language_direction.eq_ignore_ascii_case("rtl") {
            Some(Direction::Rtl)
        } else if entry.language_direction.eq_ignore_ascii_case("ltr") {
            Some(Direction::Ltr)
        } else {
            None
        };
        let release = SlotRelease {
            tag: tag.to_string(),
            released: entry.released.clone().unwrap_or_default(),
            title: entry.language_title.trim().to_owned(),
            direction,
        };
        match slot {
            DiscoveredSlot::Tn => update_slot(&mut acc.tn, release),
            DiscoveredSlot::Tw => update_slot(&mut acc.tw, release),
            DiscoveredSlot::Ta => update_slot(&mut acc.ta, release),
            DiscoveredSlot::Twl => update_slot(&mut acc.twl, release),
        }
    }
    let mut out = Vec::new();
    for acc in by_key.into_values() {
        let (Some(tn), Some(tw), Some(ta), Some(owner)) = (acc.tn, acc.tw, acc.ta, acc.owner)
        else {
            continue;
        };
        let autonym = [&tn.title, &tw.title, &ta.title]
            .into_iter()
            .find(|t| !t.is_empty())
            .cloned()
            .unwrap_or_default();
        let direction = [tn.direction, tw.direction, ta.direction]
            .into_iter()
            .flatten()
            .next()
            .unwrap_or(Direction::Ltr);
        out.push(StoredGateway {
            language: acc.language,
            owner,
            name: String::new(),
            autonym,
            direction,
            has_twl: acc.twl.is_some(),
            seen_tn: tn.tag,
            seen_tw: tw.tag,
            seen_ta: ta.tag,
        });
    }
    out.sort_by_key(StoredGateway::key_lower);
    out
}

/// Installed `(language, owner)` gateway languages detected from helps pins on this computer.
fn installed_gateway_entries(installed: &[ResourcePin]) -> Vec<(String, AccountName, bool, Seen)> {
    const HELP_SUFFIXES: &[&str] = &["obs-tn", "obs-twl", "tn", "tw", "ta", "obs"];
    let mut found: BTreeMap<(String, String), (String, AccountName, bool, Seen)> = BTreeMap::new();
    let mut twl_keys: BTreeSet<(String, String)> = BTreeSet::new();
    for pin in installed {
        let owner = pin.repo.owner();
        let name = pin.repo.name().as_str();
        let lower_name = name.to_ascii_lowercase();
        let owner_lower = owner.as_str().to_ascii_lowercase();
        if let Some(lang) = lower_name.strip_suffix("_twl").filter(|l| !l.is_empty()) {
            twl_keys.insert((lang.to_owned(), owner_lower.clone()));
        }
        let Some((lang, suffix)) = HELP_SUFFIXES.iter().find_map(|suffix| {
            let tail = format!("_{suffix}");
            lower_name
                .strip_suffix(&tail)
                .filter(|lang| !lang.is_empty())
                .map(|lang| (lang.to_owned(), *suffix))
        }) else {
            continue;
        };
        let key = (lang.clone(), owner_lower);
        let entry = found.entry(key).or_insert_with(|| {
            (
                lang,
                owner.clone(),
                false,
                Seen {
                    tn: Cow::Borrowed(""),
                    tw: Cow::Borrowed(""),
                    ta: Cow::Borrowed(""),
                },
            )
        });
        if let Some(ver) = pin.version.as_ref() {
            match suffix {
                "tn" => entry.3.tn = Cow::Owned(ver.as_str().to_owned()),
                "tw" => entry.3.tw = Cow::Owned(ver.as_str().to_owned()),
                "ta" => entry.3.ta = Cow::Owned(ver.as_str().to_owned()),
                _ => {}
            }
        }
    }
    for (key, entry) in &mut found {
        entry.2 = twl_keys.contains(key);
    }
    found.into_values().collect()
}

/// Builds the single effective gateway list from:
/// 1. the 18 built-in floor entries (in their canonical order),
/// 2. the active catalog layer (`refreshed` if present, else `bundled`), and
/// 3. any gateway language with helps installed on this computer that the catalog omitted.
#[must_use]
pub fn effective_gateways(
    bundled: &[StoredGateway],
    refreshed: Option<&[StoredGateway]>,
    installed: &[ResourcePin],
) -> Vec<Gateway> {
    let active = refreshed.unwrap_or(bundled);
    let mut active_by_key: BTreeMap<(String, String), &StoredGateway> = BTreeMap::new();
    for entry in active {
        active_by_key.insert(entry.key_lower(), entry);
    }
    let mut bundled_by_key: BTreeMap<(String, String), &StoredGateway> = BTreeMap::new();
    for entry in bundled {
        bundled_by_key.insert(entry.key_lower(), entry);
    }
    let mut out = Vec::with_capacity(GATEWAYS.len() + active.len());
    let mut present: BTreeSet<(String, String)> = BTreeSet::new();
    for builtin in &GATEWAYS {
        let key = (
            builtin.language.to_ascii_lowercase(),
            builtin.owner.to_ascii_lowercase(),
        );
        present.insert(key.clone());
        if let Some(overlay) = active_by_key.get(&key) {
            out.push(overlay.to_gateway());
        } else {
            out.push(builtin.clone());
        }
    }
    let mut extra: Vec<Gateway> = active_by_key
        .iter()
        .filter(|(key, _)| present.insert((*key).clone()))
        .map(|(_, entry)| entry.to_gateway())
        .collect();
    extra.sort_by(|a, b| {
        (
            a.language.to_ascii_lowercase(),
            a.owner.to_ascii_lowercase(),
        )
            .cmp(&(
                b.language.to_ascii_lowercase(),
                b.owner.to_ascii_lowercase(),
            ))
    });
    out.extend(extra);

    let mut installed_extra = Vec::new();
    for (language, owner, has_twl, seen) in installed_gateway_entries(installed) {
        let key = (
            language.to_ascii_lowercase(),
            owner.as_str().to_ascii_lowercase(),
        );
        if !present.insert(key.clone()) {
            continue;
        }
        if let Some(meta) = active_by_key.get(&key).or_else(|| bundled_by_key.get(&key)) {
            installed_extra.push(meta.to_gateway());
        } else {
            let name = GATEWAYS
                .iter()
                .find(|g| g.language.eq_ignore_ascii_case(&language))
                .map_or_else(|| language.clone(), |g| g.name.as_ref().to_owned());
            installed_extra.push(Gateway {
                language: Cow::Owned(language.clone()),
                owner: Cow::Owned(owner.as_str().to_owned()),
                name: Cow::Owned(name),
                autonym: Cow::Owned(language),
                direction: Direction::Ltr,
                has_twl,
                has_bible: true,
                has_tq: true,
                has_simplified: true,
                literal: None,
                simplified: None,
                seen,
            });
        }
    }
    installed_extra.sort_by(|a, b| {
        (
            a.language.to_ascii_lowercase(),
            a.owner.to_ascii_lowercase(),
        )
            .cmp(&(
                b.language.to_ascii_lowercase(),
                b.owner.to_ascii_lowercase(),
            ))
    });
    out.extend(installed_extra);
    out
}

/// A pin among `installed` whose repository is `repo`, preferring the bundled suite's
/// identity when several commits are installed (tC4 `preferredNamedPin`), else the first.
/// A pin with no flavor is never taken: tC4 pins only what its metadata identifies.
pub(crate) fn preferred<'a>(
    installed: &'a [ResourcePin],
    repo: &RepoRef,
) -> Option<&'a ResourcePin> {
    let mut matches = installed
        .iter()
        .filter(|p| p.flavor.is_some() && p.is_repo(repo));
    let first = matches.next()?;
    let bundled = suite::bundled_pins();
    let is_bundled = |pin: &ResourcePin| bundled.iter().any(|b| b.same_identity(pin));
    if is_bundled(first) {
        return Some(first);
    }
    Some(matches.find(|p| is_bundled(p)).unwrap_or(first))
}

/// The language set of one gateway, built from what is installed (tC4
/// `languageSetFromInstalled`). `None` when a slot a set of `kind` needs is not
/// installed: a partial suite is never pinned (§5.3). Every slot is matched by the full
/// `<language>_<suffix>` name, so a multi-language owner never yields a mixed set. The
/// optional slots (questions, the simplified Bible, Open Bible Stories members, one image
/// pack) are pinned when installed.
pub fn language_set_from_installed(
    installed: &[ResourcePin],
    gateway: &Gateway,
    kind: ProjectKind,
) -> Option<LanguageSet> {
    let pick = |slot: SetSlot| {
        gateway
            .repo_for(slot)
            .and_then(|repo| preferred(installed, &repo))
    };
    let mut set = LanguageSet::new(gateway.gateway_language());
    for slot in LanguageSet::required(kind) {
        let pin = pick(*slot)?;
        set.pins.insert(*slot, pin.clone());
    }
    let optional = [
        SetSlot::TranslationNotes,
        SetSlot::TranslationQuestions,
        SetSlot::Obs,
        SetSlot::ObsNotes,
        SetSlot::ObsWordsLinks,
        SetSlot::ObsQuestions,
    ];
    for slot in optional {
        if let Some(pin) = pick(slot) {
            set.pins.entry(slot).or_insert_with(|| pin.clone());
        }
    }
    if let Some(pin) = gateway
        .simplified_candidates()
        .iter()
        .find_map(|repo| preferred(installed, repo))
    {
        set.pins.insert(SetSlot::SimplifiedText, pin.clone());
    }
    let owner = gateway.owner_account()?;
    let mut packs = installed.iter().filter(|p| {
        p.repo.owner() == &owner
            && p.flavor
                .as_deref()
                .is_some_and(|f| f.ends_with("/x-obsimages"))
    });
    if let (Some(pack), None) = (packs.next(), packs.next()) {
        set.pins.insert(SetSlot::ObsImages, pack.clone());
    }
    Some(set)
}

/// The release of a gateway's `slot` installed on this computer, when its pin names one: the
/// project's own pin when `project` is this gateway's set and that pin is installed, since an
/// update keeps the release it replaced; else the install a language set would pin
/// (`preferred`).
pub fn installed_release<'a>(
    installed: &'a [ResourcePin],
    gateway: &Gateway,
    slot: SetSlot,
    project: Option<&LanguageSet>,
) -> Option<&'a str> {
    let pinned = project
        .filter(|set| matches_set(set, gateway))
        .and_then(|set| set.pin(slot))
        .and_then(|pin| installed.iter().find(|i| i.same_identity(pin)));
    let pin = match pinned {
        Some(pin) => pin,
        None => preferred(installed, &gateway.repo_for(slot)?)?,
    };
    Some(pin.version.as_ref()?.as_str())
}

/// The Bibles a gateway package supplies for the source panes, each when installed
/// (tC4 `gatewayBiblesFromInstalled`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GatewayBibles {
    pub literal: Option<ResourcePin>,
    pub simplified: Option<ResourcePin>,
}

pub fn gateway_bibles_from_installed(
    installed: &[ResourcePin],
    gateway: &Gateway,
) -> GatewayBibles {
    let first = |candidates: Vec<RepoRef>| {
        candidates
            .iter()
            .find_map(|repo| preferred(installed, repo))
            .cloned()
    };
    GatewayBibles {
        literal: first(gateway.literal_candidates()),
        simplified: first(gateway.simplified_candidates()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin::ResourcePin;

    #[test]
    fn every_registry_name_parses_and_keys_are_unique() {
        let mut keys = std::collections::HashSet::new();
        for g in &GATEWAYS {
            assert!(g.owner.parse::<AccountName>().is_ok(), "{}", g.owner);
            assert!(keys.insert(g.key()), "duplicate {}", g.key());
            for slot in SetSlot::ALL {
                let _ = g.repo_for(slot);
            }
        }
        assert_eq!(GATEWAYS.len(), 18);
        assert_eq!(english().language, "en");
    }

    #[test]
    fn every_registry_bible_names_its_own_language() {
        for gateway in &GATEWAYS {
            for name in gateway
                .literal
                .as_deref()
                .into_iter()
                .chain(gateway.simplified.as_deref())
            {
                let repo = name
                    .parse::<RepoName>()
                    .expect("INV-REGISTRY-BIBLE-OWN-LANGUAGE: a declared Bible name must parse");
                assert!(
                    repo.as_str().starts_with(&format!("{}_", gateway.language)),
                    "INV-REGISTRY-BIBLE-OWN-LANGUAGE: {} names another language's Bible {repo}",
                    gateway.key(),
                );
            }
        }
    }

    #[test]
    fn registry_quirks_match_tc4() {
        let xenizo = find("fr", "xenizo").unwrap();
        assert!(!xenizo.has_bible);
        assert_eq!(xenizo.literal_candidates()[0].to_string(), "Xenizo/fr_ult");
        assert_eq!(find("fr", "MVHS").unwrap().key().to_string(), "fr::MVHS");
        let bsoj = find("ar", "BSOJ").unwrap();
        assert_eq!(bsoj.direction, Direction::Rtl);
        assert_eq!(bsoj.literal_candidates()[0].to_string(), "BSOJ/ar_avd");
        let ml = find("ml", "Door43-Catalog").unwrap();
        assert_eq!(
            ml.repo_for(SetSlot::TranslationWordsLinks)
                .unwrap()
                .to_string(),
            "unfoldingWord/en_twl"
        );
        assert_eq!(
            ml.repo_for(SetSlot::TranslationWords).unwrap().to_string(),
            "Door43-Catalog/ml_tw"
        );
        assert_eq!(
            find("en", "unfoldingWord")
                .unwrap()
                .repo_for(SetSlot::SimplifiedText)
                .unwrap()
                .to_string(),
            "unfoldingWord/en_ust"
        );
        assert_eq!(display_name("es-419"), "Español (Latinoamérica)");
        assert_eq!(display_name("xx"), "xx");
    }

    /// A letter of a right-to-left script: Hebrew, Arabic, Syriac, Thaana, N'Ko and the
    /// supplements and presentation forms of these (Unicode bidi classes R and AL).
    fn is_rtl_letter(c: char) -> bool {
        matches!(
            c as u32,
            0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
        )
    }

    /// The BCP 47 script subtag of a tag (`deva` in `ur-deva`), when it names one.
    fn script_subtag(tag: &str) -> Option<&str> {
        tag.split('-')
            .skip(1)
            .find(|s| s.len() == 4 && s.chars().all(|c| c.is_ascii_alphabetic()))
    }

    /// Whether `c` belongs to `script`; `None` for a script this table does not know, so an
    /// entry with a new script subtag must add its script here.
    fn in_script(script: &str, c: char) -> Option<bool> {
        let cp = c as u32;
        Some(match script.to_ascii_lowercase().as_str() {
            "deva" => matches!(cp, 0x0900..=0x097F | 0xA8E0..=0xA8FF),
            "arab" => matches!(
                cp,
                0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
            ),
            "latn" => c.is_ascii_alphabetic() || matches!(cp, 0x00C0..=0x024F),
            _ => return None,
        })
    }

    #[test]
    fn ur_deva_helps_read_left_to_right_and_are_named_in_devanagari() {
        let ur = find("ur-deva", "Door43-Catalog").unwrap();
        assert_eq!(ur.direction, Direction::Ltr);
        assert_eq!(ur.autonym, "\u{909}\u{930}\u{94d}\u{926}\u{942}");
        assert_eq!(ur.autonym, "उर्दू");
        assert_eq!(display_name("ur-deva"), "उर्दू");
    }

    #[test]
    fn every_gateway_reads_in_the_direction_of_its_script() {
        for g in &GATEWAYS {
            let letters: Vec<char> = g.autonym.chars().filter(|c| c.is_alphabetic()).collect();
            assert!(
                !letters.is_empty(),
                "{}: no letters in {}",
                g.key(),
                g.autonym
            );
            let rtl = letters.iter().filter(|c| is_rtl_letter(**c)).count();
            assert!(
                rtl == 0 || rtl == letters.len(),
                "{}: {} mixes directions",
                g.key(),
                g.autonym
            );
            let script = if rtl > 0 {
                Direction::Rtl
            } else {
                Direction::Ltr
            };
            assert_eq!(
                g.direction,
                script,
                "{}: {} is written in a {script:?} script",
                g.key(),
                g.autonym
            );
            if let Some(tag) = script_subtag(&g.language) {
                for c in &letters {
                    assert_eq!(
                        in_script(tag, *c),
                        Some(true),
                        "{}: the tag names {tag}, the autonym {} has {c}",
                        g.key(),
                        g.autonym
                    );
                }
            }
        }
        let rtl: Vec<String> = GATEWAYS
            .iter()
            .filter(|g| g.direction == Direction::Rtl)
            .map(|g| g.key().to_string())
            .collect();
        assert_eq!(rtl, ["fa::fa_gl", "ar::BSOJ"]);
    }

    #[test]
    fn owner_for_repo_name_is_unique_or_none() {
        let name = |s: &str| s.parse::<RepoName>().unwrap();
        assert_eq!(owner_for_repo_name(&name("es-419_tn")), Some("es-419_gl"));
        assert_eq!(owner_for_repo_name(&name("hi_obs-twl")), Some(BCS));
        assert_eq!(owner_for_repo_name(&name("fr_tn")), None);
        assert_eq!(owner_for_repo_name(&name("es-419_glt")), None);
        assert_eq!(owner_for_repo_name(&name("xx_tn")), None);
    }

    fn pin(path: &str, sha: char, flavor: &str) -> ResourcePin {
        ResourcePin::new(
            path.parse().unwrap(),
            sha.to_string().repeat(40).parse().unwrap(),
        )
        .with_flavor(flavor)
    }

    #[test]
    fn inv_source_card_names_installed_the_projects_release_first() {
        let english = english();
        let bundled = suite::english_helps()
            .pin(SetSlot::TranslationNotes)
            .unwrap()
            .clone();
        let update = pin(
            "git.door43.org/unfoldingWord/en_tn",
            'f',
            "parascriptural/x-bcvnotes",
        )
        .with_version("v92".parse().unwrap());
        let installed = vec![bundled.clone(), update.clone()];
        let release =
            |project| installed_release(&installed, english, SetSlot::TranslationNotes, project);
        let bundled_release = bundled.version.as_ref().map(|v| v.as_str());
        assert_eq!(
            release(None),
            bundled_release,
            "INV-SOURCE-CARD-NAMES-INSTALLED: with no project pin, the install a set would pin"
        );
        let mut updated = suite::english_helps().clone();
        updated.pins.insert(SetSlot::TranslationNotes, update);
        assert_eq!(
            release(Some(&updated)),
            Some("v92"),
            "INV-SOURCE-CARD-NAMES-INSTALLED: the project's updated pin, not the bundled release"
        );
        let mut missing = updated.clone();
        missing.pins.insert(
            SetSlot::TranslationNotes,
            pin(
                "git.door43.org/unfoldingWord/en_tn",
                '9',
                "parascriptural/x-bcvnotes",
            )
            .with_version("v93".parse().unwrap()),
        );
        assert_eq!(
            release(Some(&missing)),
            bundled_release,
            "INV-SOURCE-CARD-NAMES-INSTALLED: never a pinned release this computer lacks"
        );
    }

    #[test]
    fn a_set_from_installed_matches_full_names_and_never_mixes_languages() {
        let installed = vec![
            pin(
                "git.door43.org/translationCore-Create-BCS/bn_tn",
                'a',
                "parascriptural/x-bcvnotes",
            ),
            pin(
                "git.door43.org/translationCore-Create-BCS/hi_twl",
                'b',
                "parascriptural/x-bcvarticles",
            ),
            pin(
                "git.door43.org/translationCore-Create-BCS/hi_tw",
                'c',
                "parascriptural/x-bcvarticles",
            ),
            pin(
                "git.door43.org/translationCore-Create-BCS/hi_ta",
                'd',
                "peripheral/x-peripheralArticles",
            ),
        ];
        let hi = find("hi", BCS).unwrap();
        assert!(language_set_from_installed(&installed, hi, ProjectKind::Bible).is_none());
        let mut with_tn = installed.clone();
        with_tn.push(pin(
            "git.door43.org/translationCore-Create-BCS/hi_tn",
            'e',
            "parascriptural/x-bcvnotes",
        ));
        let set = language_set_from_installed(&with_tn, hi, ProjectKind::Bible).unwrap();
        assert_eq!(
            set.pin(SetSlot::TranslationNotes).unwrap().sha.to_hex(),
            "e".repeat(40)
        );
        assert!(set.is_complete(ProjectKind::Bible));
    }

    #[test]
    fn an_owner_without_twl_pins_the_bundled_english_links() {
        let en_twl = suite::english_twl().clone();
        let installed = vec![
            pin(
                "git.door43.org/unfoldingWord/en_twl",
                '1',
                "parascriptural/x-bcvarticles",
            ),
            en_twl.clone(),
            pin(
                "git.door43.org/Door43-Catalog/ml_tn",
                'a',
                "parascriptural/x-bcvnotes",
            ),
            pin(
                "git.door43.org/Door43-Catalog/ml_tw",
                'b',
                "parascriptural/x-bcvarticles",
            ),
            pin(
                "git.door43.org/Door43-Catalog/ml_ta",
                'c',
                "peripheral/x-peripheralArticles",
            ),
        ];
        let ml = find("ml", "Door43-Catalog").unwrap();
        let set = language_set_from_installed(&installed, ml, ProjectKind::Bible).unwrap();
        assert_eq!(set.pin(SetSlot::TranslationWordsLinks), Some(&en_twl));
        assert_eq!(
            set.pin(SetSlot::TranslationWords).unwrap().repo.to_string(),
            "git.door43.org/Door43-Catalog/ml_tw"
        );
    }

    #[test]
    fn registry_flags_never_hide_what_is_installed() {
        // Xenizo published no Bible and ru_gl no simplified text when tC4 looked; both
        // are installed here, and both are used, as tC4 uses them.
        let xenizo = find("fr", "Xenizo").unwrap();
        let fr_glt = pin(
            "git.door43.org/Xenizo/fr_glt",
            'a',
            "scripture/textTranslation",
        );
        let bibles = gateway_bibles_from_installed(std::slice::from_ref(&fr_glt), xenizo);
        assert_eq!(bibles.literal, Some(fr_glt));

        let ru = find("ru", "ru_gl").unwrap();
        assert!(!ru.has_simplified);
        let installed: Vec<ResourcePin> = [
            ("ru_tn", "parascriptural/x-bcvnotes"),
            ("ru_twl", "parascriptural/x-bcvarticles"),
            ("ru_tw", "parascriptural/x-bcvarticles"),
            ("ru_ta", "peripheral/x-peripheralArticles"),
            ("ru_tq", "parascriptural/x-bcvquestions"),
            ("ru_gst", "scripture/textTranslation"),
        ]
        .into_iter()
        .map(|(name, flavor)| pin(&format!("git.door43.org/ru_gl/{name}"), 'b', flavor))
        .collect();
        let set = language_set_from_installed(&installed, ru, ProjectKind::Bible).unwrap();
        let name = |slot| set.pin(slot).map(|p| p.repo.name().to_string());
        assert_eq!(name(SetSlot::SimplifiedText).as_deref(), Some("ru_gst"));
        assert_eq!(
            name(SetSlot::TranslationQuestions).as_deref(),
            Some("ru_tq")
        );
        assert_eq!(
            gateway_bibles_from_installed(&installed, ru)
                .simplified
                .map(|p| p.repo.name().to_string())
                .as_deref(),
            Some("ru_gst")
        );
    }

    #[test]
    fn gateway_bibles_take_the_registry_literal_name_first() {
        let installed = vec![
            pin(
                "git.door43.org/BSOJ/ar_glt",
                'a',
                "scripture/textTranslation",
            ),
            pin(
                "git.door43.org/BSOJ/ar_avd",
                'b',
                "scripture/textTranslation",
            ),
            pin(
                "git.door43.org/BSOJ/ar_gst",
                'c',
                "scripture/textTranslation",
            ),
        ];
        let bibles = gateway_bibles_from_installed(&installed, find("ar", "BSOJ").unwrap());
        assert_eq!(bibles.literal.unwrap().repo.name().as_str(), "ar_avd");
        assert_eq!(bibles.simplified.unwrap().repo.name().as_str(), "ar_gst");
    }

    #[test]
    fn gateway_bibles_take_the_registry_simplified_name_first() {
        let installed: Vec<_> = ["ar_ust", "ar_gst", "ar_arst"]
            .into_iter()
            .map(|name| {
                pin(
                    &format!("git.door43.org/BSOJ/{name}"),
                    'a',
                    "scripture/textTranslation",
                )
            })
            .collect();
        let arabic = find("ar", "BSOJ").unwrap();
        let bibles = gateway_bibles_from_installed(&installed, arabic);
        assert_eq!(
            bibles.simplified.unwrap().repo.name().as_str(),
            "ar_arst",
            "INV-GATEWAY-BIBLE-NAMED: the registry's simplified Bible precedes both suffix names"
        );
        assert_eq!(
            arabic
                .repo_for(SetSlot::SimplifiedText)
                .unwrap()
                .name
                .as_str(),
            "ar_arst",
            "INV-GATEWAY-BIBLE-NAMED: the slot and pane use the same registry name"
        );

        let ru_installed: Vec<_> = ["ru_ult", "ru_glt", "ru_rlob", "ru_ust", "ru_gst", "ru_rsob"]
            .into_iter()
            .map(|name| {
                pin(
                    &format!("git.door43.org/ru_gl/{name}"),
                    'b',
                    "scripture/textTranslation",
                )
            })
            .collect();
        let russian = find("ru", "ru_gl").unwrap();
        let ru_bibles = gateway_bibles_from_installed(&ru_installed, russian);
        assert_eq!(
            ru_bibles.literal.unwrap().repo.name().as_str(),
            "ru_rlob",
            "INV-GATEWAY-BIBLE-NAMED: ru_gl picks ru_rlob over ru_ult and ru_glt"
        );
        assert_eq!(
            ru_bibles.simplified.unwrap().repo.name().as_str(),
            "ru_rsob",
            "INV-GATEWAY-BIBLE-NAMED: ru_gl picks ru_rsob over ru_ust and ru_gst"
        );
        assert_eq!(
            russian
                .repo_for(SetSlot::SimplifiedText)
                .unwrap()
                .name
                .as_str(),
            "ru_rsob",
            "INV-GATEWAY-BIBLE-NAMED: ru_gl's simplified slot uses ru_rsob"
        );
    }

    #[test]
    fn the_set_and_download_adoption_take_the_registry_simplified_name() {
        let gateway = find("ar", "BSOJ").unwrap();
        let mut installed: Vec<_> = LanguageSet::required(ProjectKind::Bible)
            .iter()
            .map(|slot| {
                let mut pin = suite::english_helps().pin(*slot).unwrap().clone();
                pin.repo = format!("git.door43.org/{}", gateway.repo_for(*slot).unwrap())
                    .parse()
                    .unwrap();
                pin
            })
            .collect();
        let simplified = pin(
            "git.door43.org/BSOJ/ar_arst",
            'a',
            "scripture/textTranslation",
        )
        .with_version("v4.9".parse().unwrap());
        installed.push(simplified.clone());
        let mut primary = language_set_from_installed(&installed, gateway, ProjectKind::Bible)
            .expect("INV-GATEWAY-BIBLE-NAMED: the installed helps are a complete set");
        assert_eq!(
            primary.pin(SetSlot::SimplifiedText),
            Some(&simplified),
            "INV-GATEWAY-BIBLE-NAMED: the set pins the registry's Bible"
        );
        assert_eq!(
            installed_release(&installed, gateway, SetSlot::SimplifiedText, None),
            Some("v4.9"),
            "INV-GATEWAY-BIBLE-NAMED: the package row names the installed release"
        );
        primary.pins.remove(&SetSlot::SimplifiedText);
        let before = crate::sets::ProjectPins {
            primary: Some(primary),
            ..suite::project_pins()
        };
        let after = crate::gateway_change::merge_optional_pins(&before, gateway, &installed)
            .expect("INV-GATEWAY-BIBLE-NAMED: the downloaded named Bible fills the empty slot");
        assert_eq!(
            after.primary.as_ref().unwrap().pin(SetSlot::SimplifiedText),
            Some(&simplified)
        );
        assert_eq!(after.fallback, before.fallback);
        assert_eq!(after.extra_scripture[0], before.extra_scripture[0]);
        assert_eq!(
            after.extra_scripture[1],
            crate::sets::ScripturePane {
                id: "gst".parse().unwrap(),
                pin: simplified,
            },
            "INV-GATEWAY-BIBLE-NAMED: the English simplified pane moves to the package's Bible"
        );
    }

    #[allow(clippy::too_many_arguments, reason = "compact test fixture builder")]
    fn catalog_entry(
        owner: &str,
        name: &str,
        language: &str,
        subject: &str,
        tag: &str,
        stage: &str,
        is_tag: bool,
        released: &str,
        language_title: &str,
        language_direction: &str,
    ) -> CatalogEntry {
        CatalogEntry {
            repo: format!("{owner}/{name}").parse().unwrap(),
            title: name.to_owned(),
            subject: subject.to_owned(),
            abbreviation: String::new(),
            language: language.to_owned(),
            language_title: language_title.to_owned(),
            language_direction: language_direction.to_owned(),
            language_is_gl: true,
            stage: stage.to_owned(),
            git_ref: if is_tag {
                CatalogRef::Tag(tag.parse().unwrap())
            } else {
                CatalogRef::Branch(tag.to_owned())
            },
            commit: "a".repeat(40).parse().unwrap(),
            released: Some(released.to_owned()),
            metadata_type: "sb".to_owned(),
            metadata_version: "1.0.0".to_owned(),
            flavor_type: "parascriptural".to_owned(),
            flavor: "x-bcvnotes".to_owned(),
            content_format: String::new(),
            books: Vec::new(),
            ingredients: Vec::new(),
            topics: Vec::new(),
        }
    }

    #[test]
    fn discover_gateways_requires_released_prod_tn_tw_and_ta() {
        let entries = vec![
            // Complete RTL gateway without tWL; newer tN tag wins.
            catalog_entry(
                "NewRtl",
                "fa-test_tn",
                "fa-test",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2025-01-01T00:00:00Z",
                "فارسی تست",
                "rtl",
            ),
            catalog_entry(
                "NewRtl",
                "fa-test_tn",
                "fa-test",
                "TSV Translation Notes",
                "v2",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "فارسی تست",
                "rtl",
            ),
            catalog_entry(
                "NewRtl",
                "fa-test_tw",
                "fa-test",
                "Translation Words",
                "v3",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "فارسی تست",
                "rtl",
            ),
            catalog_entry(
                "NewRtl",
                "fa-test_ta",
                "fa-test",
                "Translation Academy",
                "v4",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "فارسی تست",
                "rtl",
            ),
            // Complete LTR gateway with tWL.
            catalog_entry(
                "FullOrg",
                "pt-br_tn",
                "pt-br",
                "TSV Translation Notes",
                "v10",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "Português",
                "ltr",
            ),
            catalog_entry(
                "FullOrg",
                "pt-br_tw",
                "pt-br",
                "Translation Words",
                "v11",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "Português",
                "ltr",
            ),
            catalog_entry(
                "FullOrg",
                "pt-br_ta",
                "pt-br",
                "Translation Academy",
                "v12",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "Português",
                "ltr",
            ),
            catalog_entry(
                "FullOrg",
                "pt-br_twl",
                "pt-br",
                "TSV Translation Words Links",
                "v13",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "Português",
                "ltr",
            ),
            // Missing tN, tW, or tA.
            catalog_entry(
                "MissingTn",
                "aa_tw",
                "aa",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "AA",
                "ltr",
            ),
            catalog_entry(
                "MissingTn",
                "aa_ta",
                "aa",
                "Translation Academy",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "AA",
                "ltr",
            ),
            catalog_entry(
                "MissingTw",
                "bb_tn",
                "bb",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "BB",
                "ltr",
            ),
            catalog_entry(
                "MissingTw",
                "bb_ta",
                "bb",
                "Translation Academy",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "BB",
                "ltr",
            ),
            catalog_entry(
                "MissingTa",
                "cc_tn",
                "cc",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "CC",
                "ltr",
            ),
            catalog_entry(
                "MissingTa",
                "cc_tw",
                "cc",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "CC",
                "ltr",
            ),
            // Non-prod / branch / OBS do not complete a gateway.
            catalog_entry(
                "PreprodTa",
                "yy_tn",
                "yy",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "YY",
                "ltr",
            ),
            catalog_entry(
                "PreprodTa",
                "yy_tw",
                "yy",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "YY",
                "ltr",
            ),
            catalog_entry(
                "PreprodTa",
                "yy_ta",
                "yy",
                "Translation Academy",
                "v1",
                "preprod",
                true,
                "2026-01-01T00:00:00Z",
                "YY",
                "ltr",
            ),
            catalog_entry(
                "BranchTa",
                "ww_tn",
                "ww",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "WW",
                "ltr",
            ),
            catalog_entry(
                "BranchTa",
                "ww_tw",
                "ww",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "WW",
                "ltr",
            ),
            catalog_entry(
                "BranchTa",
                "ww_ta",
                "ww",
                "Translation Academy",
                "master",
                "prod",
                false,
                "2026-01-01T00:00:00Z",
                "WW",
                "ltr",
            ),
            catalog_entry(
                "ObsOnly",
                "xx_obs-tn",
                "xx",
                "TSV OBS Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "XX",
                "ltr",
            ),
            catalog_entry(
                "ObsOnly",
                "xx_tw",
                "xx",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "XX",
                "ltr",
            ),
            catalog_entry(
                "ObsOnly",
                "xx_ta",
                "xx",
                "Translation Academy",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "XX",
                "ltr",
            ),
            // Non-canonical repo name matching by subject alone must not count.
            catalog_entry(
                "AltRepo",
                "qq_tn-alt",
                "qq",
                "TSV Translation Notes",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "QQ",
                "ltr",
            ),
            catalog_entry(
                "AltRepo",
                "qq_tw",
                "qq",
                "Translation Words",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "QQ",
                "ltr",
            ),
            catalog_entry(
                "AltRepo",
                "qq_ta",
                "qq",
                "Translation Academy",
                "v1",
                "prod",
                true,
                "2026-01-01T00:00:00Z",
                "QQ",
                "ltr",
            ),
        ];

        let found = discover_gateways(&entries);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!(found[0].language, "fa-test");
        assert_eq!(found[0].owner.as_str(), "NewRtl");
        assert_eq!(found[0].autonym, "فارسی تست");
        assert_eq!(found[0].direction, Direction::Rtl);
        assert!(!found[0].has_twl);
        assert_eq!(found[0].seen_tn, "v2");
        assert_eq!(found[1].language, "pt-br");
        assert_eq!(found[1].owner.as_str(), "FullOrg");
        assert_eq!(found[1].direction, Direction::Ltr);
        assert!(found[1].has_twl);
    }

    #[test]
    fn effective_gateways_keeps_floor_layers_and_downloaded_dropouts() {
        let bundled = vec![StoredGateway {
            language: "sw".to_owned(),
            owner: "BuildOrg".parse().unwrap(),
            name: String::new(),
            autonym: "Kiswahili".to_owned(),
            direction: Direction::Ltr,
            has_twl: true,
            seen_tn: "v5".to_owned(),
            seen_tw: "v6".to_owned(),
            seen_ta: "v7".to_owned(),
        }];
        // Before any refresh: 18 built-in + bundled.
        let before = effective_gateways(&bundled, None, &[]);
        assert_eq!(before.len(), 19);
        assert!(find_in(&before, "sw", "BuildOrg").is_some());

        // Built-in overrides (ar_avd, ur-deva) stay intact when catalog overlaps them.
        let refreshed = vec![
            StoredGateway {
                language: "ar".to_owned(),
                owner: "BSOJ".parse().unwrap(),
                name: String::new(),
                autonym: "Wrong Override".to_owned(),
                direction: Direction::Ltr,
                has_twl: true,
                seen_tn: "v99".to_owned(),
                seen_tw: "v98".to_owned(),
                seen_ta: "v97".to_owned(),
            },
            StoredGateway {
                language: "ur-deva".to_owned(),
                owner: "Door43-Catalog".parse().unwrap(),
                name: String::new(),
                autonym: "اردو".to_owned(),
                direction: Direction::Rtl,
                has_twl: false,
                seen_tn: "v20".to_owned(),
                seen_tw: "v21".to_owned(),
                seen_ta: "v22".to_owned(),
            },
        ];
        // A downloaded package dropped by Door43 stays in the list, using bundled metadata if known.
        let installed = vec![
            pin(
                "git.door43.org/BuildOrg/sw_tn",
                'a',
                "parascriptural/x-bcvnotes",
            ),
            pin(
                "git.door43.org/BuildOrg/sw_tw",
                'b',
                "parascriptural/x-bcvarticles",
            ),
            pin(
                "git.door43.org/BuildOrg/sw_ta",
                'c',
                "peripheral/x-peripheralArticles",
            ),
        ];
        let after = effective_gateways(&bundled, Some(&refreshed), &installed);
        let bsoj = find_in(&after, "ar", "BSOJ").unwrap();
        assert_eq!(bsoj.literal.as_deref(), Some("ar_avd"));
        assert_eq!(bsoj.autonym, "العربية");
        assert_eq!(bsoj.direction, Direction::Rtl);
        assert_eq!(bsoj.seen.tn, "v99");
        let ur = find_in(&after, "ur-deva", "Door43-Catalog").unwrap();
        assert_eq!(ur.autonym, "उर्दू");
        assert_eq!(ur.direction, Direction::Ltr);
        assert_eq!(ur.seen.tn, "v20");
        assert_eq!(
            find_in(&after, "sw", "BuildOrg").unwrap().autonym.as_ref(),
            "Kiswahili"
        );
        // Without local installs, sw dropped by the refresh is not offered.
        let after_without_install = effective_gateways(&bundled, Some(&refreshed), &[]);
        assert!(find_in(&after_without_install, "sw", "BuildOrg").is_none());
    }

    #[test]
    fn parse_bundled_gateways_validates_schema_and_language() {
        let valid = br#"{"schemaVersion":1,"gateways":[{"language":"sw","owner":"BuildOrg","autonym":"Kiswahili","direction":"ltr","hasTwl":true,"seenTn":"v1","seenTw":"v2","seenTa":"v3"}]}"#;
        let parsed = parse_bundled_gateways(valid).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].language, "sw");
        assert!(
            parse_bundled_gateways(br#"{"schemaVersion":2,"gateways":[]}"#)
                .unwrap_err()
                .contains("unsupported")
        );
        assert!(
            parse_bundled_gateways(
                br#"{"schemaVersion":1,"gateways":[{"language":" ","owner":"BuildOrg"}]}"#
            )
            .unwrap_err()
            .contains("empty language")
        );
    }
}
