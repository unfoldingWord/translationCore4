//! List, update, and remove the Door43 source packages downloaded on this computer (#1121).
//!
//! - `resources/packages` lists every installed Door43 resource with its language, owner, and
//!   version, reading no content files.
//! - `resources/removePackage` refuses removal while any project on this computer (open or
//!   closed) pins the exact `(owner, repo, sha)`, naming every pinning project. It fails
//!   closed if the project list or any project's pins cannot be read.
//! - `resources/updatePackage` downloads the newest published Door43 release beside the old
//!   folder and never moves any project's pins.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::Value;
use tc_api::ApiError;
use tc_api::endpoint::NetKind;
use tc_api::ids::{JobId, ProjectRef};
use tc_api::jobs::{JobKind, Phase};
use tc_api::refusal::{Refusal, ResourceRefusal};
use tc_api::resources::{
    Downloaded, DownloadedPackage, PackageId, Packages, PackagesView, RemovePackage, UpdatePackage,
};
use tc_api::shown::Direction;
use tc_door43::{Door43Error, GitOid};
use tc_journal::fold::DerivedFile;
use tc_resources::gateways::Gateway;
use tc_resources::{
    DCS_HOST, InstallError, Packaging, ProjectPins, RepoPath, ResourcePin, install_dcs_watched,
    pin_release,
};

use crate::app::App;
use crate::backend::StoreError;
use crate::dispatch::Handle;
use crate::home::card_facts;
use crate::jobs::{JobCtx, JobEnd, JobSpec};
use crate::language_search::{LanguageIndex, language_name};
use crate::resources::{JobWatch, gateway_dir};
use crate::session::ProjectSession;

/// Parses a wire [`PackageId`] into the exact Door43 [`ResourcePin`] identity.
fn parse_package_pin(id: &PackageId) -> Result<ResourcePin, ApiError> {
    let repo: RepoPath = format!("{DCS_HOST}/{}/{}", id.owner, id.repo)
        .parse()
        .map_err(|e: tc_resources::ParseError| ApiError::BadRequest {
            field: "package".to_owned(),
            reason: e.to_string(),
        })?;
    let sha: GitOid = id
        .sha
        .parse()
        .map_err(|e: tc_core::DigestError| ApiError::BadRequest {
            field: "package".to_owned(),
            reason: e.to_string(),
        })?;
    Ok(ResourcePin::new(repo, sha))
}

fn pin_version_label(pin: &ResourcePin) -> String {
    pin.version.as_ref().map_or_else(
        || pin.sha.to_hex().chars().take(12).collect(),
        ToString::to_string,
    )
}

/// Resolves the language display name, BCP 47 code, and script direction for an installed
/// resource from its repository name (`<lang>_<suffix>`).
fn language_of_install(pin: &ResourcePin, gateways: &[Gateway]) -> (String, String, Direction) {
    let repo_name = pin.repo.name().as_str();
    let owner = pin.repo.owner().as_str();
    let code = repo_name
        .split_once('_')
        .map_or(repo_name, |(lang, _)| lang);
    if let Some(g) = gateways
        .iter()
        .find(|g| g.language.eq_ignore_ascii_case(code) && g.owner.eq_ignore_ascii_case(owner))
        .or_else(|| {
            gateways
                .iter()
                .find(|g| g.language.eq_ignore_ascii_case(code))
        })
    {
        return (
            g.autonym.as_ref().to_owned(),
            g.language.as_ref().to_owned(),
            gateway_dir(g.direction),
        );
    }
    if let Ok(index) = LanguageIndex::shared()
        && let Some(row) = index.rows().find(|r| r.lc.eq_ignore_ascii_case(code))
    {
        let display = if row.ln.is_empty() {
            language_name(row)
        } else {
            &row.ln
        };
        return (display.to_owned(), row.lc.clone(), row.ld);
    }
    (code.to_owned(), code.to_owned(), Direction::Ltr)
}

