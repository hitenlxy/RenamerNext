//! Application state and what happens to it. Drawing is in `ui`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rn_config::{
    CsvError, CsvMapping, CsvRecord, Language, Mode, Preset, PresetError, Recipe, RecipeBook,
    Settings, own_id, read_collection, retire_preset, save_as_new, save_preset, write_collection,
    write_csv, write_preset,
};
use rn_core::{
    Analysis, Clause, CompileError, Edit, Generalize, NameFilter, Rule, arrange, rules_for,
};
use rn_fs::{KnownFolder, ScanOptions, fold_name, fold_path, natural_cmp};
use rn_journal::{ExecuteError, Outcome, RestoreReport, Summary, load};
use rn_safety::{Protection, RenameRequest};

use crate::blocks::{BlockEditor, blanks, fill_blanks, template_number};
use crate::cards::{self, configured, default_rules, ensure_cards};
use crate::engine::{Guesses, Manual, Preview, Remap, Row, Source, refresh_rows};
use crate::i18n::{Strings, issue_text, problem_text, status_text, strings};
use crate::theme;
use crate::tree::{Place, Tree, system_places};
use crate::worker::{Event, Job, Listing, LoadError, Worker};

/// Which of the listed rows are on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Changed,
    /// Conflicts and anything else that stops the batch.
    Errors,
    Warnings,
}

/// Text selected in one of the two name columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked {
    pub row: usize,
    /// In the new name; otherwise in the original one.
    pub in_new: bool,
    /// The whole name at the time. If it has changed the selection is void.
    pub name: String,
    /// Bytes, always whole visible characters.
    pub range: std::ops::Range<usize>,
}

impl Picked {
    pub fn text(&self) -> &str {
        &self.name[self.range.clone()]
    }
}

/// A new name being typed in the list.
pub(crate) struct Editing {
    pub row: usize,
    /// Filled in once the row's new name is known.
    pub text: Option<String>,
    /// The cursor has been put in the field.
    pub focused: bool,
}

/// One clause of an instruction and what the user decided about it.
pub(crate) struct ReadClause {
    pub clause: Clause,
    pub on: bool,
    /// The meaning picked where there are several.
    pub answer: Option<usize>,
}

/// An instruction in everyday Chinese and what was understood.
#[derive(Default)]
pub(crate) struct CommandForm {
    pub text: String,
    /// What `clauses` were read from.
    pub read: String,
    pub clauses: Vec<ReadClause>,
    /// Add the rules to the current ones instead of taking their place.
    pub add: bool,
    pub focused: bool,
}

impl CommandForm {
    pub fn new(text: &str) -> CommandForm {
        CommandForm {
            text: text.trim().to_string(),
            ..CommandForm::default()
        }
    }
}

