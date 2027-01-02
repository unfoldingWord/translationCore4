//! Get source texts (M8 steps 1 and 2, unit B9a; `tC4:src/views/modals/SourceTexts.jsx`), over
//! the open project. Step 1: the project's pinned resources with Check for updates (C8 reads
//! the offers), and the gateway-language packages with how many this session downloaded. Step
//! 2: the package for one book from Door43's catalog, its rows to keep or leave out, and
//! Download. While a download runs, Cancel stops it: tC4 has none, and a slow connection can
//! hold a package for minutes (a declared difference, AGENTS.md "Matching tC4").

use std::sync::Arc;

use crate::app::pane_download::PaneDl;
use leptos::prelude::*;
use tc_api::resources::{
    Downloaded, DownloadedPackage, GatewayPackage, PackageRole, PackageRow, RepoMove, SetOffer,
    SetRung, SourceGateway, TextKind, TextOffer,
};
use tc_api::shown::Direction;
use tc_core::BookId;

use crate::app::forms::chapters;
use crate::app::shell::CurrentProject;
use crate::app::sources::{Dl, PackageAction, PackageNotice, SourcesForm};
use crate::app::upgrades::{Installing, UpgradeState};
use crate::app::web::{Actions, AppCtx, use_app};
use crate::ds::{
    Attrs, Badge, BadgeSize, BadgeTone, Button, ButtonVariant, Callout, CalloutTone, OptionCard,
    Overline, Select, SelectOption, Size,
};
use crate::i18n::{Key, book_name, keys, t};

fn dir_attr(dir: Direction) -> &'static str {
    match dir {
        Direction::Ltr => "ltr",
        Direction::Rtl => "rtl",
    }
}

fn role_name(role: PackageRole) -> Key {
    match role {
        PackageRole::Text => keys::sources::ROLE_TEXT,
        PackageRole::Notes | PackageRole::ObsNotes => keys::sources::ROLE_NOTES,
        PackageRole::Questions => keys::sources::ROLE_QUESTIONS,
        PackageRole::WordLinks | PackageRole::ObsWords => keys::sources::ROLE_WORD_LINKS,
        PackageRole::Words => keys::sources::ROLE_WORDS,
        PackageRole::Academy => keys::sources::ROLE_ACADEMY,
        PackageRole::ObsText => keys::sources::ROLE_OBS_TEXT,
        PackageRole::ObsImages => keys::sources::ROLE_OBS_IMAGES,
    }
}

/// The dialog, while `s.modal` is Sources.
#[component]
pub fn SourceTexts() -> impl IntoView {
    let Some(AppCtx { s, actions }) = use_app() else {
        return ().into_any();
    };
    let src = s.src.clone();
    let pane_dl = s.pane_dl.clone();
    let fix_fetch_busy = s.fix_fetch_busy.clone();
    let (up, project) = (s.up.clone(), s.project.clone());
    let gateway = {
        let src = src.clone();
        Memo::new(move |_| src.with(|src| src.gateway.clone()))
    };
    // tC4 gives step 1 no footer at all (`footer={g ? … : null}`), so a change of step draws
    // the dialog again. A download keeps its line and its Cancel on step 1 too, and its
    // finished line until the next choice (#982, a declared difference).
    let footed = {
        let (src, pane_dl) = (src.clone(), pane_dl.clone());
        Memo::new(move |_| {
            gateway.with(Option::is_some)
                || src.with(SourcesForm::has_line)
                || pane_dl.with(PaneDl::is_active)
        })
    };
    (move || {
        sources_modal(
            &actions,
            &src,
            &pane_dl,
            &fix_fetch_busy,
            &up,
            &project,
            gateway,
            footed.get(),
        )
    })
    .into_any()
}

