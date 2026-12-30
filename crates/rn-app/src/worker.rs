//! Disk work happens off the interface thread: renaming, checks and journals
//! one job at a time on the worker, folder reading on threads of its own.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use rn_core::{Analysis, CompileError, NamedItem, analyze};
use rn_fs::{
    FileItem, ScanOptions, absolute, fold_path, item_from_path, list_directory, scan_folder,
    verbatim_path,
};
use rn_journal::{
    Disk, ExecuteError, JournalItem, Report, RestoreReport, Summary, execute, list, load,
    preview_restore, restore,
};
use rn_safety::{Check, Protection, RenameRequest};

use crate::engine::{Guesses, Manual, MetaCache, Preview, Row, Source, build_preview, guess_rules};

pub(crate) enum Job {
    /// Add the given paths. Folders contribute their content unless
    /// `folders_as_items` is set.
    Scan {
        roots: Vec<PathBuf>,
        options: ScanOptions,
        folders_as_items: bool,
    },
    Preview {
        generation: u64,
        rows: Arc<Vec<Row>>,
        source: Source,
        manual: Arc<Manual>,
    },
    /// The full check that precedes execution.
    Prepare {
        rows: Arc<Vec<Row>>,
        source: Source,
        manual: Arc<Manual>,
    },
    Execute {
        requests: Vec<RenameRequest>,
    },
    History,
    Inspect {
        journal: PathBuf,
        force: bool,
    },
    Restore {
        journal: PathBuf,
        force: bool,
    },
}

/// What is in one folder.
pub(crate) struct Listing {
    pub items: Vec<FileItem>,
    /// Folders inside it that could not be read.
    pub errors: usize,
    pub truncated: bool,
}

pub(crate) enum LoadError {
    /// A junction or folder link: listing it would expose its target's files.
    Link,
    Failed(String),
}

pub(crate) enum Event {
    Progress {
        done: usize,
        total: usize,
    },
    Scanned {
        items: Vec<FileItem>,
        errors: Vec<(PathBuf, String)>,
        truncated: bool,
    },
    Previewed {
        generation: u64,
        result: Result<Preview, CompileError>,
    },
    /// Suggestions for the listed names.
    Studied {
        generation: u64,
        result: Analysis,
    },
    /// Rules behind the names typed by hand.
    Guessed {
        generation: u64,
        result: Guesses,
    },
    Prepared(Result<Preview, CompileError>),
    Executed {
        result: Result<Report, ExecuteError>,
        items: Vec<JournalItem>,
    },
    History(Result<Vec<Summary>, String>),
    Inspected {
        journal: PathBuf,
        force: bool,
        /// When the batch ran and what undoing it would do.
        result: Result<(u64, RestoreReport), String>,
    },
    Restored {
        result: Result<RestoreReport, String>,
        items: Vec<JournalItem>,
    },
    FolderProgress {
        generation: u64,
        found: usize,
    },
    FolderLoaded {
        generation: u64,
        /// The folder listed: the parent when a file's path was given.
        folder: PathBuf,
        result: Result<Listing, LoadError>,
    },
    /// Content of a folder opened in the tree.
    Children {
        folder: PathBuf,
        result: Result<Vec<FileItem>, String>,
    },
    Failed(String),
}

pub(crate) struct Worker {
    jobs: Sender<Job>,
    events: Receiver<Event>,
    pub cancel: Arc<AtomicBool>,
    outbox: Outbox,
}

/// Sends an event and wakes the interface.
#[derive(Clone)]
struct Outbox {
    events: Sender<Event>,
    repaint: egui::Context,
}

impl Outbox {
    fn send(&self, event: Event) {
        if self.events.send(event).is_ok() {
            self.repaint.request_repaint();
        }
    }
}

struct Context {
    journals: PathBuf,
    protection: Protection,
    cancel: Arc<AtomicBool>,
    outbox: Outbox,
    cache: MetaCache,
}