/// The study of the listed names behind the smart suggestions.
#[derive(Default)]
pub(crate) struct Study {
    pub result: Analysis,
    /// The list changed since `result`.
    due: bool,
    pub running: bool,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Folder,
    Modified,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BusyKind {
    Scan,
    Check,
    Rename,
    Restore,
}

pub(crate) struct Busy {
    pub kind: BusyKind,
    pub done: usize,
    pub total: usize,
}

/// A folder being read for the list.
pub(crate) struct Loading {
    generation: u64,
    pub found: usize,
    cancel: Arc<AtomicBool>,
    /// Ticks to keep off when the same folder is read again.
    unticked: HashSet<String>,
    /// The order the user had put the items in.
    order: Vec<String>,
}

pub(crate) struct ResultInfo {
    pub headline: String,
    pub lines: Vec<String>,
    /// Set when the batch can be undone.
    pub undo: Option<PathBuf>,
}

/// What is being entered about a recipe.
#[derive(Default)]
pub(crate) struct RecipeForm {
    /// The name of the saved recipe being edited.
    pub original: Option<String>,
    pub name: String,
    pub description: String,
    pub rules: Vec<Rule>,
    /// Take the rules in the main window in place of the saved ones.
    pub use_current: bool,
    pub overwrite: bool,
    pub error: Option<&'static str>,
    /// Go back to the list of recipes afterwards.
    pub from_manager: bool,
    pub focused: bool,
}

pub(crate) enum Dialog {
    Confirm(Box<Preview>),
    Result(ResultInfo),
    History(Vec<Summary>),
    Inspect {
        journal: PathBuf,
        force: bool,
        created_ms: u64,
        report: RestoreReport,
    },
    Recovery(Vec<Summary>),
    Recipes,
    SaveRecipe(RecipeForm),
    /// What a recipe asks for before it can be used.
    FillRecipe {
        preset: Preset,
        values: Vec<(String, String)>,
    },
    Help,
    Command(CommandForm),
    /// Rules worked out from names typed by hand; `None` while still at it.
    Guess {
        result: Option<Guesses>,
        chosen: usize,
    },
    /// Finds a feature by its name.
    Search {
        text: String,
        chosen: usize,
    },
    /// What to put in place of the selected text.
    ReplacePicked {
        picked: Picked,
        with: String,
    },
}

/// Things that need a native file dialog, performed after drawing.
pub(crate) enum Action {
    OpenFolder,
    PickFiles,
    AddFolderContents,
    ImportRecipes,
    /// One recipe, or all of the user's own.
    ExportRecipes(Option<String>),
    ExportRules,
    ImportCsv,
    ExportCsv,
    ExportLog(PathBuf),
}

pub struct App {
    pub(crate) settings: Settings,
    pub(crate) data: PathBuf,
    pub(crate) rows: Arc<Vec<Row>>,
    pub(crate) rules: Vec<Rule>,
    pub(crate) csv: Option<Arc<CsvMapping>>,
    /// New names typed by hand.
    pub(crate) manual: Arc<Manual>,
    pub(crate) editing: Option<Editing>,
    /// Rename as soon as the preview has caught up with a name just typed.
    rename_due: bool,
    guess_generation: u64,
    guess_cancel: Arc<AtomicBool>,
    pub(crate) preview: Option<Preview>,
    pub(crate) rule_error: Option<CompileError>,
    generation: u64,
    previewed: u64,
    dirty: bool,
    pub(crate) worker: Worker,
    pub(crate) busy: Option<Busy>,
    pub(crate) dialog: Option<Dialog>,
    /// Message in the status bar; `true` for errors.
    pub(crate) notice: Option<(String, bool)>,
    pub(crate) tree: Tree,
    /// The folder listed; `None` for a list the user put together.
    pub(crate) folder: Option<PathBuf>,
    pub(crate) path_text: String,
    /// The wildcard filter above the list.
    pub(crate) mask: String,
    pub(crate) loading: Option<Loading>,
    /// Why the folder has no list.
    pub(crate) list_error: Option<String>,
    load_generation: u64,
    /// The newest batch that can be undone.
    pub(crate) undoable: Option<PathBuf>,
    /// The row ticked last, where a Shift click starts its range.
    pub(crate) anchor: Option<usize>,
    /// Put the cursor in the path bar.
    pub(crate) focus_path: bool,
    /// Put the cursor in the name filter.
    pub(crate) focus_mask: bool,
    /// The mouse button that ended the typing of a name is still down; letting
    /// go of it is not a click on whatever is there.
    pub(crate) ended_typing: bool,
    /// The width the list's columns were last fitted to.
    pub(crate) table_width: f32,
    pub(crate) filter: Filter,
    pub(crate) recipes: Vec<Recipe>,
    pub(crate) book: RecipeBook,
    pub(crate) blocks: BlockEditor,
    /// The instruction in the smart mode's field.
    pub(crate) command_text: String,
    /// Rules replaced as a whole, with the names typed by hand, latest last.
    rules_before: Vec<(Vec<Rule>, Arc<Manual>)>,
    pub(crate) sort: Option<(SortKey, bool)>,
    /// The user has put the items in an order of their own.
    arranged: bool,
    pub(crate) study: Study,
    pub(crate) picked: Option<Picked>,
    /// How a selection applies to the other names.
    pub(crate) pick_how: Generalize,
    /// Tick every listed item before applying a selection.
    pub(crate) pick_all: bool,
    checking_for_recovery: bool,
}

/// The folder meant by what was typed or pasted into the path bar. Explorer's
/// "Copy as path" adds quotation marks and people use %VARIABLES%.
pub(crate) fn typed_path(text: &str, current: Option<&Path>) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return None;
    }
    let mut text =
        rn_fs::expand_variables(text, |name| std::env::var(name).ok()).replace('/', "\\");
    // A bare "C:" would mean that drive's current directory.
    if text.len() == 2 && text.ends_with(':') {
        text.push('\\');
    }
    let mut path = PathBuf::from(text);
    if let Some(current) = current
        && path.is_relative()
        && !path.has_root()
    {
        path = current.join(path);
    }
    rn_fs::absolute(&path).ok()
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, data: PathBuf) -> App {
        App::with_places(cc, data, system_places())
    }

    /// Like `new`, with the folder tree starting from `places` instead of the
    /// user's own folders and drives. Tests use it to stay in their sandbox.
    pub fn with_places(cc: &eframe::CreationContext<'_>, data: PathBuf, places: Vec<Place>) -> App {
        let settings = Settings::load(&data);
        crate::fonts::install(&cc.egui_ctx);
        theme::install(&cc.egui_ctx, settings.theme);
        cc.egui_ctx.set_zoom_factor(settings.zoom);

        let mut protection = Protection::system();
        // Wherever Windows has put them, these folders themselves stay.
        for folder in KnownFolder::ALL {
            if let Some(path) = rn_fs::known_folder(folder) {
                protection.anchor(&path);
            }
        }
        protection.tree(&data);
        protection.anchor(&data);
        if let Ok(exe) = std::env::current_exe() {
            protection.anchor(&exe);
        }
        let worker = Worker::start(data.join("journals"), protection, cc.egui_ctx.clone());
        worker.send(Job::History);
        let book = RecipeBook::load(&data);
        let recipes = book.list(&data, settings.language);
        let mut app = App {
            settings,
            data,
            rows: Arc::default(),
            rules: default_rules(),
            csv: None,
            manual: Arc::default(),
            editing: None,
            rename_due: false,
            guess_generation: 0,
            guess_cancel: Arc::default(),
            preview: None,
            rule_error: None,
            generation: 0,
            previewed: 0,
            dirty: false,
            worker,
            busy: None,
            dialog: None,
            notice: None,
            tree: Tree::new(places),
            folder: None,
            path_text: String::new(),
            mask: String::new(),
            loading: None,
            list_error: None,
            load_generation: 0,
            undoable: None,
            anchor: None,
            focus_path: false,
            focus_mask: false,
            ended_typing: false,
            table_width: 0.0,
            filter: Filter::All,
            recipes,
            book,
            blocks: BlockEditor::default(),
            command_text: String::new(),
            rules_before: Vec::new(),
            sort: None,
            arranged: false,
            study: Study::default(),
            picked: None,
            pick_how: Generalize::default(),
            pick_all: false,
            checking_for_recovery: true,
        };
        if let Some(folder) = app.settings.last_folder.clone() {
            app.open_folder(folder);
        }
        app
    }

    pub(crate) fn text(&self) -> &'static Strings {
        strings(self.settings.language)
    }

    pub(crate) fn language(&self) -> Language {
        self.settings.language
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn set_rules(&mut self, rules: Vec<Rule>) {
        self.rules = rules;
        ensure_cards(&mut self.rules);
        self.touch();
    }

    /// The folder listed, if the list shows one.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The preview matching the current list and rules, once computed.
    pub fn preview(&self) -> Option<&Preview> {
        (!self.dirty && self.previewed == self.generation)
            .then_some(self.preview.as_ref())
            .flatten()
    }

    /// No background operation is running and the preview is up to date.
    pub fn is_idle(&self) -> bool {
        self.busy.is_none()
            && self.loading.is_none()
            && !self.checking_for_recovery
            && !self.dirty
            && self.previewed == self.generation
            && !(self.settings.mode == Mode::Smart && (self.study.due || self.study.running))
    }

    pub fn mode(&self) -> Mode {
        self.settings.mode
    }

    /// Changes how the rules are shown. The rules, the list and its ticks are
    /// the same in every mode.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.settings.mode != mode {
            self.settings.mode = mode;
            self.save_settings();
        }
    }

    /// What the names have in common, as last studied.
    pub fn analysis(&self) -> &Analysis {
        &self.study.result
    }

    /// Something that affects the new names changed.
    pub(crate) fn touch(&mut self) {
        self.dirty = true;
    }

    /// The list itself changed, so the old preview no longer lines up.
    pub(crate) fn rows_mut(&mut self) -> &mut Vec<Row> {
        self.preview = None;
        self.dirty = true;
        self.study.due = true;
        self.picked = None;
        self.editing = None;
        Arc::make_mut(&mut self.rows)
    }

    /// For changes of ticks and visibility only: the preview still lines up,
    /// so it stays on screen until the new one arrives.
    fn retick(&mut self) -> &mut Vec<Row> {
        self.dirty = true;
        self.study.due = true;
        Arc::make_mut(&mut self.rows)
    }

    fn source(&self) -> Source {
        match &self.csv {
            Some(mapping) => Source::Csv(mapping.clone()),
            None => Source::Rules(self.rules.clone()),
        }
    }

    pub(crate) fn save_settings(&mut self) {
        if let Err(error) = self.settings.save(&self.data) {
            self.notice = Some((format!("{} {error}", self.text().file_error), true));
        }
    }

    pub(crate) fn scan_options(&self) -> ScanOptions {
        ScanOptions {
            recursive: self.settings.recursive,
            files: self.settings.include_files,
            folders: self.settings.include_folders,
            hidden: self.settings.include_hidden,
        }
    }

    fn reveal(&mut self, folder: &Path, preferred: Option<usize>) {
        for path in self.tree.reveal(folder, preferred) {
            self.worker.list_children(path);
        }
    }

    pub(crate) fn toggle_node(&mut self, root: usize, path: &Path) {
        if let Some(path) = self.tree.toggle(root, path) {
            self.worker.list_children(path);
        }
    }

    /// Lists a folder.
    pub fn open_folder(&mut self, folder: PathBuf) {
        if self.busy.is_some() {
            return;
        }
        self.reveal(&folder, None);
        self.manual = Arc::default();
        self.load_folder(folder, HashSet::new(), Vec::new());
    }

    /// Lists the folder clicked in the tree, which stays where it is.
    pub(crate) fn open_node(&mut self, root: usize, folder: PathBuf) {
        if self.busy.is_some() {
            return;
        }
        self.tree.select(root, &folder);
        self.manual = Arc::default();
        self.load_folder(folder, HashSet::new(), Vec::new());
    }

    fn load_folder(&mut self, folder: PathBuf, unticked: HashSet<String>, order: Vec<String>) {
        self.cancel_loading();
        self.arranged = !order.is_empty();
        self.load_generation += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.worker.load_folder(
            self.load_generation,
            folder.clone(),
            self.scan_options(),
            cancel.clone(),
        );
        self.loading = Some(Loading {
            generation: self.load_generation,
            found: 0,
            cancel,
            unticked,
            order,
        });
        self.path_text = display(&folder);
        self.folder = Some(folder);
        self.list_error = None;
        self.notice = None;
        self.anchor = None;
        self.rows_mut().clear();
    }

    /// Reads the listed folder and the open tree nodes again.
    pub(crate) fn reload(&mut self) {
        if self.busy.is_some() {
            return;
        }
        for path in self.tree.reload() {
            self.worker.list_children(path);
        }
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let mut unticked = self
            .loading
            .as_ref()
            .map(|l| l.unticked.clone())
            .unwrap_or_default();
        unticked.extend(
            self.rows
                .iter()
                .filter(|r| !r.selected)
                .map(|r| fold_path(&r.item.path)),
        );
        let order = match &self.loading {
            Some(loading) => loading.order.clone(),
            None if self.arranged => {
                let rows = self.rows.iter();
                rows.map(|r| fold_path(&r.item.path)).collect()
            }
            None => Vec::new(),
        };
        self.load_folder(folder, unticked, order);
    }

    fn cancel_loading(&mut self) {
        if let Some(loading) = self.loading.take() {
            loading.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn stop_loading(&mut self) {
        self.cancel_loading();
        self.list_error = Some(self.text().stopped.to_string());
    }

    pub(crate) fn go_up(&mut self) {
        if let Some(parent) = self.folder.as_deref().and_then(Path::parent) {
            self.open_folder(parent.to_path_buf());
        }
    }

    /// Lists whatever was typed or pasted into the path bar.
    pub(crate) fn enter_path(&mut self) {
        match typed_path(&self.path_text, self.folder.as_deref()) {
            Some(path) => self.open_folder(path),
            None => self.restore_path_text(),
        }
    }

    pub(crate) fn restore_path_text(&mut self) {
        self.path_text = self.folder.as_deref().map(display).unwrap_or_default();
    }

    /// Turns the list into one the user puts together.
    fn leave_folder(&mut self) {
        if self.folder.is_none() {
            return;
        }
        self.cancel_loading();
        self.folder = None;
        self.path_text.clear();
        self.tree.clear_selection();
        self.list_error = None;
        self.anchor = None;
        self.manual = Arc::default();
        self.rows_mut().clear();
    }

    pub(crate) fn clear_list(&mut self) {
        self.leave_folder();
        self.anchor = None;
        self.manual = Arc::default();
        self.rows_mut().clear();
        self.csv = None;
    }

    fn start(&mut self, kind: BusyKind, job: Job) {
        self.worker.cancel.store(false, Ordering::Relaxed);
        self.busy = Some(Busy {
            kind,
            done: 0,
            total: 0,
        });
        self.worker.send(job);
    }

    /// Adds items to the user's own list in the background.
    pub fn add_paths(&mut self, roots: Vec<PathBuf>, folders_as_items: bool) {
        if roots.is_empty() || self.busy.is_some() {
            return;
        }
        self.leave_folder();
        let options = self.scan_options();
        self.start(
            BusyKind::Scan,
            Job::Scan {
                roots,
                options,
                folders_as_items,
            },
        );
    }

    /// Applies the name filter after it was edited.
    pub(crate) fn apply_mask(&mut self) {
        let filter = NameFilter::new(&self.mask);
        self.anchor = None;
        for row in self.retick() {
            row.matches = filter.matches(&row.item.name);
        }
    }

    pub(crate) fn tick(&mut self, indices: &[usize], value: bool) {
        let rows = self.retick();
        for &i in indices {
            if let Some(row) = rows.get_mut(i) {
                row.selected = value;
            }
        }
    }

    /// Every row the filter lets through.
    pub(crate) fn tick_all(&mut self, value: bool) {
        for row in self.retick().iter_mut().filter(|r| r.matches) {
            row.selected = value;
        }
    }

    pub(crate) fn invert_ticks(&mut self) {
        for row in self.retick().iter_mut().filter(|r| r.matches) {
            row.selected = !row.selected;
        }
    }

    pub(crate) fn remove_ticked(&mut self) {
        self.anchor = None;
        self.rows_mut().retain(|r| !r.included());
        self.forget_missing();
    }

    /// Drops typed names of items that are no longer listed.
    fn forget_missing(&mut self) {
        if self.manual.is_empty() {
            return;
        }
        let present: HashSet<String> = self.rows.iter().map(|r| fold_path(&r.item.path)).collect();
        Arc::make_mut(&mut self.manual).retain(|path, _| present.contains(path));
    }

    /// Starts typing the new name of a row.
    pub(crate) fn edit_name(&mut self, row: usize) {
        self.finish_edit(true);
        // Without a preview there is no new name to start from.
        if self.busy.is_some() || self.rule_error.is_some() || row >= self.rows.len() {
            return;
        }
        if !self.rows[row].selected {
            self.tick(&[row], true);
        }
        self.picked = None;
        self.anchor = Some(row);
        self.editing = Some(Editing {
            row,
            text: None,
            focused: false,
        });
    }

    /// Stops typing a name, taking it over or leaving things as they were.
    pub(crate) fn finish_edit(&mut self, keep: bool) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let Some(text) = editing.text.filter(|_| keep) else {
            return;
        };
        let shown = self.preview.as_ref().and_then(|p| {
            let entry = (*p.entry_of_row.get(editing.row)?)?;
            Some(p.plan.entries.get(entry)?.new_name.as_str())
        });
        if shown != Some(text.as_str()) {
            self.set_name(editing.row, &text);
        }
    }

    /// Gives a row a name of its own, whatever the rules say. An empty one
    /// hands it back to the rules.
    pub fn set_name(&mut self, row: usize, name: &str) {
        let Some(row) = self.rows.get(row) else {
            return;
        };
        let key = fold_path(&row.item.path);
        let manual = Arc::make_mut(&mut self.manual);
        if name.trim().is_empty() {
            manual.remove(&key);
        } else {
            manual.insert(key, name.to_string());
        }
        self.touch();
    }

    pub(crate) fn is_manual(&self, row: usize) -> bool {
        !self.manual.is_empty()
            && self
                .rows
                .get(row)
                .is_some_and(|r| self.manual.contains_key(&fold_path(&r.item.path)))
    }

    pub(crate) fn clear_names(&mut self) {
        self.editing = None;
        self.manual = Arc::default();
        self.touch();
    }

    /// Opens the window with the rules behind the names typed by hand.
    pub(crate) fn request_guess(&mut self) {
        self.finish_edit(true);
        if self.manual.is_empty() || self.busy.is_some() {
            return;
        }
        self.stop_guessing();
        self.guess_cancel = Arc::default();
        self.guess_generation += 1;
        self.worker.guess(
            self.guess_generation,
            self.rows.clone(),
            self.manual.clone(),
            self.guess_cancel.clone(),
        );
        self.dialog = Some(Dialog::Guess {
            result: None,
            chosen: 0,
        });
    }

    pub(crate) fn stop_guessing(&mut self) {
        self.guess_cancel.store(true, Ordering::Relaxed);
    }

    /// Puts the rules worked out in place of the current ones and of the names
    /// typed by hand. This only changes the preview.
    pub(crate) fn use_guess(&mut self, rules: Vec<Rule>) {
        self.use_rules(rules, self.text().guess_used.to_string());
        self.manual = Arc::default();
    }

    /// Applies the rules read from an instruction. This only changes the preview.
    pub(crate) fn use_command(&mut self, rules: Vec<Rule>, add: bool) {
        if rules.is_empty() {
            return;
        }
        let mut all = arrange(rules);
        if add {
            let more = std::mem::replace(&mut all, self.rules.clone());
            for rule in more {
                cards::place(&mut all, rule);
            }
        }
        self.use_rules(all, self.text().command_used.to_string());
    }

    /// Whether the rename button may be used.
    pub(crate) fn can_rename(&self) -> bool {
        self.busy.is_none()
            && self.loading.is_none()
            && self
                .preview()
                .is_some_and(|p| p.plan.errors() == 0 && p.plan.changes() > 0)
    }

    pub(crate) fn request_rename(&mut self) {
        if self.editing.is_some() {
            // The name being typed belongs to the plan.
            self.finish_edit(true);
            self.rename_due = self.dirty;
        }
        if !self.can_rename() {
            return;
        }
        let job = Job::Prepare {
            rows: self.rows.clone(),
            source: self.source(),
            manual: self.manual.clone(),
        };
        self.start(BusyKind::Check, job);
    }

    pub(crate) fn execute(&mut self, requests: Vec<RenameRequest>) {
        self.start(BusyKind::Rename, Job::Execute { requests });
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.busy.is_none() && self.loading.is_none() && self.undoable.is_some()
    }

    /// Opens the undo preview of the newest batch.
    pub(crate) fn undo_last(&mut self) {
        if self.can_undo()
            && let Some(journal) = self.undoable.clone()
        {
            self.inspect(journal, false);
        }
    }

    pub(crate) fn open_history(&mut self) {
        self.worker.send(Job::History);
        self.dialog = Some(Dialog::History(Vec::new()));
    }

    pub(crate) fn inspect(&mut self, journal: PathBuf, force: bool) {
        self.worker.send(Job::Inspect { journal, force });
    }

    pub(crate) fn restore(&mut self, journal: PathBuf, force: bool) {
        self.start(BusyKind::Restore, Job::Restore { journal, force });
    }

    pub(crate) fn sort_by(&mut self, key: SortKey) {
        let reverse = matches!(self.sort, Some((current, false)) if current == key);
        self.sort = Some((key, reverse));
        self.arranged = false;
        self.apply_sort();
    }

    /// Moves an item in front of another one, or to the end. From now on the
    /// order of the list is the user's own.
    pub fn move_row(&mut self, from: usize, before: usize) {
        let count = self.rows.len();
        if from >= count || self.busy.is_some() || before == from || before == from + 1 {
            return;
        }
        let rows = self.rows_mut();
        let row = rows.remove(from);
        let at = if before > from { before - 1 } else { before };
        rows.insert(at.min(count - 1), row);
        self.sort = None;
        self.arranged = true;
        self.anchor = None;
    }

    fn apply_sort(&mut self) {
        let Some((key, reverse)) = self.sort else {
            return;
        };
        self.anchor = None;
        self.rows_mut().sort_by(|a, b| {
            let (a, b) = (&a.item, &b.item);
            let order = match key {
                SortKey::Name => natural_cmp(&a.name, &b.name),
                SortKey::Folder => {
                    natural_cmp(&a.parent().to_string_lossy(), &b.parent().to_string_lossy())
                        .then_with(|| natural_cmp(&a.name, &b.name))
                }
                SortKey::Modified => a.modified.cmp(&b.modified),
                SortKey::Size => a.size.cmp(&b.size),
            };
            if reverse { order.reverse() } else { order }
        });
    }

    pub(crate) fn deselect_problems(&mut self) {
        let Some(preview) = self.preview() else {
            return;
        };
        let problems: Vec<usize> = preview
            .entry_of_row
            .iter()
            .enumerate()
            .filter_map(|(row, entry)| {
                let entry = &preview.plan.entries[(*entry)?];
                (entry.severity() == Some(rn_safety::Severity::Error)).then_some(row)
            })
            .collect();
        self.tick(&problems, false);
    }

    /// Asks for a new preview if the list or the rules changed.
    pub(crate) fn send_preview(&mut self) {
        if !self.dirty || self.busy.is_some() {
            return;
        }
        self.dirty = false;
        self.generation += 1;
        self.worker.send(Job::Preview {
            generation: self.generation,
            rows: self.rows.clone(),
            source: self.source(),
            manual: self.manual.clone(),
        });
    }

    /// Studies the names again if the list changed. Only the smart mode shows
    /// the result, so the others do not spend time on it.
    pub(crate) fn send_study(&mut self) {
        if !self.study.due
            || self.settings.mode != Mode::Smart
            || self.busy.is_some()
            || self.loading.is_some()
        {
            return;
        }
        let study = &mut self.study;
        study.cancel.store(true, Ordering::Relaxed);
        study.cancel = Arc::default();
        study.generation += 1;
        study.due = false;
        study.running = true;
        self.worker
            .study(study.generation, self.rows.clone(), study.cancel.clone());
    }

    /// Whether all of these rules are in effect.
    pub(crate) fn uses(&self, rules: &[Rule]) -> bool {
        rules
            .iter()
            .all(|r| cards::position_of(&self.rules, r).is_some())
    }

    /// Switches a tool or suggestion on or off.
    pub(crate) fn set_use(&mut self, rules: &[Rule], on: bool) {
        for rule in rules {
            if on {
                cards::place(&mut self.rules, rule.clone());
            } else {
                cards::withdraw(&mut self.rules, rule);
            }
        }
        self.touch();
    }

    /// Applies an edit made to the selected text to every ticked item. A
    /// selection in the original name acts before the other rules, one in the
    /// new name after them.
    pub(crate) fn apply_pick(&mut self, picked: &Picked, edit: &Edit) {
        let is_dir = self.rows.get(picked.row).is_some_and(|r| r.item.is_dir);
        let range = picked.range.clone();
        let Some(rules) = rules_for(&picked.name, is_dir, range, edit, self.pick_how) else {
            return;
        };
        if self.pick_all {
            self.tick_all(true);
        }
        if picked.in_new {
            cards::append(&mut self.rules, rules);
        } else {
            cards::prepend(&mut self.rules, rules);
        }
        self.picked = None;
        self.touch();
    }

    pub(crate) fn drain_events(&mut self) {
        while let Some(event) = self.worker.try_event() {
            self.handle(event);
        }
    }

    fn handle(&mut self, event: Event) {
        let text = self.text();
        match event {
            Event::Progress { done, total } => {
                if let Some(busy) = &mut self.busy {
                    busy.done = done;
                    busy.total = total;
                }
            }
            Event::Scanned {
                items,
                errors,
                truncated,
            } => {
                self.busy = None;
                let present: HashSet<String> =
                    self.rows.iter().map(|r| fold_path(&r.item.path)).collect();
                let filter = NameFilter::new(&self.mask);
                let new: Vec<Row> = items
                    .into_iter()
                    .filter(|i| !present.contains(&fold_path(&i.path)))
                    .map(|item| Row {
                        matches: filter.matches(&item.name),
                        ..Row::new(item)
                    })
                    .collect();
                let mut message = format!("{} {}", text.added_count, new.len());
                if !errors.is_empty() {
                    message.push_str(&format!("　{} {}", text.scan_errors, errors.len()));
                }
                if truncated {
                    message.push('　');
                    message.push_str(text.truncated);
                }
                self.notice = Some((message, !errors.is_empty() || truncated));
                self.rows_mut().extend(new);
                self.apply_sort();
            }
            Event::FolderProgress { generation, found } => {
                if let Some(loading) = &mut self.loading
                    && loading.generation == generation
                {
                    loading.found = found;
                }
            }
            Event::FolderLoaded {
                generation,
                folder,
                result,
            } => self.folder_loaded(generation, folder, result),
            Event::Children { folder, result } => self.tree.loaded(&folder, result),
            Event::Previewed { generation, result } => {
                // Out of date if the list or the rules changed since it was
                // asked for; the next one is about to be requested.
                if generation != self.generation || self.dirty {
                    return;
                }
                self.previewed = generation;
                match result {
                    Ok(preview) => {
                        self.preview = Some(preview);
                        self.rule_error = None;
                    }
                    Err(error) => {
                        self.preview = None;
                        self.rule_error = Some(error);
                    }
                }
                if std::mem::take(&mut self.rename_due) {
                    self.request_rename();
                }
            }
            Event::Guessed { generation, result } => {
                if generation == self.guess_generation
                    && let Some(Dialog::Guess { result: shown, .. }) = &mut self.dialog
                {
                    *shown = Some(result);
                }
            }
            Event::Studied { generation, result } => {
                if generation == self.study.generation {
                    self.study.running = false;
                    self.study.result = result;
                }
            }
            Event::Prepared(result) => {
                self.busy = None;
                match result {
                    Ok(preview) => {
                        if preview.plan.requests().is_some() {
                            self.dialog = Some(Dialog::Confirm(Box::new(preview)));
                        } else {
                            // The full check found something the preview did not.
                            // The status bar says so for as long as it is true.
                            self.preview = Some(preview);
                        }
                    }
                    Err(error) => self.rule_error = Some(error),
                }
            }
            Event::Executed { result, items } => {
                self.busy = None;
                self.executed(result, items);
            }
            Event::History(result) => {
                let checking = std::mem::take(&mut self.checking_for_recovery);
                match result {
                    Ok(list) => {
                        self.undoable = list
                            .iter()
                            .find(|s| s.status.can_restore() && !s.in_use)
                            .map(|s| s.path.clone());
                        if matches!(self.dialog, Some(Dialog::History(_))) {
                            self.dialog = Some(Dialog::History(list));
                        } else if checking {
                            let unfinished: Vec<Summary> = list
                                .into_iter()
                                .filter(|s| s.status.is_unfinished() && !s.in_use)
                                .collect();
                            if !unfinished.is_empty() {
                                self.dialog = Some(Dialog::Recovery(unfinished));
                            }
                        }
                    }
                    Err(error) => {
                        self.notice = Some((format!("{} {error}", text.file_error), true));
                    }
                }
            }
            Event::Inspected {
                journal,
                force,
                result,
            } => match result {
                Ok((created_ms, report)) => {
                    self.dialog = Some(Dialog::Inspect {
                        journal,
                        force,
                        created_ms,
                        report,
                    });
                }
                Err(error) => {
                    self.notice = Some((format!("{} {error}", text.file_error), true));
                }
            },
            Event::Restored { result, items } => {
                self.busy = None;
                match result {
                    Ok(report) => {
                        let remap = Remap::after_restore(&items);
                        refresh_rows(self.rows_mut(), &remap, true);
                        self.follow(&remap);
                        let language = self.language();
                        let mut lines =
                            vec![format!("{} {}", text.restored_count, report.restored)];
                        for problem in &report.problems {
                            lines.push(format!(
                                "{}：{}",
                                problem.path.display(),
                                problem_text(language, &problem.kind)
                            ));
                        }
                        self.dialog = Some(Dialog::Result(ResultInfo {
                            headline: text.restore_done.to_string(),
                            lines,
                            undo: None,
                        }));
                    }
                    Err(error) => {
                        self.notice = Some((format!("{} {error}", text.file_error), true));
                    }
                }
                self.worker.send(Job::History);
            }
            Event::Failed(message) => {
                self.busy = None;
                self.checking_for_recovery = false;
                self.notice = Some((format!("{} {message}", text.reason), true));
            }
        }
    }

    fn folder_loaded(
        &mut self,
        generation: u64,
        folder: PathBuf,
        result: Result<Listing, LoadError>,
    ) {
        // An abandoned folder may still report.
        let Some(loading) = self.loading.take_if(|l| l.generation == generation) else {
            return;
        };
        let text = self.text();
        let listing = match result {
            Ok(listing) => listing,
            Err(LoadError::Link) => {
                self.list_error = Some(text.link_not_entered.to_string());
                return;
            }
            Err(LoadError::Failed(error)) => {
                self.list_error = Some(format!("{} {error}", text.cannot_read));
                return;
            }
        };
        if self.folder.as_ref() != Some(&folder) {
            // A file's path was given: this is the folder that holds it.
            self.path_text = display(&folder);
            self.folder = Some(folder.clone());
            self.reveal(&folder, None);
        }
        let filter = NameFilter::new(&self.mask);
        *self.rows_mut() = listing
            .items
            .into_iter()
            .map(|item| Row {
                selected: !loading.unticked.contains(&fold_path(&item.path)),
                matches: filter.matches(&item.name),
                item,
            })
            .collect();
        if !loading.order.is_empty() {
            let places: std::collections::HashMap<&String, usize> =
                loading.order.iter().zip(0..).collect();
            // New items go to the end.
            self.rows_mut().sort_by_key(|row| {
                let place = places.get(&fold_path(&row.item.path));
                place.copied().unwrap_or(usize::MAX)
            });
        }
        self.apply_sort();
        self.forget_missing();
        let mut problems = Vec::new();
        if listing.errors > 0 {
            problems.push(format!("{} {}", text.scan_errors, listing.errors));
        }
        if listing.truncated {
            problems.push(text.truncated.to_string());
        }
        if !problems.is_empty() {
            self.notice = Some((problems.join("　"), true));
        }
        self.remember(folder);
    }

    fn remember(&mut self, folder: PathBuf) {
        if self.settings.recent_folders.first() != Some(&folder)
            || self.settings.last_folder.as_ref() != Some(&folder)
        {
            self.settings.visited(&folder);
            self.save_settings();
        }
    }

    /// Keeps the folder, path bar and tree on folders a batch renamed.
    fn follow(&mut self, remap: &Remap) {
        if let Some(folder) = &self.folder {
            let now = remap.apply(folder);
            if now != *folder {
                self.path_text = display(&now);
                self.folder = Some(now.clone());
                self.remember(now);
            }
        }
        for path in self.tree.follow(|p| remap.apply(p)) {
            self.worker.list_children(path);
        }
    }

    fn executed(
        &mut self,
        result: Result<rn_journal::Report, ExecuteError>,
        items: Vec<rn_journal::JournalItem>,
    ) {
        let text = self.text();
        let language = self.language();
        let info = match result {
            Ok(report) => match report.outcome {
                Outcome::Completed => {
                    let remap = Remap::after_rename(&items);
                    refresh_rows(self.rows_mut(), &remap, false);
                    self.follow(&remap);
                    if self.csv.is_none() {
                        self.book.used_rules(configured(&self.rules));
                        self.save_book();
                    }
                    self.csv = None;
                    self.manual = Arc::default();
                    ResultInfo {
                        headline: text.result_done.to_string(),
                        lines: vec![format!("{} {}", text.renamed_count, report.renamed)],
                        undo: Some(report.journal),
                    }
                }
                Outcome::RolledBack { reason, cancelled } => ResultInfo {
                    headline: if cancelled {
                        text.result_cancelled
                    } else {
                        text.result_rolled_back
                    }
                    .to_string(),
                    lines: if cancelled {
                        Vec::new()
                    } else {
                        vec![format!("{} {reason}", text.reason)]
                    },
                    undo: None,
                },
                Outcome::NeedsRecovery { reason, problems } => {
                    let mut lines = vec![format!("{} {reason}", text.reason)];
                    lines.extend(problems.iter().map(|p| {
                        format!("{}：{}", p.path.display(), problem_text(language, &p.kind))
                    }));
                    ResultInfo {
                        headline: text.result_recovery.to_string(),
                        lines,
                        undo: Some(report.journal),
                    }
                }
            },
            Err(ExecuteError::SourceChanged(path)) => ResultInfo {
                headline: text.source_changed.to_string(),
                lines: vec![path.display().to_string()],
                undo: None,
            },
            Err(ExecuteError::Journal(error)) => ResultInfo {
                headline: text.journal_failed.to_string(),
                lines: vec![error.to_string()],
                undo: None,
            },
            Err(ExecuteError::Nothing) => return,
        };
        self.dialog = Some(Dialog::Result(info));
        self.touch();
        self.worker.send(Job::History);
    }

    /// Puts other rules in place of all the current ones, which can be brought
    /// back.
    pub(crate) fn replace_rules(&mut self, mut rules: Vec<Rule>) {
        const KEPT: usize = 30;
        ensure_cards(&mut rules);
        if rules == self.rules {
            return;
        }
        let before = std::mem::replace(&mut self.rules, rules);
        self.rules_before.push((before, self.manual.clone()));
        if self.rules_before.len() > KEPT {
            self.rules_before.remove(0);
        }
        self.blocks.select(None);
        self.touch();
    }

    /// Like `replace_rules`, also in place of a table, and says so.
    pub(crate) fn use_rules(&mut self, rules: Vec<Rule>, message: String) {
        self.replace_rules(rules);
        self.close_csv();
        self.notice = Some((message, false));
    }

    pub(crate) fn close_csv(&mut self) {
        self.csv = None;
        self.touch();
    }

    pub(crate) fn can_bring_back_rules(&self) -> bool {
        !self.rules_before.is_empty()
    }

    pub(crate) fn bring_back_rules(&mut self) {
        if let Some((rules, manual)) = self.rules_before.pop() {
            self.rules = rules;
            // Names typed since then are not given up.
            if self.manual.is_empty() {
                self.manual = manual;
                self.forget_missing();
            }
            self.blocks.select(None);
            self.touch();
        }
    }

    pub(crate) fn load_preset(&mut self, preset: &Preset) {
        let message = format!("{} {}", self.text().recipe_loaded, preset.name);
        self.use_rules(preset.rules.clone(), message);
    }

    /// Switches every rule off and empties the cards.
    pub(crate) fn reset_rules(&mut self) {
        self.replace_rules(default_rules());
    }

    /// Moves a rule in front of another one, or to the end.
    pub(crate) fn move_rule(&mut self, from: usize, before: usize) {
        if from < self.rules.len() && before != from && before != from + 1 {
            let rule = self.rules.remove(from);
            let at = if before > from { before - 1 } else { before };
            self.rules.insert(at.min(self.rules.len()), rule);
            self.touch();
        }
    }

    pub(crate) fn toggle_favourite_folder(&mut self) {
        if let Some(folder) = self.folder.clone() {
            self.settings.toggle_favourite(&folder);
            self.save_settings();
        }
    }

    /// Opens the block editor on the template rule at this place in the list.
    pub(crate) fn show_blocks(&mut self, at: usize) {
        self.blocks.rule = template_number(&self.rules, at);
        self.blocks.select(None);
        if !self.settings.show_blocks {
            self.settings.show_blocks = true;
            self.save_settings();
        }
    }

    pub(crate) fn refresh_recipes(&mut self) {
        self.recipes = self.book.list(&self.data, self.language());
    }

    fn save_book(&mut self) {
        if let Err(error) = self.book.save(&self.data) {
            self.notice = Some((format!("{} {error}", self.text().file_error), true));
        }
        self.refresh_recipes();
    }

    /// Applies a recipe, first asking for what it leaves open.
    pub(crate) fn use_recipe(&mut self, id: &str) {
        let Some(recipe) = self.recipes.iter().find(|r| r.id == id) else {
            return;
        };
        let preset = recipe.preset.clone();
        self.book.used(id);
        self.save_book();
        let values = blanks(&preset.rules);
        if values.is_empty() {
            self.load_preset(&preset);
        } else {
            self.dialog = Some(Dialog::FillRecipe { preset, values });
        }
    }

    pub(crate) fn load_filled(&mut self, preset: &Preset, values: &[(String, String)]) {
        let mut filled = preset.clone();
        fill_blanks(&mut filled.rules, values);
        self.load_preset(&filled);
    }

    pub(crate) fn toggle_favourite(&mut self, id: &str) {
        self.book.toggle_favourite(id);
        self.save_book();
    }

    pub(crate) fn move_recipe(&mut self, at: usize, by: isize) {
        let mut ids: Vec<String> = self.recipes.iter().map(|r| r.id.clone()).collect();
        if let Some(to) = at.checked_add_signed(by).filter(|&to| to < ids.len()) {
            ids.swap(at, to);
            self.book.set_order(ids);
            self.save_book();
        }
    }

    pub(crate) fn copy_recipe(&mut self, recipe: &Recipe) {
        let name = format!("{} {}", recipe.preset.name, self.text().recipe_copy_suffix);
        let copy = recipe.preset.clone().renamed(&name);
        self.add_recipe(&copy);
    }

    fn add_recipe(&mut self, preset: &Preset) {
        let text = self.text();
        self.notice = Some(match save_as_new(&self.data, preset) {
            Ok(name) => (format!("{} {name}", text.recipe_saved), false),
            Err(error) => (format!("{} {error}", text.file_error), true),
        });
        self.refresh_recipes();
    }

    /// Takes a recipe of the user's off the list. Its file is kept.
    pub(crate) fn remove_recipe(&mut self, recipe: &Recipe) {
        let text = self.text();
        let name = &recipe.preset.name;
        match retire_preset(&self.data, name) {
            Ok(()) => {
                self.notice = Some((format!("{} {name}", text.recipe_removed), false));
                self.book.forget(&recipe.id);
                self.save_book();
            }
            Err(error) => {
                self.notice = Some((format!("{} {error}", text.file_error), true));
            }
        }
    }

    pub(crate) fn save_recipe(&mut self, form: &RecipeForm) -> Result<(), &'static str> {
        let text = self.text();
        let rules = if form.use_current {
            configured(&self.rules)
        } else {
            form.rules.clone()
        };
        let preset = Preset::new(form.name.trim(), rules).described(&form.description);
        let old = form.original.as_deref();
        let same = old.is_some_and(|old| fold_name(old) == fold_name(&preset.name));
        match save_preset(&self.data, &preset, form.overwrite || same) {
            Ok(()) => {}
            Err(PresetError::Exists) => return Err(text.recipe_exists),
            Err(PresetError::BadName) => return Err(text.recipe_bad_name),
            Err(PresetError::Io(_) | PresetError::Invalid(_)) => return Err(text.file_error),
        }
        if let Some(old) = old {
            if !same && retire_preset(&self.data, old).is_err() {
                return Err(text.file_error);
            }
            self.book.renamed(&own_id(old), &own_id(&preset.name));
        }
        self.notice = Some((format!("{} {}", text.recipe_saved, preset.name), false));
        self.save_book();
        Ok(())
    }

    /// Adds the recipes in a file to the list. A single one is applied too, as
    /// importing has always done.
    pub fn import_recipes(&mut self, path: &Path) {
        let text = self.text();
        let presets = match read_collection(path) {
            Ok(presets) => presets,
            Err(error) => {
                self.notice = Some((format!("{} {error}", text.recipe_invalid), true));
                return;
            }
        };
        let mut added = 0;
        let mut last = None;
        for preset in &presets {
            // The same file again changes nothing.
            let known = self
                .recipes
                .iter()
                .find(|r| !r.built_in && r.preset == *preset)
                .map(|r| r.preset.name.clone());
            let name = match known {
                Some(name) => name,
                None => match save_as_new(&self.data, preset) {
                    Ok(name) => {
                        added += 1;
                        name
                    }
                    Err(error) => {
                        self.notice = Some((format!("{} {error}", text.file_error), true));
                        self.refresh_recipes();
                        return;
                    }
                },
            };
            last = Some(own_id(&name));
        }
        self.refresh_recipes();
        self.notice = Some((format!("{} {added}", text.recipes_added), false));
        if let ([_], Some(id)) = (presets.as_slice(), last) {
            self.dialog = None;
            self.use_recipe(&id);
        }
    }

    pub fn load_csv(&mut self, path: &Path) {
        let text = self.text();
        match CsvMapping::read(path) {
            Ok(mapping) => {
                self.notice = Some((format!("{} {}", text.csv_loaded, mapping.len()), false));
                self.csv = Some(Arc::new(mapping));
                self.touch();
            }
            Err(error) => {
                let message = match error {
                    CsvError::Io(e) => format!("{} {e}", text.file_error),
                    CsvError::NotUtf8 => text.csv_not_utf8.to_string(),
                    CsvError::BadRow(line) => format!("{} {line}", text.csv_bad_row),
                    CsvError::Conflict(line) => format!("{} {line}", text.csv_conflict),
                    CsvError::Empty => text.csv_empty.to_string(),
                };
                self.notice = Some((message, true));
            }
        }
    }

    fn preview_records(&self) -> Vec<CsvRecord> {
        let language = self.language();
        let text = self.text();
        let preview = self.preview.as_ref();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.matches)
            .map(|(i, row)| {
                let entry = preview.and_then(|p| {
                    let index = (*p.entry_of_row.get(i)?)?;
                    p.plan.entries.get(index)
                });
                let (new, status) = match entry {
                    Some(e) if e.issues.is_empty() => (
                        e.new_name.clone(),
                        if e.changed() {
                            text.ready
                        } else {
                            text.unchanged
                        }
                        .to_string(),
                    ),
                    Some(e) => (
                        e.new_name.clone(),
                        e.issues
                            .iter()
                            .map(|i| issue_text(language, i))
                            .collect::<Vec<_>>()
                            .join("; "),
                    ),
                    None => (row.item.name.clone(), text.skipped.to_string()),
                };
                CsvRecord {
                    folder: row.item.parent().to_string_lossy().into_owned(),
                    original: row.item.name.clone(),
                    new,
                    status,
                }
            })
            .collect()
    }

    fn report_export(&mut self, path: &Path, result: std::io::Result<()>) {
        let text = self.text();
        self.notice = Some(match result {
            Ok(()) => (format!("{} {}", text.exported, path.display()), false),
            Err(error) => (format!("{} {error}", text.file_error), true),
        });
    }

    pub(crate) fn perform(&mut self, action: Action, frame: &eframe::Frame) {
        let dialog = || rfd::FileDialog::new().set_parent(frame);
        match action {
            Action::OpenFolder => {
                let mut chooser = dialog();
                if let Some(folder) = &self.folder {
                    chooser = chooser.set_directory(folder);
                }
                if let Some(folder) = chooser.pick_folder() {
                    self.open_folder(folder);
                }
            }
            Action::PickFiles => {
                if let Some(paths) = dialog().pick_files() {
                    self.add_paths(paths, false);
                }
            }
            Action::AddFolderContents => {
                if let Some(paths) = dialog().pick_folders() {
                    self.add_paths(paths, false);
                }
            }
            Action::ImportRecipes => {
                if let Some(path) = dialog().add_filter("JSON", &["json"]).pick_file() {
                    self.import_recipes(&path);
                }
            }
            Action::ExportRecipes(id) => {
                let chosen: Vec<Preset> = self
                    .recipes
                    .iter()
                    .filter(|r| match &id {
                        Some(id) => r.id == *id,
                        None => !r.built_in,
                    })
                    .map(|r| r.preset.clone())
                    .collect();
                let file = match (&id, chosen.as_slice()) {
                    (Some(_), [one]) => format!("{}.preset.json", one.name),
                    _ => "recipes.json".to_string(),
                };
                let Some(path) = dialog()
                    .add_filter("JSON", &["json"])
                    .set_file_name(file)
                    .save_file()
                else {
                    return;
                };
                let result = match (&id, chosen.as_slice()) {
                    (Some(_), [one]) => write_preset(&path, one),
                    _ => write_collection(&path, &chosen),
                };
                self.report_export(&path, result.map_err(std::io::Error::other));
            }
            Action::ExportRules => {
                let Some(path) = dialog()
                    .add_filter("JSON", &["json"])
                    .set_file_name("rules.preset.json")
                    .save_file()
                else {
                    return;
                };
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().replace(".preset.json", ""))
                    .unwrap_or_default();
                let preset = Preset::new(&name, configured(&self.rules));
                let result = write_preset(&path, &preset);
                self.report_export(&path, result.map_err(std::io::Error::other));
            }
            Action::ImportCsv => {
                if let Some(path) = dialog().add_filter("CSV", &["csv"]).pick_file() {
                    self.load_csv(&path);
                }
            }
            Action::ExportCsv => {
                let Some(path) = dialog()
                    .add_filter("CSV", &["csv"])
                    .set_file_name("rename-preview.csv")
                    .save_file()
                else {
                    return;
                };
                let result = write_csv(&path, &self.preview_records());
                self.report_export(&path, result);
            }
            Action::ExportLog(journal) => {
                let Some(path) = dialog()
                    .add_filter("CSV", &["csv"])
                    .set_file_name("rename-log.csv")
                    .save_file()
                else {
                    return;
                };
                let language = self.language();
                let result = load(&journal).and_then(|j| {
                    let records: Vec<CsvRecord> = j
                        .items
                        .iter()
                        .map(|item| CsvRecord {
                            folder: item.folder.clone(),
                            original: item.old.clone(),
                            new: item.new.clone(),
                            status: status_text(language, j.status).to_string(),
                        })
                        .collect();
                    write_csv(&path, &records)
                });
                self.report_export(&path, result);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_and_pasted_paths() {
        let typed = |text: &str| typed_path(text, Some(Path::new(r"C:\base"))).map(|p| display(&p));
        assert_eq!(typed(r#"  "C:\a b\c"  "#).as_deref(), Some(r"C:\a b\c"));
        assert_eq!(typed("C:/a/b").as_deref(), Some(r"C:\a\b"));
        assert_eq!(typed("d:").as_deref(), Some(r"d:\"));
        assert_eq!(typed(r"sub\x").as_deref(), Some(r"C:\base\sub\x"));
        assert_eq!(typed(".."), Some(r"C:\".to_string()));
        assert_eq!(typed(r#""""#), None);
        let windows = std::env::var("SystemRoot").unwrap();
        assert_eq!(
            typed(r"%SystemRoot%\x").as_deref(),
            Some(format!(r"{windows}\x").as_str())
        );
    }
}