#[expect(
    clippy::too_many_arguments,
    reason = "modal inputs: actions, shared download signals, upgrade/project state, and footer flag"
)]
fn sources_modal(
    actions: &Actions,
    src: &ArcRwSignal<SourcesForm>,
    pane_dl: &ArcRwSignal<PaneDl>,
    fix_fetch_busy: &ArcRwSignal<bool>,
    up: &ArcRwSignal<UpgradeState>,
    project: &ArcRwSignal<Option<CurrentProject>>,
    gateway: Memo<Option<GatewayPackage>>,
    footed: bool,
) -> AnyView {
    let footer: Option<ChildrenFn> = footed.then(|| {
        let (actions, src, pane_dl, fix_fetch_busy, project) = (
            actions.clone(),
            src.clone(),
            pane_dl.clone(),
            fix_fetch_busy.clone(),
            project.clone(),
        );
        Arc::new(move || footer(&actions, &src, &pane_dl, &fix_fetch_busy, &project).into_any())
            as ChildrenFn
    });
    let children: ChildrenFn = {
        let (actions, src, pane_dl, fix_fetch_busy) = (
            actions.clone(),
            src.clone(),
            pane_dl.clone(),
            fix_fetch_busy.clone(),
        );
        let (up, project) = (up.clone(), project.clone());
        Arc::new(move || {
            let (actions, src) = (actions.clone(), src.clone());
            let (up, project) = (up.clone(), project.clone());
            let offline = {
                let (actions, src) = (actions.clone(), src.clone());
                move || {
                    src.with(|src| src.needs_internet && src.gateway.is_some()).then(|| {
                        let actions = actions.clone();
                        view! {
                            <Callout tone=CalloutTone::Kindle style=crate::css! { "display": "flex", "align-items": "center", "gap": 10 }>
                                <span style="flex: 1 1 0%;">{t(keys::sources::OFFLINE, &[])}</span>
                                <Button
                                    size=Size::Sm
                                    attrs=Attrs::from([("data-testid", "sources-allow-internet")])
                                    style=crate::css! { "background": "var(--uw-kindle)", "flex": "none" }
                                    on_click=Callback::new(move |_| actions.allow_sources())
                                >
                                    {t(keys::sources::GO_ONLINE, &[])}
                                </Button>
                            </Callout>
                        }
                    })
                }
            };
            let packages = {
                let (src, project) = (src.clone(), project.clone());
                Memo::new(move |_| {
                    let here = project.with(|p| p.as_ref().map(|p| p.at.clone()));
                    src.with(|src| src.packages(here.as_ref()).cloned())
                })
            };
            let body = {
                let (pane_dl, fix_fetch_busy) = (pane_dl.clone(), fix_fetch_busy.clone());
                move || match gateway.get() {
                    None => {
                        let packages = packages.get();
                        let pinned = packages.as_ref().is_some_and(|p| p.pinned);
                        let gateways = packages.map(|p| p.gateways).unwrap_or_default();
                        view! {
                            {resource_updates(&actions, &up, &project, pinned)}
                            {language_step(&actions, gateways)}
                            {downloaded_packages_section(&actions, &src, &pane_dl, &fix_fetch_busy)}
                        }
                        .into_any()
                    }
                    Some(g) => gateway_step(&actions, &src, &project, g).into_any(),
                }
            };
            view! { {offline} {body} }.into_any()
        })
    };
    let close = actions.clone();
    crate::ds::Modal(crate::ds::ModalProps {
        width: Some(640.into()),
        attrs: Attrs::from([("data-testid", "sources-modal")]),
        title: Some((move || move || t(keys::sources::TITLE, &[])).into()),
        subtitle: Some((move || move || t(keys::sources::SUBTITLE, &[])).into()),
        close_label: Some(Signal::derive(|| t(keys::common::CLOSE, &[]))),
        on_close: Some(Callback::new(move |()| close.close_modal())),
        footer,
        children: Some(children),
        ..Default::default()
    })
    .into_any()
}

/// J12's "Pinned resources" with Check for updates (tC4 `ResourceUpdates`), for a project with
/// language sets: on demand and online only, the offers per language set and per scripture
/// text. Accepting installs the release and opens the confirmation, where the pins move.
fn resource_updates(
    actions: &Actions,
    up: &ArcRwSignal<UpgradeState>,
    project: &ArcRwSignal<Option<CurrentProject>>,
    pinned: bool,
) -> impl IntoView + use<> {
    let (actions, up, project) = (actions.clone(), up.clone(), project.clone());
    pinned.then(|| {
        let check = actions.clone();
        let here = {
            let project = project.clone();
            move || project.with(|p| p.as_ref().map(|p| p.at.clone()))
        };
        let checking = {
            let (up, here) = (up.clone(), here.clone());
            Signal::derive(move || {
                let here = here();
                up.with(|up| up.checking(here.as_ref()))
            })
        };
        let progress = {
            let (up, here) = (up.clone(), here.clone());
            move || {
                let here = here();
                up.with(|up| up.progress(here.as_ref()).map(str::to_owned)).map(|repo| {
                    view! {
                        <p data-testid="upgrade-progress" style="font-size: var(--fs-caption-lg); color: var(--text-secondary); font-weight: var(--fw-bold); margin: 0px;">
                            {t(keys::sources::PROGRESS, &[("repo", &repo)])}
                        </p>
                    }
                })
            }
        };
        // A failed check is said only in the open it was made for.
        let error = {
            let (up, here) = (up.clone(), here.clone());
            move || {
                let here = here();
                up.with(|up| {
                    up.error(here.as_ref())
                        .map(str::to_owned)
                        .or_else(|| up.check_error(here.as_ref()))
                })
                .map(|error| {
                    view! {
                        <Callout
                            tone=CalloutTone::Warn
                            attrs=Attrs::from([("role", "alert"), ("data-testid", "upgrade-error")])
                            style=crate::css! { "overflow-wrap": "anywhere" }
                        >
                            {error}
                        </Callout>
                    }
                })
            }
        };
        // Offers show only for the open they were asked for.
        let offers = {
            let (actions, up) = (actions.clone(), up.clone());
            move || {
                let here = here();
                let (offers, installing) = up.with(|up| {
                    (
                        up.offers_for(here.as_ref()).cloned(),
                        up.installing(here.as_ref()).cloned(),
                    )
                });
                let offers = offers?;
                let sets = offers
                    .view
                    .sets
                    .iter()
                    .map(|offer| offer_card(&actions, offer, &installing))
                    .collect_view();
                Some(view! {
                    {sets}
                    {text_offers(&actions, &offers.view.texts, &installing)}
                })
            }
        };
        view! {
            <div data-testid="resource-updates" style="display: flex; flex-direction: column; gap: 8px; padding-bottom: 6px;">
                <div style="display: flex; align-items: center; gap: 10px;">
                    <Overline tag="span">{t(keys::upgrade::TITLE, &[])}</Overline>
                    <div style="flex: 1 1 0%;"></div>
                    <Button
                        size=Size::Sm
                        variant=ButtonVariant::Secondary
                        disabled=checking
                        attrs=Attrs::from([("data-testid", "check-updates")])
                        on_click=Callback::new(move |_| check.check_for_updates())
                    >
                        {move || if checking.get() { t(keys::upgrade::CHECKING, &[]) } else { t(keys::upgrade::CHECK, &[]) }}
                    </Button>
                </div>
                {progress}
                {error}
                {offers}
            </div>
        }
    })
}

