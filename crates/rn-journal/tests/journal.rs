use std::cell::Cell;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rn_fs::testing::Sandbox;
use rn_fs::{Probe, item_from_path, rename_no_replace};
use rn_journal::{
    Disk, ExecuteError, FileSystem, Outcome, ProblemKind, Report, Status, execute, list, load,
    preview_restore, restore,
};
use rn_safety::{Check, Proposal, Protection, RenameRequest, check};

type Renames<'a> = &'a [(&'a str, &'a str)];

fn requests(sandbox: &Sandbox, renames: Renames) -> Vec<RenameRequest> {
    let proposals = renames
        .iter()
        .map(|(source, new_name)| Proposal {
            item: item_from_path(&sandbox.path(source)).unwrap(),
            new_name: Ok(new_name.to_string()),
        })
        .collect();
    let plan = check(proposals, &Protection::default(), Check::Full);
    plan.requests()
        .unwrap_or_else(|| panic!("plan has errors: {:?}", plan.entries))
}

fn journals(sandbox: &Sandbox) -> PathBuf {
    sandbox.path("journals")
}

fn run_on(fs: &dyn FileSystem, sandbox: &Sandbox, requests: &[RenameRequest]) -> Report {
    execute(
        fs,
        &journals(sandbox),
        requests,
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
    .expect("execute")
}

fn run(sandbox: &Sandbox, renames: Renames) -> Report {
    let report = run_on(&Disk, sandbox, &requests(sandbox, renames));
    assert!(matches!(report.outcome, Outcome::Completed), "{report:?}");
    report
}

fn undo(report: &Report) {
    let result = restore(&Disk, &report.journal, false, &mut |_, _| {}).expect("undo");
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(load(&report.journal).unwrap().status, Status::Undone);
}

/// A tree that needs every mechanism: a swap, a three-cycle, a chain, a case
/// change, and folders renamed together with their content.
fn scenario(label: &str) -> Sandbox {
    let sandbox = Sandbox::new(label);
    for name in [
        "w/swap1",
        "w/swap2",
        "w/c1",
        "w/c2",
        "w/c3",
        "w/h1",
        "w/h2",
        "w/lower",
        "w/dir/one",
        "w/dir/two",
        "w/dir/sub/deep",
        "w/other/x",
    ] {
        sandbox.file(name, name);
    }
    sandbox
}

const SCENARIO: Renames<'static> = &[
    ("w/swap1", "swap2"),
    ("w/swap2", "swap1"),
    ("w/c1", "c2"),
    ("w/c2", "c3"),
    ("w/c3", "c1"),
    ("w/h1", "h2"),
    ("w/h2", "h3"),
    ("w/lower", "LOWER"),
    ("w/dir", "other"),
    ("w/other", "dir"),
    ("w/dir/one", "two"),
    ("w/dir/two", "one"),
    ("w/dir/sub", "SUB2"),
    ("w/dir/sub/deep", "deeper"),
];

#[test]
fn paths_far_beyond_260_characters_are_renamed_and_undone() {
    let sandbox = Sandbox::new("journal-long");
    let deep = ["d".repeat(100), "e".repeat(100), "f".repeat(100)].join("/");
    let file = format!("w/{deep}/超長路徑.txt");
    sandbox.file(&file, "content");
    assert!(sandbox.path(&file).as_os_str().len() > 300);
    let report = run(&sandbox, &[(file.as_str(), "改名後.txt")]);
    assert_eq!(sandbox.read(&format!("w/{deep}/改名後.txt")), "content");
    undo(&report);
    assert_eq!(sandbox.read(&file), "content");
}

/// Every file under the sandbox's `w`, with its content.
fn snapshot(sandbox: &Sandbox) -> Vec<(String, String)> {
    fn walk(sandbox: &Sandbox, relative: &str, out: &mut Vec<(String, String)>) {
        for name in sandbox.names(relative) {
            let child = format!("{relative}/{name}");
            if sandbox.path(&child).is_dir() {
                out.push((child.clone(), String::new()));
                walk(sandbox, &child, out);
            } else {
                out.push((child.clone(), sandbox.read(&child)));
            }
        }
    }
    let mut out = Vec::new();
    walk(sandbox, "w", &mut out);
    out
}