/// Returns the sorted display names of every project on this computer (open or closed) that
/// pins `target`. Fails closed if listing projects or reading any project's pins errors.
async fn pinning_projects(app: &App, target: &ResourcePin) -> Result<Vec<String>, String> {
    let active: HashMap<ProjectRef, Arc<ProjectSession>> = app
        .inner
        .sessions
        .active_sessions()
        .into_iter()
        .map(|session| (session.scope().project.clone(), session))
        .collect();
    let store = app.inner.sessions.store().clone();
    let target = target.clone();
    tokio::task::spawn_blocking(move || {
        let listing = store
            .list()
            .map_err(|e| format!("could not list projects: {e}"))?;
        let mut names = BTreeSet::new();
        for entry in listing.projects {
            let pins =
                if let Some(session) = active.get(&entry.folder) {
                    crate::understand::project_pins(&session.read())
                        .map_err(|e| format!("could not read pins of {}: {e}", entry.folder))?
                } else {
                    match store.derived_file(&entry.folder, &DerivedFile::Resources) {
                        Ok(Some(bytes)) => {
                            let json: Value = serde_json::from_slice(&bytes).map_err(|e| {
                                format!("could not parse resources.json of {}: {e}", entry.folder)
                            })?;
                            Some(ProjectPins::from_resources_json(&json).map_err(|e| {
                                format!("could not read pins of {}: {e}", entry.folder)
                            })?)
                        }
                        Ok(None) => None,
                        Err(StoreError::NotAProject) => continue,
                        Err(e) => {
                            return Err(format!("could not read pins of {}: {e}", entry.folder));
                        }
                    }
                };
            let is_pinned = pins
                .as_ref()
                .is_some_and(|p| p.all_pins().iter().any(|pin| pin.same_identity(&target)));
            if is_pinned {
                let display = match store.peek(&entry.folder) {
                    Ok(peek) => {
                        let kind = match entry.kind {
                            tc_journal::fold::ProjectKind::Bible => {
                                tc_api::home::ProjectKind::Bible
                            }
                            tc_journal::fold::ProjectKind::Stories => {
                                tc_api::home::ProjectKind::Stories
                            }
                        };
                        card_facts(
                            &peek.metadata,
                            peek.text_direction.as_deref(),
                            &entry.folder,
                            kind,
                        )
                        .name
                    }
                    Err(_) => entry.folder.to_string(),
                };
                names.insert(display);
            }
        }
        Ok(names.into_iter().collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

impl Handle<Packages> for App {
    async fn handle(&self, _req: Packages) -> Result<PackagesView, ApiError> {
        let store = self.inner.resources.clone();
        let inventory = tokio::task::spawn_blocking(move || store.installed())
            .await
            .map_err(|e| {
                self.internal(
                    "could not list installed packages",
                    crate::reports::facts(serde_json::json!({"reason": e.to_string()})),
                )
            })?
            .map_err(|e| {
                self.internal(
                    "could not list installed packages",
                    crate::reports::facts(serde_json::json!({"reason": e.to_string()})),
                )
            })?;
        let dcs_pins: Vec<ResourcePin> = inventory
            .installs
            .iter()
            .filter_map(tc_resources::Installed::dcs_pin)
            .collect();
        let gateways = self.inner.catalog.gateways(&dcs_pins);
        let mut packages: Vec<DownloadedPackage> = dcs_pins
            .iter()
            .map(|pin| {
                let (language, language_code, direction) = language_of_install(pin, &gateways);
                DownloadedPackage {
                    id: PackageId {
                        owner: pin.repo.owner().as_str().to_owned(),
                        repo: pin.repo.name().as_str().to_owned(),
                        sha: pin.sha.to_hex(),
                    },
                    language,
                    language_code,
                    direction,
                    version: pin_version_label(pin),
                }
            })
            .collect();
        packages.sort_by(|a, b| {
            (
                a.language.to_lowercase(),
                a.id.owner.to_ascii_lowercase(),
                a.id.repo.to_ascii_lowercase(),
                a.version.as_str(),
                a.id.sha.as_str(),
            )
                .cmp(&(
                    b.language.to_lowercase(),
                    b.id.owner.to_ascii_lowercase(),
                    b.id.repo.to_ascii_lowercase(),
                    b.version.as_str(),
                    b.id.sha.as_str(),
                ))
        });
        let unreadable = u32::try_from(inventory.unreadable.len()).unwrap_or(u32::MAX);
        Ok(PackagesView {
            packages,
            unreadable,
        })
    }
}

impl Handle<RemovePackage> for App {
    async fn handle(&self, req: RemovePackage) -> Result<(), ApiError> {
        let target = parse_package_pin(&req.package)?;
        let _guard = self.inner.package_remove_lock.lock().await;
        let pinned_by = pinning_projects(self, &target).await.map_err(|reason| {
            ApiError::Refused(Refusal::Resources(ResourceRefusal::PackageRemoveFailed {
                reason,
            }))
        })?;
        if !pinned_by.is_empty() {
            return Err(ApiError::Refused(Refusal::Resources(
                ResourceRefusal::PackagePinned {
                    projects: pinned_by.join(", "),
                },
            )));
        }
        let store = self.inner.resources.clone();
        let to_remove = target.clone();
        let removed = tokio::task::spawn_blocking(move || store.remove_dcs(&to_remove))
            .await
            .map_err(|e| {
                ApiError::Refused(Refusal::Resources(ResourceRefusal::PackageRemoveFailed {
                    reason: e.to_string(),
                }))
            })?
            .map_err(|e| {
                ApiError::Refused(Refusal::Resources(ResourceRefusal::PackageRemoveFailed {
                    reason: e.to_string(),
                }))
            })?;
        if removed {
            self.invalidate_home_resources();
            for session in self.inner.sessions.active_sessions() {
                session.books().forget().await;
            }
        }
        Ok(())
    }
}

fn update_error(repo: &str, err: Door43Error) -> JobEnd {
    match err {
        Door43Error::Cancelled { .. } => JobEnd::Cancelled,
        Door43Error::Offline { .. } => JobEnd::Failed(ApiError::NeedsInternet(NetKind::Sources)),
        Door43Error::NotFound { .. } => JobEnd::Failed(ApiError::Refused(Refusal::Resources(
            ResourceRefusal::PackageUpdateFailed {
                reason: format!("{repo}: no published release found on Door43"),
            },
        ))),
        other => JobEnd::Failed(ApiError::Refused(Refusal::Resources(
            ResourceRefusal::PackageUpdateFailed {
                reason: format!("{repo}: {other}"),
            },
        ))),
    }
}

impl Handle<UpdatePackage> for App {
    async fn handle(&self, req: UpdatePackage) -> Result<JobId, ApiError> {
        let target = parse_package_pin(&req.package)?;
        let store = self.inner.resources.clone();
        let lookup = target.clone();
        let installed = tokio::task::spawn_blocking(move || store.dcs(&lookup))
            .await
            .map_err(|e| {
                ApiError::Refused(Refusal::Resources(ResourceRefusal::PackageUpdateFailed {
                    reason: e.to_string(),
                }))
            })?
            .map_err(|e| {
                ApiError::Refused(Refusal::Resources(ResourceRefusal::PackageUpdateFailed {
                    reason: e.to_string(),
                }))
            })?
            .ok_or_else(|| ApiError::BadRequest {
                field: "package".to_owned(),
                reason: "package is not installed on this computer".to_owned(),
            })?;
        let existing_flavor = installed.dcs_pin().and_then(|p| p.flavor);
        let client = self.resources_client()?;
        let repo_name = target.repo.name().as_str().to_owned();
        let path = target.repo.clone();
        let spec = JobSpec::new(
            JobKind::Download,
            Phase::Install {
                repo: repo_name.clone(),
            },
        );
        let app = self.clone();
        let runtime = tokio::runtime::Handle::current();
        Ok(self
            .inner
            .jobs
            .start_typed_blocking::<UpdatePackage, _>(spec, move |ctx: JobCtx| {
                if ctx.cancel.check().is_err() {
                    return Err(JobEnd::Cancelled);
                }
                let release = runtime
                    .block_on(async {
                        tokio::select! {
                            biased;
                            () = ctx.cancel.cancelled() => Err(Door43Error::Cancelled {
                                route: String::new(),
                            }),
                            res = client.latest_release(path.repo()) => res,
                        }
                    })
                    .map_err(|e| update_error(&repo_name, e))?;
                let mut newest = runtime
                    .block_on(async {
                        tokio::select! {
                            biased;
                            () = ctx.cancel.cancelled() => Err(InstallError::Door43(Door43Error::Cancelled {
                                route: String::new(),
                            })),
                            res = pin_release(&client, &path, &release.tag) => res,
                        }
                    })
                    .map_err(|e| match e {
                        InstallError::Door43(d) => update_error(&repo_name, d),
                        other => JobEnd::Failed(ApiError::Refused(Refusal::Resources(
                            ResourceRefusal::PackageUpdateFailed {
                                reason: format!("{repo_name}: {other}"),
                            },
                        ))),
                    })?;
                newest.flavor = existing_flavor;
                let store = &app.inner.resources;
                if store
                    .dcs(&newest)
                    .map_err(|e| {
                        JobEnd::Failed(ApiError::Refused(Refusal::Resources(
                            ResourceRefusal::PackageUpdateFailed {
                                reason: format!("{repo_name}: {e}"),
                            },
                        )))
                    })?
                    .is_some()
                {
                    return Ok(Downloaded::AlreadyHere);
                }
                let phase = Phase::Install {
                    repo: repo_name.clone(),
                };
                ctx.progress.phase(phase.clone(), None);
                let watch = JobWatch {
                    progress: ctx.progress.clone(),
                    cancel: ctx.cancel.clone(),
                    phase,
                };
                let packaging = Packaging::for_pin(&newest);
                runtime
                    .block_on(install_dcs_watched(store, &client, &newest, packaging, &watch))
                    .map_err(|e| match e {
                        InstallError::Door43(d) => update_error(&repo_name, d),
                        other => JobEnd::Failed(ApiError::Refused(Refusal::Resources(
                            ResourceRefusal::PackageUpdateFailed {
                                reason: format!("{repo_name}: {other}"),
                            },
                        ))),
                    })?;
                // Never move any project's pins (`adopt_downloaded_pins` is intentionally not called).
                app.invalidate_home_resources();
                Ok(Downloaded::Fetched)
            }))
    }
}