const OFFER_BOX: &str = "border: var(--stroke) solid var(--border); border-radius: var(--radius-lg); padding: 10px 14px; display: flex; flex-direction: column; gap: 6px;";
const OFFER_TITLE: &str =
    "font-weight: var(--fw-heavy); color: var(--uw-ocean); font-size: var(--fs-ui-sm);";
const OFFER_ROW: &str =
    "font-size: var(--fs-caption-lg); color: var(--text-secondary); font-family: var(--font-mono);";
const CURRENT: &str =
    "font-size: var(--fs-caption); color: var(--tc-valid-strong); font-weight: var(--fw-bold);";

fn date_label(published: &Option<String>) -> String {
    published
        .as_deref()
        .map(|p| p.chars().take(10).collect())
        .unwrap_or_default()
}

fn row_text(change: &RepoMove) -> String {
    t(
        keys::upgrade::ROW,
        &[
            ("repo", &change.repo),
            ("from", &change.from),
            ("to", &change.to),
            ("date", &date_label(&change.published)),
        ],
    )
}

/// One language set's offer (tC4 `OfferCard`).
fn offer_card(actions: &Actions, offer: &SetOffer, installing: &Option<Installing>) -> AnyView {
    let rung = match offer.rung {
        SetRung::Primary => "primary",
        SetRung::Fallback => "fallback",
    };
    let key = match offer.rung {
        SetRung::Primary => keys::upgrade::set::PRIMARY,
        SetRung::Fallback => keys::upgrade::set::FALLBACK,
    };
    let title = t(key, &[("lang", &offer.language)]);
    let busy = *installing == Some(Installing::Set(offer.rung));
    let any = installing.is_some();
    let n = offer.moves.len();
    let action = if n > 0 {
        let (actions, which) = (actions.clone(), offer.rung);
        view! {
            <Button
                size=Size::Sm
                disabled=any
                attrs=Attrs::new().with("data-testid", format!("upgrade-set-{rung}"))
                on_click=Callback::new(move |_| actions.upgrade_set(which))
            >
                {if busy { t(keys::upgrade::INSTALLING, &[]) } else { t(keys::upgrade::UPGRADE_SET, &[("n", &n)]) }}
            </Button>
        }
        .into_any()
    } else {
        view! {
            <span data-testid=format!("upgrade-current-{rung}") style=CURRENT>{t(keys::upgrade::UP_TO_DATE, &[])}</span>
        }
        .into_any()
    };
    let rows = offer
        .moves
        .iter()
        .map(|m| view! { <div data-testid="upgrade-row" style=OFFER_ROW>{row_text(m)}</div> })
        .collect_view();
    view! {
        <div data-testid=format!("upgrade-offer-{rung}") data-upgrades=n.to_string() style=OFFER_BOX>
            <div style="display: flex; align-items: center; gap: 10px;">
                <span style=OFFER_TITLE>{title}</span>
                <div style="flex: 1 1 0%;"></div>
                {action}
            </div>
            {rows}
        </div>
    }
    .into_any()
}

/// One row for each scripture text with a newer release (tC4 `TextOffers`, #258).
fn text_offers(
    actions: &Actions,
    offers: &[TextOffer],
    installing: &Option<Installing>,
) -> impl IntoView + use<> {
    let any = installing.is_some();
    let current = offers.is_empty().then(|| {
        view! { <span data-testid="upgrade-texts-current" style=CURRENT>{t(keys::upgrade::TEXTS_CURRENT, &[])}</span> }
    });
    let rows = offers
        .iter()
        .map(|offer| {
            let repo = offer.change.repo.clone();
            let kind = match offer.kind {
                TextKind::Original => ("original", keys::upgrade::text::ORIGINAL),
                TextKind::Gateway => ("gateway", keys::upgrade::text::GATEWAY),
            };
            let busy = *installing == Some(Installing::Text(repo.clone()));
            let (actions, which) = (actions.clone(), repo.clone());
            view! {
                <div data-testid=format!("upgrade-text-{repo}") data-kind=kind.0 style="display: flex; align-items: center; gap: 10px;">
                    <span style="font-size: var(--fs-caption-lg); color: var(--text-secondary);">{t(kind.1, &[])}</span>
                    <span style=OFFER_ROW>{row_text(&offer.change)}</span>
                    <div style="flex: 1 1 0%;"></div>
                    <Button
                        size=Size::Sm
                        disabled=any
                        attrs=Attrs::new().with("data-testid", format!("upgrade-text-apply-{repo}"))
                        on_click=Callback::new(move |_| actions.upgrade_text(which.clone()))
                    >
                        {if busy { t(keys::upgrade::INSTALLING, &[]) } else { t(keys::upgrade::UPGRADE_TEXT, &[]) }}
                    </Button>
                </div>
            }
        })
        .collect_view();
    view! {
        <div data-testid="upgrade-texts" style=OFFER_BOX>
            <span style=OFFER_TITLE>{t(keys::upgrade::TEXTS, &[])}</span>
            {current}
            {rows}
        </div>
    }
}

