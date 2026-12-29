//! The actions of New Bible, New Open Bible Stories, Add a book and Project settings' Save
//! (unit C6; tC4 `createBible`, `createObs`, `addBooks`, `abAddUsfmFiles`, `addUsfmBooks`,
//! `saveSettings`).
//!
//! Each confirming button is disabled while its request is in flight, and a press sends the id
//! of its attempt: a press after a reply that never came sends the same id, so the server answers
//! from its reply cache and nothing is made twice (APP-DESIGN A-27). The forms hold that rule
//! (`press`, `answered`, `lost`); these actions only carry it out.

use leptos::prelude::*;
use tc_api::ApiError;
use tc_api::Refusal;
use tc_api::create::{
    AddBlankBooks, AddUsfmBooks, Bible, GuessUsfm, MarkdownFile, Obs, ReadBurrito, ReviewMarkdown,
    ReviewUsfm, UsfmFile, UsfmOutcome,
};
use tc_api::refusal::{CreateRefusal, Message};
use tc_api::resources::{DownloadGateway, Gateways};
use tc_api::upload::UploadFlow;
use tc_core::BookId;
use wasm_bindgen_futures::spawn_local;

use super::app_ctx::{Actions, Dialog, NetEnd, OpenTarget};
use super::js;
use crate::app::client::CallError;
use crate::app::forms::{
    AddBookForm, AddBookStep, MdState, NewKind, NewStart, UsfmState, problem_words,
};
use crate::app::internet::Pending;
use crate::app::jobs::JobEnd;
use crate::app::uploads::{Opening, Slot};
use crate::i18n::{keys, t};

/// What a refusal says: its sentence, with the diagnosis after it where it has one. A create
/// that failed for its own reason says that reason alone, as tC4 does.
fn words(refusal: &Refusal) -> String {
    if let Refusal::Create(CreateRefusal::Failed { reason }) = refusal {
        return reason.clone();
    }
    let sentence = crate::i18n::refusal_text(refusal);
    match refusal.detail() {
        Some(detail) => format!("{sentence} {detail}"),
        None => sentence,
    }
}

/// What the person reads of an error that came back: an answer's words, or why none came.
enum Said {
    /// The server answered: the attempt is over.
    Answered(String),
    /// No answer: the attempt may have been carried out.
    Lost(String),
}

fn said(error: CallError) -> Said {
    match error {
        CallError::Api(ApiError::Refused(refusal)) => Said::Answered(words(&refusal)),
        CallError::Api(other) => Said::Answered(other.to_string()),
        other => Said::Lost(other.to_string()),
    }
}