impl Worker {
    pub fn start(journals: PathBuf, protection: Protection, repaint: egui::Context) -> Worker {
        let (jobs, job_queue) = channel::<Job>();
        let (events, event_queue) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let outbox = Outbox { events, repaint };
        let mut context = Context {
            journals,
            protection,
            cancel: cancel.clone(),
            outbox: outbox.clone(),
            cache: MetaCache::default(),
        };
        std::thread::spawn(move || {
            let mut queue = VecDeque::new();
            loop {
                if queue.is_empty() {
                    match job_queue.recv() {
                        Ok(job) => queue.push_back(job),
                        Err(_) => break,
                    }
                }
                queue.extend(job_queue.try_iter());
                let Some(job) = queue.pop_front() else {
                    continue;
                };
                // Only the newest preview is worth computing.
                if matches!(job, Job::Preview { .. })
                    && queue.iter().any(|j| matches!(j, Job::Preview { .. }))
                {
                    continue;
                }
                let outcome = catch_unwind(AssertUnwindSafe(|| context.run(job)));
                if outcome.is_err() {
                    context.send(Event::Failed("internal error".into()));
                }
            }
        });
        Worker {
            jobs,
            events: event_queue,
            cancel,
            outbox,
        }
    }

    /// Reads a folder on its own thread, so that a long one never holds up
    /// previews and choosing another folder can abandon it.
    pub fn load_folder(
        &self,
        generation: u64,
        folder: PathBuf,
        options: ScanOptions,
        cancel: Arc<AtomicBool>,
    ) {
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let mut last = std::time::Instant::now();
            let mut progress = |found| {
                if last.elapsed().as_millis() >= 100 {
                    last = std::time::Instant::now();
                    outbox.send(Event::FolderProgress { generation, found });
                }
            };
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                read_folder(&folder, options, &cancel, &mut progress)
            }));
            let (folder, result) = outcome.unwrap_or_else(|_| {
                (
                    folder.clone(),
                    Err(LoadError::Failed("internal error".into())),
                )
            });
            if !cancel.load(Ordering::Relaxed) {
                outbox.send(Event::FolderLoaded {
                    generation,
                    folder,
                    result,
                });
            }
        });
    }

    /// Reads one level of the tree.
    pub fn list_children(&self, folder: PathBuf) {
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let result = list_directory(&folder).map_err(|e| e.to_string());
            outbox.send(Event::Children { folder, result });
        });
    }

    /// Looks for what the included names have in common.
    pub fn study(&self, generation: u64, rows: Arc<Vec<Row>>, cancel: Arc<AtomicBool>) {
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let mut folders: HashMap<&std::path::Path, usize> = HashMap::new();
                let items: Vec<NamedItem<'_>> = rows
                    .iter()
                    .filter(|r| r.included())
                    .map(|row| {
                        let next = folders.len();
                        NamedItem {
                            name: &row.item.name,
                            is_dir: row.item.is_dir,
                            folder: *folders.entry(row.item.parent()).or_insert(next),
                        }
                    })
                    .collect();
                analyze(&items, &|| !cancel.load(Ordering::Relaxed))
            }));
            if !cancel.load(Ordering::Relaxed) {
                outbox.send(Event::Studied {
                    generation,
                    result: outcome.unwrap_or_default(),
                });
            }
        });
    }

    /// Works out rules from the names typed by hand.
    pub fn guess(
        &self,
        generation: u64,
        rows: Arc<Vec<Row>>,
        manual: Arc<Manual>,
        cancel: Arc<AtomicBool>,
    ) {
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let go_on = || !cancel.load(Ordering::Relaxed);
            let outcome = catch_unwind(AssertUnwindSafe(|| guess_rules(&rows, &manual, &go_on)));
            if go_on() {
                outbox.send(Event::Guessed {
                    generation,
                    result: outcome.unwrap_or_default(),
                });
            }
        });
    }

    pub fn send(&self, job: Job) {
        // The thread only ends when this sender is dropped.
        let _ = self.jobs.send(job);
    }

    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

fn read_folder(
    path: &std::path::Path,
    options: ScanOptions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize),
) -> (PathBuf, Result<Listing, LoadError>) {
    use std::os::windows::fs::MetadataExt;
    const ATTRIBUTE_DIRECTORY: u32 = 0x10;

    let failed = |e: std::io::Error| LoadError::Failed(e.to_string());
    let found = absolute(path).and_then(|p| {
        let data = std::fs::symlink_metadata(verbatim_path(&p)?)?;
        Ok((p, data))
    });
    let (mut folder, data) = match found {
        Ok(found) => found,
        Err(error) => return (path.to_path_buf(), Err(failed(error))),
    };
    if data.file_attributes() & ATTRIBUTE_DIRECTORY == 0 {
        // A file was given: show the folder that holds it.
        folder.pop();
    } else if data.file_type().is_symlink() {
        return (folder, Err(LoadError::Link));
    }
    let outcome = scan_folder(&folder, options, cancel, progress);
    // Without the folder itself there is nothing to show.
    if let Some((_, error)) = outcome.errors.iter().find(|(p, _)| *p == folder) {
        let error = LoadError::Failed(error.clone());
        return (folder, Err(error));
    }
    let listing = Listing {
        items: outcome.items,
        errors: outcome.errors.len(),
        truncated: outcome.truncated,
    };
    (folder, Ok(listing))
}