/// Step 1 (tC4 `LanguageStep`).
fn language_step(actions: &Actions, gateways: Vec<SourceGateway>) -> impl IntoView + use<> {
    let cards = gateways
        .into_iter()
        .map(|g| package_card(actions, g))
        .collect::<Vec<_>>();
    view! {
        <div style="padding-bottom: 18px;">
            <Overline tag="span" style=crate::css! { "display": "block", "margin-bottom": 8 }>
                {t(keys::sources::CHOOSE_GATEWAY, &[])}
            </Overline>
            <div style="display: flex; flex-direction: column; gap: 8px;">{cards}</div>
        </div>
    }
}

/// Computer-wide list of downloaded source packages, with Update and Remove (#1121).
/// Rendered below `language_step` so gateway option cards keep their order and focus path.
fn downloaded_packages_section(
    actions: &Actions,
    src: &ArcRwSignal<SourcesForm>,
    pane_dl: &ArcRwSignal<PaneDl>,
    fix_fetch_busy: &ArcRwSignal<bool>,
) -> impl IntoView + use<> {
    let (actions, src, pane_dl, fix_fetch_busy) = (
        actions.clone(),
        src.clone(),
        pane_dl.clone(),
        fix_fetch_busy.clone(),
    );
    let notice = {
        let src = src.clone();
        move || {
            src.with(|src| src.downloaded.notice.clone()).map(|notice| match notice {
                PackageNotice::Error(reason) => view! {
                    <Callout
                        tone=CalloutTone::Warn
                        attrs=Attrs::from([("role", "alert"), ("data-testid", "downloaded-packages-error")])
                        style=crate::css! { "overflow-wrap": "anywhere" }
                    >
                        {reason}
                    </Callout>
                }
                .into_any(),
                PackageNotice::Removed { repo, version } => view! {
                    <Callout
                        tone=CalloutTone::Info
                        attrs=Attrs::from([("data-testid", "downloaded-packages-notice")])
                    >
                        {t(keys::sources::PACKAGE_REMOVED, &[("repo", &repo), ("version", &version)])}
                    </Callout>
                }
                .into_any(),
                PackageNotice::Updated { repo } => view! {
                    <Callout
                        tone=CalloutTone::Info
                        attrs=Attrs::from([("data-testid", "downloaded-packages-notice")])
                    >
                        {t(keys::sources::PACKAGE_UPDATED, &[("repo", &repo)])}
                    </Callout>
                }
                .into_any(),
                PackageNotice::AlreadyLatest { repo } => view! {
                    <Callout
                        tone=CalloutTone::Info
                        attrs=Attrs::from([("data-testid", "downloaded-packages-notice")])
                    >
                        {t(keys::sources::PACKAGE_ALREADY_LATEST, &[("repo", &repo)])}
                    </Callout>
                }
                .into_any(),
            })
        }
    };
    let rows = {
        let (actions, src, pane_dl, fix_fetch_busy) = (
            actions.clone(),
            src.clone(),
            pane_dl.clone(),
            fix_fetch_busy.clone(),
        );
        move || {
            let (loaded, list, action, dl_busy) = src.with(|src| {
                (
                    src.downloaded.loaded,
                    src.downloaded.list.clone(),
                    src.downloaded.action.clone(),
                    src.downloading(),
                )
            });
            let other_busy = dl_busy || pane_dl.with(PaneDl::is_active) || fix_fetch_busy.get();
            if !loaded {
                return ().into_any();
            }
            if list.is_empty() {
                return view! {
                    <p data-testid="downloaded-packages-empty" style="font-size: var(--fs-caption-lg); color: var(--text-tertiary); margin: 0px;">
                        {t(keys::sources::DOWNLOADED_EMPTY, &[])}
                    </p>
                }
                .into_any();
            }
            let any_pkg_busy = !matches!(action, PackageAction::Idle);
            let items = list
                .into_iter()
                .map(|pkg| downloaded_package_row(&actions, pkg, &action, any_pkg_busy, other_busy))
                .collect_view();
            view! { <div style="display: flex; flex-direction: column; gap: 6px;">{items}</div> }
                .into_any()
        }
    };
    view! {
        <div data-testid="downloaded-packages" style="display: flex; flex-direction: column; gap: 8px; padding-bottom: 18px;">
            <Overline tag="span" style=crate::css! { "display": "block" }>
                {t(keys::sources::DOWNLOADED_TITLE, &[])}
            </Overline>
            {notice}
            {rows}
        </div>
    }
}