#[test]
fn complex_batch_and_undo() {
    let sandbox = scenario("complex");
    let before = snapshot(&sandbox);
    let report = run(&sandbox, SCENARIO);
    assert_eq!(report.renamed, SCENARIO.len());

    assert_eq!(sandbox.read("w/swap1"), "w/swap2");
    assert_eq!(sandbox.read("w/swap2"), "w/swap1");
    assert_eq!(sandbox.read("w/c2"), "w/c1");
    assert_eq!(sandbox.read("w/h3"), "w/h2");
    assert!(sandbox.names("w").contains(&"LOWER".to_string()));
    assert_eq!(sandbox.read("w/other/two"), "w/dir/one");
    assert_eq!(sandbox.read("w/other/one"), "w/dir/two");
    assert_eq!(sandbox.read("w/other/SUB2/deeper"), "w/dir/sub/deep");
    assert_eq!(sandbox.read("w/dir/x"), "w/other/x");
    assert!(
        !snapshot(&sandbox).iter().any(|(p, _)| p.contains(".rn~")),
        "temporary names must not remain"
    );

    undo(&report);
    assert_eq!(snapshot(&sandbox), before);
}

/// Counts renames and misbehaves at the chosen one.
struct Faulty {
    at: usize,
    panic: bool,
    calls: Cell<usize>,
}

impl Faulty {
    fn new(at: usize, panic: bool) -> Faulty {
        Faulty {
            at,
            panic,
            calls: Cell::new(0),
        }
    }
}

impl FileSystem for Faulty {
    fn probe(&self, path: &Path) -> io::Result<Option<Probe>> {
        Disk.probe(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.calls.set(self.calls.get() + 1);
        if self.calls.get() == self.at {
            if self.panic {
                panic!("simulated crash");
            }
            return Err(io::Error::other("simulated failure"));
        }
        Disk.rename(from, to)
    }
}

/// Number of individual renames the scenario takes.
fn scenario_steps() -> usize {
    let sandbox = scenario("count");
    let fs = Faulty::new(usize::MAX, false);
    run_on(&fs, &sandbox, &requests(&sandbox, SCENARIO));
    fs.calls.get()
}

#[test]
fn a_failure_at_any_step_rolls_everything_back() {
    for step in 1..=scenario_steps() {
        let sandbox = scenario("failure");
        let before = snapshot(&sandbox);
        let report = run_on(
            &Faulty::new(step, false),
            &sandbox,
            &requests(&sandbox, SCENARIO),
        );
        assert!(
            matches!(
                report.outcome,
                Outcome::RolledBack {
                    cancelled: false,
                    ..
                }
            ),
            "step {step}: {:?}",
            report.outcome
        );
        assert_eq!(snapshot(&sandbox), before, "step {step}");
        assert_eq!(load(&report.journal).unwrap().status, Status::RolledBack);
    }
}

#[test]
fn a_crash_at_any_step_can_be_recovered() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        if !info.to_string().contains("simulated crash") {
            eprintln!("{info}");
        }
    }));
    let steps = scenario_steps();
    for step in 1..=steps {
        let sandbox = scenario("crash");
        let before = snapshot(&sandbox);
        let batch = requests(&sandbox, SCENARIO);
        let crashed = catch_unwind(AssertUnwindSafe(|| {
            run_on(&Faulty::new(step, true), &sandbox, &batch)
        }));
        assert!(crashed.is_err());

        let found = list(&journals(&sandbox)).unwrap();
        assert_eq!(found.len(), 1, "step {step}");
        assert_eq!(found[0].status, Status::Interrupted);
        assert!(!found[0].in_use);

        let result = restore(&Disk, &found[0].path, false, &mut |_, _| {}).unwrap();
        assert!(
            result.problems.is_empty(),
            "step {step}: {:?}",
            result.problems
        );
        assert_eq!(snapshot(&sandbox), before, "step {step}");
        assert_eq!(load(&found[0].path).unwrap().status, Status::RolledBack);
    }
    std::panic::set_hook(hook);
}