fn burrito_rows_words(rows: &[tc_api::create::UsfmRow]) -> String {
    let added = rows
        .iter()
        .filter_map(|row| match row.outcome {
            UsfmOutcome::Added { book } => Some(crate::i18n::book_name(book)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut words = Vec::new();
    if !added.is_empty() {
        words.push(t(
            keys::add_book::BURRITO_SOME_ADDED,
            &[("books", &added.join(", "))],
        ));
    }
    words.extend(rows.iter().filter_map(|row| match &row.outcome {
        UsfmOutcome::Added { .. } => None,
        UsfmOutcome::Refused(problem) => Some(problem_words(problem, &row.name)),
        UsfmOutcome::NotAdded { reason } => Some(reason.clone()),
    }));
    words.join(" ")
}

fn burrito_problem(error: CallError) -> String {
    match error {
        CallError::Api(ApiError::Refused(Refusal::Create(CreateRefusal::BurritoForReceive))) => {
            t(keys::add_book::BURRITO_RECEIVE, &[])
        }
        CallError::Api(ApiError::Refused(Refusal::Create(CreateRefusal::BurritoTc4))) => {
            t(keys::add_book::BURRITO_TC4, &[])
        }
        CallError::Api(ApiError::Refused(Refusal::Create(CreateRefusal::BurritoFlavor {
            flavor,
        }))) => t(keys::add_book::BURRITO_FLAVOR, &[("flavor", &flavor)]),
        CallError::Api(ApiError::Refused(Refusal::Create(CreateRefusal::BurritoUnusable {
            reason,
        }))) => reason,
        error => unreadable(error),
    }
}

impl Actions {
    /// New Bible's Create (tC4 `createBible`).
    pub fn create_bible(&self) {
        self.create_project(NewKind::Bible);
    }

    /// New Open Bible Stories' Create (tC4 `createObs`).
    pub fn create_obs(&self) {
        self.create_project(NewKind::Stories);
    }

    fn create_project(&self, kind: NewKind) {
        let check = self.s().np_slot().try_update(|np| {
            let np = np.as_mut()?;
            if np.busy {
                return None;
            }
            if let Err(problem) = np.details().folder() {
                return Some(Err(problem));
            }
            if np.needs_gateway_download() {
                let _ = np.begin_gateway_ask();
                return Some(Ok(true));
            }
            Some(Ok(false))
        });
        match check.flatten() {
            None => {}
            Some(Err(problem)) => {
                let error = words(&Refusal::Create(problem));
                self.s().np_slot().try_update(|np| {
                    if let Some(np) = np {
                        np.error = Some(error);
                    }
                });
            }
            Some(Ok(true)) => self.internet_task(Pending::CreateProject),
            Some(Ok(false)) => self.send_create_project(kind, false),
        }
    }

    pub(super) fn create_project_internet_dropped(&self) {
        self.s().np_slot().try_update(|np| {
            if let Some(np) = np {
                np.gateway_ask_dropped();
            }
        });
    }

    pub(super) fn create_project_after_internet(&self) {
        let started = self
            .s()
            .np_slot()
            .try_update(|np| {
                let np = np.as_mut()?;
                np.begin_gateway_download();
                Some((np.kind, np.gateway.clone()))
            })
            .flatten();
        let Some((kind, gateway)) = started else {
            return;
        };
        let flow = self.np_flow_current();
        let api_kind = match kind {
            NewKind::Bible => tc_api::home::ProjectKind::Bible,
            NewKind::Stories => tc_api::home::ProjectKind::Stories,
        };
        let this = self.clone();
        spawn_local(async move {
            let request = DownloadGateway {
                request: js::random_request_id(),
                gateway: gateway.clone(),
                kind: api_kind,
            };
            let job = match this.run_net(Pending::CreateProject, &request).await {
                NetEnd::Ok(job) => job,
                NetEnd::Asked => {
                    if this.np_flow_is_current(flow) {
                        this.s().np_slot().try_update(|np| {
                            if let Some(np) = np {
                                np.reask_gateway_internet();
                            }
                        });
                    }
                    return;
                }
                NetEnd::Dropped => {
                    if this.np_flow_is_current(flow) {
                        this.create_project_internet_dropped();
                    }
                    return;
                }
                NetEnd::Failed(error) => {
                    if this.np_flow_is_current(flow) {
                        let msg = super::sources::said(&error);
                        this.s().np_slot().try_update(|np| {
                            if let Some(np) = np {
                                np.gateway_download_failed(msg);
                            }
                        });
                    }
                    return;
                }
                NetEnd::Transport(error) => {
                    if this.np_flow_is_current(flow) {
                        this.s().np_slot().try_update(|np| {
                            if let Some(np) = np {
                                np.gateway_download_failed(error.to_string());
                            }
                        });
                    }
                    return;
                }
            };
            if this.np_flow_is_current(flow) {
                this.s().np_slot().try_update(|np| {
                    if let Some(np) = np {
                        np.gateway_download_started(job);
                    }
                });
            }
            let ended = this
                .follow::<DownloadGateway>(
                    job,
                    |progress| {
                        if let tc_api::jobs::Phase::Install { repo } = &progress.phase
                            && this.np_flow_is_current(flow)
                        {
                            this.s().np_slot().try_update(|np| {
                                if let Some(np) = np {
                                    np.gateway_download_progress(job, repo.clone());
                                }
                            });
                        }
                    },
                    || this.np_flow_is_current(flow),
                )
                .await;
            if let Ok(view) = this
                .runtime()
                .api()
                .call(&Gateways {
                    kind: Some(api_kind),
                })
                .await
                && this.np_flow_is_current(flow)
            {
                this.s().np_slot().try_update(|np| {
                    if let Some(np) = np {
                        np.set_gateways(view.gateways);
                    }
                });
            }
            if !this.np_flow_is_current(flow) {
                return;
            }
            match ended {
                JobEnd::Done(_) => {
                    // If the user clicked Cancel right as the last repo finished, honor Cancel
                    // instead of silently creating the project anyway (#1120).
                    let cancelled = this
                        .s()
                        .np_slot()
                        .try_update(|np| {
                            let np = np.as_mut()?;
                            if np.is_gateway_cancelling() {
                                np.gateway_download_cancelled();
                                Some(true)
                            } else {
                                Some(false)
                            }
                        })
                        .flatten()
                        .unwrap_or(false);
                    if !cancelled {
                        this.send_create_project(kind, true);
                    }
                }
                JobEnd::Cancelled => {
                    this.s().np_slot().try_update(|np| {
                        if let Some(np) = np {
                            np.gateway_download_cancelled();
                        }
                    });
                }
                JobEnd::Lost | JobEnd::Left => {
                    this.s().np_slot().try_update(|np| {
                        if let Some(np) = np {
                            np.gateway_ask_dropped();
                        }
                    });
                }
                JobEnd::Failed(error) => {
                    if let Some(error) = this.net_refusal(Pending::CreateProject, error) {
                        let msg = super::sources::said(&error);
                        this.s().np_slot().try_update(|np| {
                            if let Some(np) = np {
                                np.gateway_download_failed(msg);
                            }
                        });
                    } else {
                        this.s().np_slot().try_update(|np| {
                            if let Some(np) = np {
                                np.reask_gateway_internet();
                            }
                        });
                    }
                }
            }
        });
    }

    /// Cancels an active gateway download inside New Bible / New OBS (#1120).
    pub fn cancel_create_download(&self) {
        let job = self
            .s()
            .np_slot()
            .try_update(|np| np.as_mut()?.cancel_gateway_download())
            .flatten();
        let Some(job) = job else {
            return;
        };
        let this = self.clone();
        spawn_local(async move {
            let cancel = tc_api::jobs::Cancel {
                request: js::random_request_id(),
                job,
            };
            if this.runtime().api().call(&cancel).await.is_err() {
                this.s().np_slot().try_update(|np| {
                    if let Some(np) = np {
                        np.cancel_gateway_not_sent();
                    }
                });
            }
        });
    }

    fn send_create_project(&self, kind: NewKind, after_download: bool) {
        let pressed = self
            .s()
            .np_slot()
            .try_update(|np| {
                let np = np.as_mut()?;
                let versification = np.versification.clone();
                let (files, md_files, burrito) =
                    (np.usfm.sent(), np.markdown.sent(), np.burrito_create());
                let books = match np.burrito_found() {
                    Some(found) => found.books.clone(),
                    None => np.file_books(),
                };
                let start = if after_download {
                    np.begin_create_after_download(js::random_request_id)
                } else {
                    let gateway = np.chosen_gateway_for_create();
                    np.press(js::random_request_id)?
                        .map(|(request, details)| (request, details, gateway))
                };
                Some(start.map(|(request, details, gateway)| {
                    (
                        request,
                        details,
                        versification,
                        files,
                        md_files,
                        burrito,
                        books,
                        gateway,
                    )
                }))
            })
            .flatten();
        let (request, details, versification, files, md_files, burrito, books, gateway) =
            match pressed {
                None => return,
                Some(Err(problem)) => {
                    let error = words(&Refusal::Create(problem));
                    self.s().np_slot().try_update(|np| {
                        if let Some(np) = np {
                            np.error = Some(error);
                        }
                    });
                    return;
                }
                Some(Ok(pressed)) => pressed,
            };
        // A project from USFM files, Markdown files, or a Burrito sends its files: the server
        // deletes them once it is made.
        let taken = (!files.is_empty() || !md_files.is_empty() || burrito.is_some())
            .then(|| self.uploads_taken());
        let this = self.clone();
        spawn_local(async move {
            let name = details.name.trim().to_owned();
            let api = this.runtime().api();
            let made = match kind {
                NewKind::Bible => {
                    api.call(&Bible {
                        request,
                        details,
                        versification,
                        files,
                        burrito,
                        gateway,
                    })
                    .await
                }
                NewKind::Stories => {
                    api.call(&Obs {
                        request,
                        details,
                        files: md_files,
                        gateway,
                    })
                    .await
                }
            };
            if let Some(taken) = &taken {
                match &made {
                    Ok(_) => this.uploads_finished(taken),
                    Err(_) => this.uploads_given_back(taken),
                }
            }
            match made {
                Ok(created) => {
                    let open = this.s().np_slot().with_untracked(|np| {
                        np.as_ref().is_some_and(|np| np.awaits(kind, request))
                    });
                    this.refresh_projects();
                    if open && kind == NewKind::Bible {
                        // "You'll add books next" (tC4): Add a book opens for the new project,
                        // which holds the books of its files.
                        let form = AddBookForm::of_new(created.project, name, books);
                        this.s().layers.dialog.try_set(Some(Dialog::AddBook(form)));
                    } else if open {
                        this.close_modal();
                    }
                }
                Err(error) => {
                    this.s().np_slot().try_update(|np| {
                        let Some(np) = np.as_mut().filter(|np| np.awaits(kind, request)) else {
                            return;
                        };
                        match said(error) {
                            Said::Answered(error) => np.answered(Some(error)),
                            Said::Lost(error) => np.lost(error),
                        }
                    });
                }
            }
        });
    }

    /// A card of New Bible's first step (J9c).
    pub fn np_choose_start(&self, start: NewStart) {
        self.patch_np(|np| np.choose_start(start));
    }

    /// Back from the files or the Burrito to the first step: the files are dropped.
    pub fn np_back_to_start(&self) {
        let mut gone = Vec::new();
        let mut gone_md = Vec::new();
        self.patch_np(|np| {
            gone_md = np.drain_markdown();
            gone = np.back_to_start();
        });
        for id in gone {
            self.removed_upload(Slot::Usfm(id));
        }
        for id in gone_md {
            self.removed_upload(Slot::Markdown(id));
        }
        self.removed_upload(Slot::Burrito);
    }

    /// Markdown story files or `.zip` archives picked or dropped in New Open Bible Stories (J32).
    pub fn np_md_files(&self, list: web_sys::FileList, from_folder: bool) {
        let mut picked = Vec::new();
        for i in 0..list.length() {
            let Some(file) = list.get(i) else { continue };
            if from_folder {
                let rel = js_sys::Reflect::get(
                    &file,
                    &wasm_bindgen::JsValue::from_str("webkitRelativePath"),
                )
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default();
                let path = if rel.is_empty() { file.name() } else { rel };
                if !tc_api::create::is_obs_story_markdown_path(&path) {
                    continue;
                }
            }
            picked.push(file);
        }
        if from_folder && picked.is_empty() {
            self.patch_np(|np| {
                np.error = Some(t(keys::new_obs::MD_NO_FOLDER_STORIES, &[]));
            });
            return;
        }
        let opening = self.upload_opening();
        for file in picked {
            let name = file.name();
            let mut id = 0;
            self.patch_np(|np| {
                np.error = None;
                id = np.markdown.add_file(name.clone());
            });
            if file.size() > UploadFlow::Import.cap() as f64 {
                self.patch_np(|np| {
                    np.markdown
                        .file_read(id, MdState::Unreadable(t(keys::wizard::ERROR, &[])));
                });
                continue;
            }
            let this = self.clone();
            spawn_local(async move {
                let api = this.runtime().api();
                let state = match api.upload(&file, UploadFlow::Import).await {
                    Ok(upload) => {
                        if !this.picked_upload(opening, Slot::Markdown(id), &upload.id) {
                            return;
                        }
                        let asked = ReviewMarkdown {
                            file: MarkdownFile {
                                upload: upload.id.clone(),
                                name,
                            },
                        };
                        match api.call(&asked).await {
                            Ok(verdict) => MdState::Read {
                                upload: upload.id,
                                verdict,
                            },
                            Err(error) => MdState::Unreadable(unreadable(error)),
                        }
                    }
                    Err(error) => MdState::Unreadable(unreadable(error)),
                };
                if this.upload_current(opening) {
                    this.patch_np(|np| np.markdown.file_read(id, state));
                }
            });
        }
    }

    /// Removes one Markdown file row in New Open Bible Stories and drops its upload.
    pub fn np_remove_md_file(&self, id: u32) {
        self.patch_np(|np| np.markdown.remove_file(id));
        self.removed_upload(Slot::Markdown(id));
    }

    /// A Scripture Burrito picked or dropped (J9d): sent, then opened and checked by the
    /// server before the fields open. A file picked again takes the first one's place.
    pub fn np_pick_burrito(&self, file: web_sys::File) {
        let name = file.name();
        let mut pick = 0;
        self.patch_np(|np| pick = np.pick_burrito(name));
        if file.size() > UploadFlow::Import.cap() as f64 {
            let error = t(keys::wizard::ERROR, &[]);
            self.patch_np(|np| {
                np.burrito_read(pick, Err((error, false)));
            });
            return;
        }
        let opening = self.upload_opening();
        let this = self.clone();
        spawn_local(async move {
            let api = this.runtime().api();
            let read = match api.upload(&file, UploadFlow::Import).await {
                Ok(upload) => {
                    // An upload for a pick that went (Back, another file) never takes the slot
                    // of the Burrito picked after it.
                    let waits = this.s().np_slot().with_untracked(|np| {
                        np.as_ref().is_some_and(|np| np.waits_for_burrito(pick))
                    });
                    if !waits {
                        this.drop_upload(upload.id);
                        return;
                    }
                    if !this.picked_upload(opening, Slot::Burrito, &upload.id) {
                        return;
                    }
                    api.call(&ReadBurrito {
                        upload: upload.id.clone(),
                    })
                    .await
                    .map(|found| (upload.id, found))
                }
                Err(error) => Err(error),
            };
            let read = read.map_err(|error| {
                let receive = matches!(
                    &error,
                    CallError::Api(ApiError::Refused(Refusal::Create(
                        CreateRefusal::BurritoForReceive
                    )))
                );
                (unreadable(error), receive)
            });
            if this.upload_current(opening) {
                this.patch_np(|np| {
                    np.burrito_read(pick, read);
                });
            }
        });
    }

    /// "Receive work" under a Burrito that is work for a project: that dialog opens instead.
    pub fn np_receive_instead(&self) {
        self.np_back_to_start();
        self.close_modal();
        self.open_receive_work_new();
    }

    /// Next on the files step: for OBS, moves straight to Details; for Bible, guesses the
    /// versification the files fit (H13) first.
    pub fn np_files_next(&self) {
        let is_obs = self
            .s()
            .np_slot()
            .try_update(|np| {
                let np = np.as_mut()?;
                if np.kind == NewKind::Stories {
                    np.press_next_obs();
                    return Some(true);
                }
                Some(false)
            })
            .flatten()
            .unwrap_or(false);
        if is_obs {
            return;
        }
        let pressed = self
            .s()
            .np_slot()
            .try_update(|np| np.as_mut()?.press_next())
            .flatten();
        let Some(files) = pressed else { return };
        let opening = self.upload_opening();
        let this = self.clone();
        spawn_local(async move {
            let asked = GuessUsfm { files };
            let guess = this.runtime().api().call(&asked).await;
            if this.upload_current(opening) {
                this.patch_np(|np| np.guessed(&asked.files, guess.map_err(unreadable)));
            }
        });
    }

    // ---- Add a book -------------------------------------------------------------------------

    /// The method step's two cards, and Back (tC4 `patchAb({ step })`).
    pub fn ab_choose(&self, step: AddBookStep) {
        let mut drop_burrito = false;
        self.patch_ab(|ab| {
            if matches!(ab.burrito, crate::app::burrito_books::State::Adding { .. }) {
                return;
            }
            if ab.step == AddBookStep::Burrito && step != AddBookStep::Burrito {
                ab.burrito
                    .transition(crate::app::burrito_books::Event::Back);
                drop_burrito = true;
            }
            ab.step = step;
            ab.error = None;
        });
        if drop_burrito {
            self.removed_upload(Slot::Burrito);
        }
    }

    /// The single pick of the pick step.
    pub fn ab_pick_book(&self, book: BookId) {
        self.patch_ab(|ab| {
            ab.book = book;
            ab.request = None;
        });
    }

    /// "Choose several at once" and "Pick one book".
    pub fn ab_toggle_multi(&self) {
        self.patch_ab(|ab| {
            ab.multi = !ab.multi;
            ab.request = None;
        });
    }

    /// A chip of the several-at-once grid.
    pub fn ab_toggle_book(&self, book: BookId) {
        self.patch_ab(|ab| {
            ab.toggle(book);
            ab.request = None;
        });
    }

    /// "Create book" (tC4 `addBooks`): each picked book the project does not hold is a blank
    /// book, and the project opens at the first.
    pub fn add_books(&self) {
        let pressed = self
            .s()
            .ab_slot()
            .try_update(|ab| {
                let ab = ab.as_mut()?;
                let project = ab.project.clone();
                Some(
                    ab.press_blank(js::random_request_id)?
                        .map(|ok| (project, ok)),
                )
            })
            .flatten();
        let (project, request, books) = match pressed {
            None => return,
            Some(Err(())) => {
                self.patch_ab(|ab| ab.error = Some(t(keys::add_book::PICK_ONE, &[])));
                return;
            }
            Some(Ok((project, (request, books)))) => (project, request, books),
        };
        let opening = self.upload_opening();
        let this = self.clone();
        spawn_local(async move {
            let asked = AddBlankBooks {
                request,
                project: project.clone(),
                books,
            };
            // The dialog that asked, not a newer Add Book on the same project.
            let mine = |ab: &AddBookForm| ab.project == project && this.upload_current(opening);
            match this.runtime().api().call(&asked).await {
                Ok(added) => {
                    let open = this
                        .s()
                        .ab_slot()
                        .with_untracked(|ab| ab.as_ref().is_some_and(mine));
                    this.refresh_projects();
                    if open {
                        this.close_modal();
                        if let Some(first) = added.added.first() {
                            this.open_project_at(project, OpenTarget::Book(*first));
                        }
                    }
                }
                Err(error) => {
                    this.patch_ab(|ab| {
                        if mine(ab) {
                            match said(error) {
                                Said::Answered(error) => ab.added(&[], Some(error)),
                                Said::Lost(error) => ab.lost(error),
                            }
                        }
                    });
                }
            }
        });
    }

    /// Files picked or dropped in Add a book or New Bible (tC4 `abAddUsfmFiles`): each file
    /// goes to the server at once and its row says what it is when the server has read it.
    pub fn add_usfm_files(&self, list: web_sys::FileList) {
        let files: Vec<web_sys::File> = (0..list.length()).filter_map(|n| list.get(n)).collect();
        for file in files {
            let name = file.name();
            let added = self.patch_usfm(|form| form.add_file(name.clone()));
            let Some(id) = added else { return };
            let opening = self.upload_opening();
            let this = self.clone();
            spawn_local(async move {
                let state = this.review_file(&file, &name, opening, id).await;
                // Row ids start again in each opening: an answer for a closed dialog would
                // mark the new dialog's row with the same id.
                if this.upload_current(opening) {
                    this.patch_usfm(|form| form.file_read(id, state));
                }
            });
        }
    }

    /// Sends one file and asks the server what it is.
    async fn review_file(
        &self,
        file: &web_sys::File,
        name: &str,
        opening: Opening,
        row: u32,
    ) -> UsfmState {
        let api = self.runtime().api();
        if file.size() > UploadFlow::Usfm.cap() as f64 {
            return UsfmState::Unreadable(t(keys::wizard::ERROR, &[]));
        }
        let upload = match api.upload(file, UploadFlow::Usfm).await {
            Ok(upload) => upload,
            Err(error) => return UsfmState::Unreadable(unreadable(error)),
        };
        if !self.picked_upload(opening, Slot::Usfm(row), &upload.id) {
            return UsfmState::Unreadable(String::new());
        }
        // Its row was removed while it was sent.
        if !self.lists_usfm(row) {
            self.removed_upload(Slot::Usfm(row));
            return UsfmState::Unreadable(String::new());
        }
        let asked = ReviewUsfm {
            file: UsfmFile {
                upload: upload.id.clone(),
                name: name.to_owned(),
            },
        };
        match api.call(&asked).await {
            Ok(verdict) => UsfmState::Read {
                upload: upload.id,
                verdict,
            },
            Err(error) => UsfmState::Unreadable(unreadable(error)),
        }
    }

    /// A row’s remove button (tC4 `abRemoveUsfmFile`).
    pub fn remove_usfm_file(&self, id: u32) {
        self.patch_usfm(|form| form.remove_file(id));
        self.removed_upload(Slot::Usfm(id));
    }

    /// "Add book" and "Add n books" (tC4 `addUsfmBooks`): the valid files are added, each as
    /// one book whole or not at all; a file that was not added stays in its row.
    pub fn add_usfm_books(&self) {
        let pressed = self
            .s()
            .ab_slot()
            .try_update(|ab| {
                let ab = ab.as_mut()?;
                let project = ab.project.clone();
                ab.press_usfm(js::random_request_id)
                    .map(|(request, files)| (project, request, files))
            })
            .flatten();
        let Some((project, request, files)) = pressed else {
            return;
        };
        let taken = self.uploads_taken();
        let this = self.clone();
        spawn_local(async move {
            let asked = AddUsfmBooks {
                request,
                project: project.clone(),
                files,
            };
            // The dialog that sent the files, not a newer Add Book on the same project.
            let sent = taken.opening();
            let mine = |ab: &AddBookForm| ab.project == project && this.upload_current(sent);
            match this.runtime().api().call(&asked).await {
                Ok(done) => {
                    // Each file was read and deleted, added or not.
                    this.uploads_finished(&taken);
                    this.refresh_projects();
                    let mut added = Vec::new();
                    let mut problems = Vec::new();
                    for row in done.rows {
                        match row.outcome {
                            UsfmOutcome::Added { book } => added.push((row.name, book)),
                            UsfmOutcome::NotAdded { reason } => problems.push(t(
                                keys::add_book::NOT_ADDED,
                                &[("file", &row.name), ("reason", &reason)],
                            )),
                            UsfmOutcome::Refused(problem) => {
                                problems.push(problem_words(&problem, &row.name));
                            }
                        }
                    }
                    let open = this
                        .s()
                        .ab_slot()
                        .with_untracked(|ab| ab.as_ref().is_some_and(mine));
                    if open && problems.is_empty() {
                        this.close_modal();
                    } else {
                        let error = (!problems.is_empty()).then(|| problems.join(" "));
                        this.patch_ab(|ab| {
                            if mine(ab) {
                                ab.added(&added, error);
                            }
                        });
                    }
                }
                Err(error) => {
                    // The server gives back the files it did not read.
                    this.uploads_given_back(&taken);
                    this.patch_ab(|ab| {
                        if mine(ab) {
                            match said(error) {
                                Said::Answered(error) => ab.added(&[], Some(error)),
                                Said::Lost(error) => ab.lost(error),
                            }
                        }
                    });
                }
            }
        });
    }

    pub fn ab_toggle_burrito_book(&self, book: BookId) {
        self.patch_ab(|ab| {
            ab.burrito
                .transition(crate::app::burrito_books::Event::Toggle(book))
        });
    }

    pub fn ab_pick_burrito(&self, file: web_sys::File) {
        use crate::app::burrito_books::{Event, State};
        let name = file.name();
        let pressed = self
            .s()
            .ab_slot()
            .try_update(|ab| {
                let ab = ab.as_mut()?;
                if matches!(ab.burrito, State::Adding { .. }) {
                    return None;
                }
                ab.burrito_picks += 1;
                let pick = ab.burrito_picks;
                ab.burrito.transition(Event::Pick { name, pick });
                Some((ab.project.clone(), pick))
            })
            .flatten();
        let Some((project, pick)) = pressed else {
            return;
        };
        if file.size() > UploadFlow::Import.cap() as f64 {
            self.patch_ab(|ab| {
                ab.burrito.transition(Event::Read {
                    pick,
                    result: Err(t(keys::wizard::ERROR, &[])),
                })
            });
            return;
        }
        let opening = self.upload_opening();
        let this = self.clone();
        spawn_local(async move {
            let api = this.runtime().api();
            let read = match api.upload(&file, UploadFlow::Import).await {
                Ok(upload) => {
                    let waits = this.s().ab_slot().with_untracked(|ab| {
                        ab.as_ref()
                            .is_some_and(|ab| ab.project == project && ab.burrito.waits(pick))
                    });
                    if !waits || !this.upload_current(opening) {
                        this.drop_upload(upload.id);
                        return;
                    }
                    if !this.picked_upload(opening, Slot::Burrito, &upload.id) {
                        return;
                    }
                    api.call(&tc_api::create::ReviewBurritoBooks {
                        project: project.clone(),
                        upload: upload.id.clone(),
                    })
                    .await
                    .map(|review| (upload.id, Box::new(review)))
                }
                Err(error) => Err(error),
            }
            .map_err(burrito_problem);
            if this.upload_current(opening) {
                this.patch_ab(|ab| {
                    if ab.project == project {
                        ab.burrito.transition(Event::Read { pick, result: read });
                    }
                });
            }
        });
    }

    pub fn add_burrito_books(&self) {
        use crate::app::burrito_books::{Event, State};
        use tc_api::create::{AddBurritoBooks, BurritoAddOutcome, ReviewBurritoBooks};
        let pressed = self
            .s()
            .ab_slot()
            .try_update(|ab| {
                let ab = ab.as_mut()?;
                if !ab.burrito.can_add() {
                    return None;
                }
                ab.burrito.transition(Event::Add(js::random_request_id()));
                let State::Adding { form, request } = &ab.burrito else {
                    return None;
                };
                Some(AddBurritoBooks {
                    project: ab.project.clone(),
                    request: *request,
                    upload: form.upload.clone(),
                    review: form.review.review.clone(),
                    books: form.selected.iter().copied().collect(),
                })
            })
            .flatten();
        let Some(asked) = pressed else {
            return;
        };
        let taken = self.uploads_taken();
        let this = self.clone();
        spawn_local(async move {
            let result = this.runtime().api().call(&asked).await;
            this.uploads_given_back(&taken);
            this.refresh_projects();
            if !this.upload_current(taken.opening()) {
                return;
            }
            match result {
                Ok(BurritoAddOutcome::Added(done)) => {
                    if done
                        .rows
                        .iter()
                        .all(|row| matches!(row.outcome, UsfmOutcome::Added { .. }))
                    {
                        this.patch_ab(|ab| ab.burrito.transition(Event::Done));
                        this.close_modal();
                        return;
                    }
                    let problems = burrito_rows_words(&done.rows);
                    let reviewed = this
                        .runtime()
                        .api()
                        .call(&ReviewBurritoBooks {
                            project: asked.project,
                            upload: asked.upload,
                        })
                        .await;
                    if this.upload_current(taken.opening()) {
                        this.patch_ab(|ab| {
                            ab.burrito.transition(match reviewed {
                                Ok(review) => Event::Refresh {
                                    review: Box::new(review),
                                    error: problems,
                                },
                                Err(error) => {
                                    Event::Refused(format!("{problems} {}", unreadable(error)))
                                }
                            })
                        });
                    }
                }
                Ok(BurritoAddOutcome::ReviewChanged { review, rows }) => {
                    this.patch_ab(|ab| {
                        ab.burrito.transition(Event::Refresh {
                            review,
                            error: format!(
                                "{} {}",
                                burrito_rows_words(&rows),
                                t(keys::add_book::BURRITO_REVIEW_AGAIN, &[])
                            ),
                        })
                    });
                }
                Err(error) => this.patch_ab(|ab| {
                    ab.burrito.transition(match said(error) {
                        Said::Answered(error) => Event::Refused(error),
                        Said::Lost(error) => Event::Lost(error),
                    })
                }),
            }
        });
    }

    // ---- Project settings -------------------------------------------------------------------

    /// Save changes (tC4 `saveSettings`): the project opens through the registry's one open
    /// (AD14), and only what changed is written. The dialog closes when it is saved.
    pub fn save_settings(&self) {
        let pressed = self
            .s()
            .st_slot()
            .try_update(|st| st.as_mut()?.press_save(js::random_request_id))
            .flatten();
        let Some(save) = pressed else { return };
        let this = self.clone();
        spawn_local(async move {
            let project = save.project.clone();
            match this.runtime().api().call(&save).await {
                Ok(()) => {
                    this.refresh_projects();
                    // Another project's dialog opened meanwhile stays (tC4 #641).
                    let same = this
                        .s()
                        .st_slot()
                        .with_untracked(|st| st.as_ref().is_some_and(|st| st.project == project));
                    if same {
                        this.close_modal();
                    }
                }
                Err(error) => {
                    this.s().st_slot().try_update(|st| {
                        let Some(st) = st else { return };
                        match said(error) {
                            Said::Answered(error) => st.answered(&project, Some(error)),
                            Said::Lost(error) => st.lost(&project, error),
                        }
                    });
                }
            }
        });
    }
}

/// Why a file could not be sent or read, in words.
fn unreadable(error: CallError) -> String {
    match said(error) {
        Said::Answered(words) | Said::Lost(words) => words,
    }
}