fn downloaded_package_row(
    actions: &Actions,
    pkg: DownloadedPackage,
    action: &PackageAction,
    any_pkg_busy: bool,
    other_busy: bool,
) -> AnyView {
    let key = pkg.id.key();
    let is_removing =
        matches!(action, PackageAction::Removing { package, .. } if *package == pkg.id);
    let is_starting_update =
        matches!(action, PackageAction::StartingUpdate { package, .. } if *package == pkg.id);
    let is_updating =
        matches!(action, PackageAction::Updating { package, .. } if *package == pkg.id);
    let update_disabled = any_pkg_busy || other_busy;
    let update_control = if is_updating {
        let cancel = actions.clone();
        view! {
            <span style=OFFER_ROW>{t(keys::sources::PACKAGE_UPDATING, &[])}</span>
            <Button
                size=Size::Sm
                variant=ButtonVariant::Secondary
                attrs=Attrs::from([("data-testid", "pkg-update-cancel")])
                on_click=Callback::new(move |_| cancel.cancel_package_update())
            >
                {t(keys::wizard::CANCEL, &[])}
            </Button>
        }
        .into_any()
    } else {
        let (update, pkg_for_update) = (actions.clone(), pkg.clone());
        let label = if is_starting_update {
            t(keys::sources::PACKAGE_UPDATING, &[])
        } else {
            t(keys::sources::PACKAGE_UPDATE, &[])
        };
        view! {
            <Button
                size=Size::Sm
                variant=ButtonVariant::Secondary
                disabled=update_disabled
                attrs=Attrs::new().with("data-testid", format!("pkg-update-{key}"))
                on_click=Callback::new(move |_| update.update_package(pkg_for_update.clone()))
            >
                {label}
            </Button>
        }
        .into_any()
    };
    let (remove, pkg_for_remove) = (actions.clone(), pkg.clone());
    let remove_label = if is_removing {
        t(keys::sources::PACKAGE_REMOVING, &[])
    } else {
        t(keys::sources::PACKAGE_REMOVE, &[])
    };
    let testid = format!("downloaded-pkg-{key}");
    let repo = pkg.id.repo;
    let owner = pkg.id.owner;
    let version = pkg.version;
    let data_repo = repo.clone();
    let data_owner = owner.clone();
    let data_version = version.clone();
    view! {
        <div
            data-testid=testid
            data-repo=data_repo
            data-owner=data_owner
            data-version=data_version
            style=OFFER_BOX
        >
            <div style="display: flex; align-items: center; gap: 10px;">
                <div style="display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1 1 0%;">
                    <div style="display: flex; align-items: baseline; gap: 6px; flex-wrap: wrap;">
                        <span dir=dir_attr(pkg.direction) style="font-weight: var(--fw-heavy); font-size: var(--fs-ui-sm); color: var(--uw-ocean);">
                            {pkg.language}
                        </span>
                        <span style=OFFER_ROW>{repo}</span>
                    </div>
                    <span style=OFFER_ROW>
                        {owner}" · "{version}
                    </span>
                </div>
                <div style="display: flex; align-items: center; gap: 6px; flex: none;">
                    {update_control}
                    <Button
                        size=Size::Sm
                        variant=ButtonVariant::Ghost
                        disabled=any_pkg_busy || other_busy
                        attrs=Attrs::new().with("data-testid", format!("pkg-remove-{key}"))
                        on_click=Callback::new(move |_| remove.remove_package(pkg_for_remove.clone()))
                    >
                        {remove_label}
                    </Button>
                </div>
            </div>
        </div>
    }
    .into_any()
}

fn package_card(actions: &Actions, g: SourceGateway) -> AnyView {
    let SourceGateway {
        package,
        installed,
        downloaded,
    } = g;
    let (dir, autonym) = (dir_attr(package.direction), package.autonym.clone());
    let seen = t(
        keys::sources::SUITE_SEEN,
        &[
            ("tn", &package.seen.tn),
            ("tw", &package.seen.tw),
            ("ta", &package.seen.ta),
        ],
    );
    let owner = package.gateway.owner.clone();
    let attrs = Attrs::new()
        .with(
            "data-testid",
            format!("source-gateway-{}", package.gateway.key()),
        )
        .with("data-downloaded", if downloaded { "1" } else { "0" });
    let trailing = (downloaded || installed > 0).then(|| {
        crate::ds::Content::from(move || {
            let count = (installed > 0).then(|| {
                view! {
                    <span style="font-size: var(--fs-label); letter-spacing: var(--track-11); font-weight: var(--fw-heavy); color: var(--tc-valid-strong); white-space: nowrap;">
                        {t(keys::sources::N_INSTALLED, &[("n", &installed)])}
                    </span>
                }
            });
            let badge = downloaded.then(|| {
                view! {
                    <Badge tone=BadgeTone::AccentSoft size=BadgeSize::Sm>
                        {t(keys::sources::DOWNLOADED, &[])}
                    </Badge>
                }
            });
            view! {
                <span style="display: inline-flex; align-items: center; gap: 6px; white-space: nowrap;">
                    {count}
                    {badge}
                </span>
            }
        })
    });
    let pick = {
        let (actions, package) = (actions.clone(), package.clone());
        Callback::new(move |_: web_sys::Event| actions.pick_gateway(package.clone()))
    };
    let title = move || view! { <span dir=dir>{autonym.clone()}</span> };
    let description = move || view! { <span style="font-family: var(--font-mono);">{owner.clone()}" · "{seen.clone()}</span> };
    match trailing {
        Some(trailing) => view! {
            <OptionCard on_click=pick title=title meta=package.name.clone() description=description trailing=trailing attrs=attrs />
        }
        .into_any(),
        None => view! {
            <OptionCard on_click=pick title=title meta=package.name.clone() description=description attrs=attrs />
        }
        .into_any(),
    }
}