#[test]
fn a_crash_during_undo_can_be_resumed() {
    let undo_steps = {
        let sandbox = scenario("undocount");
        let report = run(&sandbox, SCENARIO);
        let fs = Faulty::new(usize::MAX, false);
        restore(&fs, &report.journal, false, &mut |_, _| {}).unwrap();
        fs.calls.get()
    };
    for step in [1, undo_steps / 3, undo_steps / 2, undo_steps] {
        let sandbox = scenario("undocrash");
        let before = snapshot(&sandbox);
        let report = run(&sandbox, SCENARIO);
        let crashed = catch_unwind(AssertUnwindSafe(|| {
            restore(
                &Faulty::new(step, true),
                &report.journal,
                false,
                &mut |_, _| {},
            )
        }));
        assert!(crashed.is_err());
        assert_eq!(
            load(&report.journal).unwrap().status,
            Status::UndoInterrupted
        );
        let result = restore(&Disk, &report.journal, false, &mut |_, _| {}).unwrap();
        assert!(
            result.problems.is_empty(),
            "step {step}: {:?}",
            result.problems
        );
        assert_eq!(snapshot(&sandbox), before, "step {step}");
    }
}

#[test]
fn a_file_locked_after_the_preview_rolls_the_batch_back() {
    let sandbox = Sandbox::new("locked");
    sandbox.file("a", "A");
    sandbox.file("b", "B");
    let batch = requests(&sandbox, &[("a", "a2"), ("b", "b2")]);
    let _holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2) // readers and writers allowed, renaming is not
        .open(sandbox.path("b"))
        .unwrap();
    let report = run_on(&Disk, &sandbox, &batch);
    assert!(matches!(report.outcome, Outcome::RolledBack { .. }));
    assert_eq!(sandbox.names(""), ["a", "b", "journals"]);
}

#[test]
fn a_target_created_after_the_preview_is_never_overwritten() {
    let sandbox = Sandbox::new("late");
    sandbox.file("a", "A");
    sandbox.file("b", "B");
    let batch = requests(&sandbox, &[("a", "a2"), ("b", "b2")]);
    sandbox.file("b2", "precious");
    let report = run_on(&Disk, &sandbox, &batch);
    assert!(matches!(report.outcome, Outcome::RolledBack { .. }));
    assert_eq!(sandbox.read("b2"), "precious");
    assert_eq!(sandbox.read("a"), "A");
    assert_eq!(sandbox.read("b"), "B");
}