impl Context {
    fn send(&self, event: Event) {
        self.outbox.send(event);
    }

    fn progress(&self) -> impl FnMut(usize, usize) + use<> {
        let outbox = self.outbox.clone();
        let mut last = std::time::Instant::now();
        move |done, total| {
            if done == total || last.elapsed().as_millis() >= 50 {
                last = std::time::Instant::now();
                outbox.send(Event::Progress { done, total });
            }
        }
    }

    fn run(&mut self, job: Job) {
        match job {
            Job::Scan {
                roots,
                options,
                folders_as_items,
            } => self.scan(roots, options, folders_as_items),
            Job::Preview {
                generation,
                rows,
                source,
                manual,
            } => {
                let result = build_preview(
                    &rows,
                    &source,
                    &manual,
                    &mut self.cache,
                    &self.protection,
                    Check::Preview,
                );
                self.send(Event::Previewed { generation, result });
            }
            Job::Prepare {
                rows,
                source,
                manual,
            } => {
                // Reread tags: files may have changed since they were cached.
                self.cache = MetaCache::default();
                let result = build_preview(
                    &rows,
                    &source,
                    &manual,
                    &mut self.cache,
                    &self.protection,
                    Check::Full,
                );
                self.send(Event::Prepared(result));
            }
            Job::Execute { requests } => {
                let mut progress = self.progress();
                let result = execute(
                    &Disk,
                    &self.journals,
                    &requests,
                    &self.cancel,
                    &mut progress,
                );
                let items = match &result {
                    Ok(report) => load(&report.journal).map(|j| j.items).unwrap_or_default(),
                    Err(_) => Vec::new(),
                };
                self.send(Event::Executed { result, items });
            }
            Job::History => {
                let result = list(&self.journals).map_err(|e| e.to_string());
                self.send(Event::History(result));
            }
            Job::Inspect { journal, force } => {
                let result = load(&journal)
                    .map(|j| (j.created_ms, preview_restore(&Disk, &j, force)))
                    .map_err(|e| e.to_string());
                self.send(Event::Inspected {
                    journal,
                    force,
                    result,
                });
            }
            Job::Restore { journal, force } => {
                let mut progress = self.progress();
                let result =
                    restore(&Disk, &journal, force, &mut progress).map_err(|e| e.to_string());
                let items = load(&journal).map(|j| j.items).unwrap_or_default();
                self.send(Event::Restored { result, items });
            }
        }
    }

    fn scan(&mut self, roots: Vec<PathBuf>, options: ScanOptions, folders_as_items: bool) {
        let mut items = Vec::new();
        let mut errors = Vec::new();
        let mut truncated = false;
        let mut seen = HashSet::new();
        for root in roots {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            let item = match absolute(&root).and_then(|p| item_from_path(&p)) {
                Ok(item) => Some(item),
                // A drive has no name but its content can still be listed.
                Err(_) if root.parent().is_none() && !folders_as_items => None,
                Err(error) => {
                    errors.push((root, error.to_string()));
                    continue;
                }
            };
            let expand = item
                .as_ref()
                .is_none_or(|i| i.is_dir && !i.is_link && !folders_as_items);
            let found = if expand {
                let folder = item.map_or(root, |i| i.path);
                let outbox = self.outbox.clone();
                let outcome = scan_folder(&folder, options, &self.cancel, &mut |count| {
                    outbox.send(Event::Progress {
                        done: count,
                        total: 0,
                    });
                });
                errors.extend(outcome.errors);
                truncated |= outcome.truncated;
                outcome.items
            } else {
                item.into_iter().collect()
            };
            for item in found {
                if seen.insert(fold_path(&item.path)) {
                    items.push(item);
                }
            }
        }
        self.send(Event::Scanned {
            items,
            errors,
            truncated,
        });
    }
}