/// The books in canonical order with their chapters and testament (tC4's `ALL_CODES` options).
/// A book in `held` is greyed out and badged, as Add a book shows the books the project has.
pub(super) fn book_options(held: &[BookId]) -> Vec<SelectOption> {
    BookId::ALL
        .iter()
        .enumerate()
        .map(|(i, book)| {
            let already = held.contains(book);
            SelectOption {
                value: book.code().to_owned(),
                label: book_name(*book),
                code: Some(book.code().to_owned()),
                meta: Some(t(
                    keys::add_book::CHAPTERS_SHORT,
                    &[("n", &chapters(*book))],
                )),
                group: Some(t(
                    if i >= 39 {
                        keys::add_book::NT
                    } else {
                        keys::add_book::OT
                    },
                    &[],
                )),
                badge: already.then(|| t(keys::add_book::IN_THIS_BIBLE, &[])),
                disabled: already,
            }
        })
        .collect()
}

/// Step 2 (tC4 `GatewayStep`).
fn gateway_step(
    actions: &Actions,
    src: &ArcRwSignal<SourcesForm>,
    project: &ArcRwSignal<Option<CurrentProject>>,
    g: GatewayPackage,
) -> impl IntoView + use<> {
    // Read as the packages change: after "Use for checking" this step stays open, and must
    // stop offering the language that is now in use (#855).
    let in_use = {
        let (src, project, g) = (src.clone(), project.clone(), g.clone());
        move || {
            let here = project.with(|p| p.as_ref().map(|p| p.at.clone()));
            src.with(|src| {
                (
                    src.is_current(here.as_ref(), &g),
                    src.is_checkable(here.as_ref(), &g),
                )
            })
        }
    };
    let change = actions.clone();
    let check_in = {
        let (in_use, actions, g) = (in_use.clone(), actions.clone(), g.clone());
        move || {
            let (is_current, is_checkable) = in_use();
            (is_checkable && !is_current).then(|| {
                let (actions, package, autonym) = (actions.clone(), g.clone(), g.autonym.clone());
                view! {
                    <Callout
                        tone=CalloutTone::Info
                        style=crate::css! {
                            "display": "flex", "align-items": "center", "gap": 10,
                            "background": "var(--surface-accent-soft)", "border-color": "rgba(49,173,227,.35)",
                            "color": "var(--uw-ocean)",
                        }
                    >
                        <span style="flex: 1 1 0%;">{t(keys::sources::CHECK_IN_PROMPT, &[("lang", &autonym)])}</span>
                        <Button
                            size=Size::Sm
                            attrs=Attrs::from([("data-testid", "use-for-checking")])
                            style=crate::css! { "flex": "none" }
                            on_click=Callback::new(move |_| actions.ask_gateway_change(package.clone()))
                        >
                            {t(keys::sources::CHECK_IN, &[])}
                        </Button>
                    </Callout>
                }
            })
        }
    };
    let already = {
        let autonym = g.autonym.clone();
        move || {
            in_use().0.then(|| {
                view! {
                    <p data-testid="already-checking-in" style="font-size: var(--fs-caption); letter-spacing: var(--track-12); color: var(--tc-valid-strong); font-weight: var(--fw-bold); margin: 0px;">
                        {t(keys::sources::ALREADY_CHECKING_IN, &[("lang", &autonym)])}
                    </p>
                }
            })
        }
    };
    let book = {
        let src = src.clone();
        Signal::derive(move || Some(src.with(|src| src.book.code().to_owned())))
    };
    let on_book = {
        let actions = actions.clone();
        Callback::new(move |code: String| {
            if let Ok(book) = code.parse::<BookId>() {
                actions.set_source_book(book);
            }
        })
    };
    let contents = {
        let (actions, src, g) = (actions.clone(), src.clone(), g.clone());
        move || package_contents(&actions, &src, &g)
    };
    view! {
        <Callout tone=CalloutTone::Info style=crate::css! { "display": "flex", "align-items": "center", "gap": 8 }>
            <span style="font-weight: var(--fw-heavy); color: var(--uw-ocean);">{g.autonym.clone()}" · "{g.gateway.owner.clone()}</span>
            <div style="flex: 1 1 0%;"></div>
            <Button
                variant=ButtonVariant::Ghost
                style=crate::css! { "font-size": "var(--fs-caption)", "letter-spacing": "var(--track-12)" }
                on_click=Callback::new(move |_| change.change_gateway())
            >
                {t(keys::sources::CHANGE_LANGUAGE, &[])}
            </Button>
        </Callout>
        {check_in}
        {already}
        <Select
            id="src-book"
            label=Signal::derive(|| t(keys::sources::BOOK, &[]))
            value=book
            on_change=on_book
            search_placeholder=Signal::derive(|| t(keys::add_book::FIND_BOOK, &[]))
            no_matches_label=Signal::derive(|| t(keys::add_book::NO_MATCHES, &[]))
            clear_label=Signal::derive(|| t(keys::common::CLEAR, &[]))
            options=book_options(&[])
        />
        <div style="padding-bottom: 14px;">
            <Overline tag="span" style=crate::css! { "display": "block", "margin-bottom": 8 }>
                {t(keys::sources::PACKAGE_CONTENTS, &[])}
            </Overline>
            {contents}
        </div>
    }
}