#[test]
fn cancelling_rolls_back() {
    let sandbox = Sandbox::new("cancel");
    for i in 0..20 {
        sandbox.file(&format!("w/{i:02}"), "x");
    }
    let names: Vec<(String, String)> = (0..20)
        .map(|i| (format!("w/{i:02}"), format!("n{i:02}")))
        .collect();
    let renames: Vec<(&str, &str)> = names
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let batch = requests(&sandbox, &renames);
    let before = sandbox.names("w");
    let cancel = AtomicBool::new(false);
    let report = execute(
        &Disk,
        &journals(&sandbox),
        &batch,
        &cancel,
        &mut |done, _| {
            if done == 7 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(matches!(
        report.outcome,
        Outcome::RolledBack {
            cancelled: true,
            ..
        }
    ));
    assert_eq!(sandbox.names("w"), before);
}

#[test]
fn a_changed_source_is_refused_before_anything_happens() {
    let sandbox = Sandbox::new("changed");
    sandbox.file("a", "A");
    let batch = requests(&sandbox, &[("a", "b")]);
    rename_no_replace(&sandbox.path("a"), &sandbox.path("elsewhere")).unwrap();
    sandbox.file("a", "an impostor");
    let result = execute(
        &Disk,
        &journals(&sandbox),
        &batch,
        &AtomicBool::new(false),
        &mut |_, _| {},
    );
    assert!(matches!(result, Err(ExecuteError::SourceChanged(_))));
    assert!(list(&journals(&sandbox)).unwrap().is_empty());
}

#[test]
fn undo_leaves_newer_files_alone() {
    let sandbox = Sandbox::new("occupied");
    sandbox.file("a", "A");
    sandbox.file("b", "B");
    let report = run(&sandbox, &[("a", "a2"), ("b", "b2")]);
    sandbox.file("a", "new work");

    let journal = load(&report.journal).unwrap();
    let dry = preview_restore(&Disk, &journal, false);
    assert_eq!(dry.restored, 1);
    assert_eq!(dry.problems[0].kind, ProblemKind::Occupied);
    assert_eq!(sandbox.names(""), ["a", "a2", "b2", "journals"]);

    let result = restore(&Disk, &report.journal, false, &mut |_, _| {}).unwrap();
    assert_eq!(result.restored, 1);
    assert_eq!(result.problems[0].kind, ProblemKind::Occupied);
    assert_eq!(sandbox.read("a"), "new work");
    assert_eq!(sandbox.read("a2"), "A");
    assert_eq!(sandbox.read("b"), "B");
    assert_eq!(load(&report.journal).unwrap().status, Status::PartlyUndone);

    // Once the obstacle is gone, undo can finish.
    rename_no_replace(&sandbox.path("a"), &sandbox.path("keep")).unwrap();
    let result = restore(&Disk, &report.journal, false, &mut |_, _| {}).unwrap();
    assert!(result.problems.is_empty());
    assert_eq!(sandbox.read("a"), "A");
    assert_eq!(sandbox.read("keep"), "new work");
}

#[test]
fn undo_asks_before_touching_an_unrecognised_file() {
    let sandbox = Sandbox::new("replaced");
    sandbox.file("a", "A");
    let report = run(&sandbox, &[("a", "b")]);
    // As when an editor saves through a temporary file.
    sandbox.file("tmp", "saved again");
    rename_no_replace(&sandbox.path("b"), &sandbox.path("old-b")).unwrap();
    rename_no_replace(&sandbox.path("tmp"), &sandbox.path("b")).unwrap();

    let result = restore(&Disk, &report.journal, false, &mut |_, _| {}).unwrap();
    assert_eq!(result.restored, 0);
    assert_eq!(result.problems[0].kind, ProblemKind::Replaced);
    assert_eq!(sandbox.read("b"), "saved again");

    let result = restore(&Disk, &report.journal, true, &mut |_, _| {}).unwrap();
    assert_eq!(result.restored, 1);
    assert_eq!(sandbox.read("a"), "saved again");
}

#[test]
fn ten_thousand_files() {
    const COUNT: usize = 10_000;
    let sandbox = Sandbox::new("bulk");
    sandbox.dir("w");
    for i in 0..COUNT {
        sandbox.file(&format!("w/照片 {i:05} 😀.txt"), "");
    }
    let before = sandbox.names("w");
    let names: Vec<(String, String)> = (0..COUNT)
        .map(|i| (format!("w/照片 {i:05} 😀.txt"), format!("相簿-{i:05}.txt")))
        .collect();
    let renames: Vec<(&str, &str)> = names
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();

    let started = std::time::Instant::now();
    let batch = requests(&sandbox, &renames);
    let planned = started.elapsed();
    let report = run_on(&Disk, &sandbox, &batch);
    let executed = started.elapsed() - planned;
    assert_eq!(report.renamed, COUNT);
    undo(&report);
    let undone = started.elapsed() - planned - executed;
    println!("{COUNT} files: plan {planned:.2?}, rename {executed:.2?}, undo {undone:.2?}");
    assert_eq!(sandbox.names("w"), before);
}