fn package_contents(
    actions: &Actions,
    src: &ArcRwSignal<SourcesForm>,
    g: &GatewayPackage,
) -> AnyView {
    let caption = "font-size: var(--fs-caption-lg); margin: 0px; line-height: var(--lh-body);";
    let (loading, error, rows, book) =
        src.with(|src| (src.loading, src.error.clone(), src.rows.clone(), src.book));
    if loading {
        return view! {
            <p style="font-size: var(--fs-caption-lg); color: var(--text-tertiary); margin: 0px;">
                {t(keys::sources::LOADING_CATALOG, &[])}
            </p>
        }
        .into_any();
    }
    if let Some(error) = error {
        return view! {
            <p data-testid="sources-error" style=format!("{caption} color: var(--tc-invalid);")>{error}</p>
        }
        .into_any();
    }
    let none = rows.is_empty().then(|| {
        view! {
            <p style=format!("{caption} color: var(--text-tertiary);")>
                {t(keys::sources::NONE_FOR_BOOK, &[("book", &book_name(book)), ("lang", &g.autonym)])}
            </p>
        }
    });
    let cards = rows
        .into_iter()
        .map(|row| package_row(actions, src, row))
        .collect::<Vec<_>>();
    view! {
        <div style="display: flex; flex-direction: column; gap: 7px;">
            {none}
            {cards}
        </div>
    }
    .into_any()
}

/// One row (tC4 `PackageRow`): a fixed row is always included; another is a choice. The rows
/// are drawn again at each change of the form.
fn package_row(actions: &Actions, src: &ArcRwSignal<SourcesForm>, row: PackageRow) -> AnyView {
    let fixed = row.role.fixed();
    let on = src.with_untracked(|src| src.on(&row));
    let style = if fixed {
        crate::css! { "cursor": "default" }
    } else if on {
        crate::ds::Css::new()
    } else {
        crate::css! { "opacity": 0.72 }
    };
    let on_click = (!fixed).then(|| {
        let (actions, row) = (actions.clone(), row.clone());
        Callback::new(move |_: web_sys::Event| actions.toggle_source_row(&row))
    });
    let trailing = fixed.then(|| {
        crate::ds::Content::from(|| {
            let label = t(keys::sources::ALWAYS_INCLUDED, &[]);
            view! {
                <Badge tone=BadgeTone::Neutral attrs=Attrs::new().with("title", label.clone())>{label}</Badge>
            }
        })
    });
    let (title, meta, description) = (
        t(role_name(row.role), &[]),
        row.repo.clone(),
        row.desc.clone(),
    );
    match (on_click, trailing) {
        (Some(on_click), _) => view! {
            <OptionCard selected=on title=title meta=meta description=description on_click=on_click style=style />
        }
        .into_any(),
        (None, Some(trailing)) => view! {
            <OptionCard selected=on title=title meta=meta description=description trailing=trailing style=style />
        }
        .into_any(),
        (None, None) => view! {
            <OptionCard selected=on title=title meta=meta description=description style=style />
        }
        .into_any(),
    }
}

/// tC4's `SourcesFooter`, with Cancel while a download runs. The line is the download's own:
/// it names the book and language that were downloaded, whatever the dialog shows now.
#[derive(Clone, PartialEq, Eq)]
struct PaneFooterStatus {
    line: String,
    can_cancel: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FooterCancel {
    Download,
    Pane,
    PackageUpdate,
}

fn footer(
    actions: &Actions,
    src: &ArcRwSignal<SourcesForm>,
    pane_dl: &ArcRwSignal<PaneDl>,
    fix_fetch_busy: &ArcRwSignal<bool>,
    project: &ArcRwSignal<Option<CurrentProject>>,
) -> impl IntoView + use<> {
    let state = {
        let (src, pane_dl, fix_fetch_busy, project) = (
            src.clone(),
            pane_dl.clone(),
            fix_fetch_busy.clone(),
            project.clone(),
        );
        // Project away byte counts (`received`/`size`) so streaming progress updates never
        // rebuild the footer Cancel button while the person clicks it.
        Memo::new(move |_| {
            let here = project.with(|p| p.as_ref().map(|p| p.at.clone()));
            let pane_status = pane_dl.with(|dl| {
                dl.is_active().then(|| {
                    let line = match dl {
                        PaneDl::Running {
                            repo: Some(repo), ..
                        } => t(keys::sources::PROGRESS, &[("repo", repo)]),
                        PaneDl::Starting { what, .. }
                        | PaneDl::Running {
                            what, repo: None, ..
                        } => t(keys::source::DOWNLOADING_NAMED, &[("name", &what.label)]),
                        _ => String::new(),
                    };
                    PaneFooterStatus {
                        line,
                        can_cancel: dl.cancellable_job().is_some(),
                    }
                })
            });
            let pane_active = pane_status.is_some();
            let fix_busy = fix_fetch_busy.get();
            src.with(|src| {
                let pkg_action = src.downloaded.action.clone();
                let pkg_busy = matches!(
                    pkg_action,
                    PackageAction::StartingUpdate { .. } | PackageAction::Updating { .. }
                );
                (
                    src.dl().clone(),
                    pane_status,
                    pkg_action,
                    !pane_active && !fix_busy && !pkg_busy && src.can_download(here.as_ref()),
                )
            })
        })
    };
    let line = |testid: &'static str, style: &'static str, text: String| {
        view! { <span data-testid=testid style=style>{text}</span> }.into_any()
    };
    const DONE: &str = "font-size: var(--fs-caption-lg); letter-spacing: var(--track-12-5); font-weight: var(--fw-heavy); color: var(--tc-valid-strong);";
    const PROGRESS: &str = "font-size: var(--fs-caption-lg); letter-spacing: var(--track-12-5); font-weight: var(--fw-bold); color: var(--text-secondary);";
    let status = move || match state.get() {
        (
            Dl::Running {
                repo: Some(repo), ..
            },
            _,
            _,
            _,
        ) => Some(line(
            "sources-progress",
            PROGRESS,
            t(keys::sources::PROGRESS, &[("repo", &repo)]),
        )),
        (Dl::Starting { .. } | Dl::Running { repo: None, .. }, _, _, _) => Some(line(
            "sources-progress",
            PROGRESS,
            t(keys::sources::DOWNLOADING, &[]),
        )),
        (_, Some(pane), _, _) => Some(line("sources-progress", PROGRESS, pane.line)),
        (
            _,
            None,
            PackageAction::StartingUpdate { package, .. } | PackageAction::Updating { package, .. },
            _,
        ) => Some(line(
            "sources-progress",
            PROGRESS,
            t(keys::sources::PROGRESS, &[("repo", &package.repo)]),
        )),
        (Dl::Finished { what, outcome }, None, _, _) => Some(line(
            "sources-done",
            DONE,
            t(
                match outcome {
                    Downloaded::Fetched => keys::sources::READY,
                    Downloaded::AlreadyHere => keys::sources::ALREADY_HERE,
                },
                &[
                    ("book", &book_name(what.book)),
                    ("lang", &what.gateway.autonym),
                ],
            ),
        )),
        (Dl::Idle | Dl::Unanswered { .. }, None, _, _) => None,
    };
    let (close, download, cancel) = (actions.clone(), actions.clone(), actions.clone());
    let cancel_target = move || {
        let (src_dl, pane_status, pkg_action, _) = state.get();
        if matches!(src_dl, Dl::Running { .. }) {
            Some(FooterCancel::Download)
        } else if pane_status.is_some_and(|pane| pane.can_cancel) {
            Some(FooterCancel::Pane)
        } else if matches!(pkg_action, PackageAction::Updating { .. }) {
            Some(FooterCancel::PackageUpdate)
        } else {
            None
        }
    };
    let can = move || state.get().3;
    view! {
        {status}
        <div style="flex: 1 1 0%;"></div>
        {move || cancel_target().map(|target| {
            let cancel = cancel.clone();
            view! {
                <Button
                    variant=ButtonVariant::Secondary
                    attrs=Attrs::from([("data-testid", "sources-cancel")])
                    on_click=Callback::new(move |_| match target {
                        FooterCancel::Pane => cancel.cancel_pane_download(),
                        FooterCancel::Download => cancel.cancel_download(),
                        FooterCancel::PackageUpdate => cancel.cancel_package_update(),
                    })
                >
                    {t(keys::wizard::CANCEL, &[])}
                </Button>
            }
        })}
        <Button variant=ButtonVariant::Secondary on_click=Callback::new(move |_| close.close_modal())>
            {t(keys::common::CLOSE, &[])}
        </Button>
        {move || can().then(|| {
            let download = download.clone();
            view! {
                <Button attrs=Attrs::from([("data-testid", "sources-download")]) on_click=Callback::new(move |_| download.download_package())>
                    {t(keys::sources::DOWNLOAD, &[])}
                </Button>
            }
        })}
    }
}
