use std::os::windows::fs::OpenOptionsExt;

use rn_core::ApplyError;
use rn_fs::item_from_path;
use rn_fs::testing::Sandbox;
use rn_safety::{Check, Issue, Plan, Proposal, Protection, check};

/// Checks `(relative source, new name)` pairs inside a sandbox.
fn plan(sandbox: &Sandbox, renames: &[(&str, &str)]) -> Plan {
    let proposals = renames
        .iter()
        .map(|(source, new_name)| Proposal {
            item: item_from_path(&sandbox.path(source)).unwrap(),
            new_name: Ok(new_name.to_string()),
        })
        .collect();
    check(proposals, &Protection::default(), Check::Full)
}

fn has(plan: &Plan, index: usize, issue: Issue) -> bool {
    plan.entries[index].issues.contains(&issue)
}

fn files(label: &str, names: &[&str]) -> Sandbox {
    let sandbox = Sandbox::new(label);
    for name in names {
        sandbox.file(name, name);
    }
    sandbox
}

#[test]
fn a_clean_plan_yields_requests() {
    let sandbox = files("clean", &["a.txt", "b.txt"]);
    let plan = plan(&sandbox, &[("a.txt", "x.txt"), ("b.txt", "b.txt")]);
    assert_eq!((plan.changes(), plan.errors()), (1, 0));
    let requests = plan.requests().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].old_name, "a.txt");
}

#[test]
fn a_preview_plan_cannot_be_executed() {
    let sandbox = files("preview", &["a"]);
    let proposals = vec![Proposal {
        item: item_from_path(&sandbox.path("a")).unwrap(),
        new_name: Ok("b".into()),
    }];
    let plan = check(proposals, &Protection::default(), Check::Preview);
    assert_eq!(plan.errors(), 0);
    assert!(plan.requests().is_none());
}

#[test]
fn existing_and_duplicate_targets() {
    let sandbox = files("targets", &["a.txt", "b.txt", "c.txt", "keep.txt"]);
    let plan = plan(
        &sandbox,
        &[
            ("a.txt", "KEEP.txt"),
            ("b.txt", "same.txt"),
            ("c.txt", "SAME.TXT"),
        ],
    );
    assert!(has(&plan, 0, Issue::TargetExists));
    assert!(has(&plan, 1, Issue::DuplicateTarget));
    assert!(has(&plan, 2, Issue::DuplicateTarget));
    assert!(plan.requests().is_none());
}

#[test]
fn swaps_cycles_chains_and_case_changes_are_allowed() {
    let sandbox = files("cycles", &["a", "b", "c", "d", "e", "f"]);
    let plan = plan(
        &sandbox,
        &[
            ("a", "b"),
            ("b", "c"),
            ("c", "a"),
            ("d", "e"),
            ("e", "x"),
            ("f", "F"),
        ],
    );
    assert_eq!(plan.errors(), 0, "{:?}", plan.entries);
    assert!(has(&plan, 0, Issue::UsesTemporaryName));
    assert!(has(&plan, 3, Issue::UsesTemporaryName));
    assert!(has(&plan, 5, Issue::CaseOnly));
}

#[test]
fn a_blocked_item_blocks_the_ones_waiting_for_its_name() {
    let sandbox = files("chain", &["a", "b", "c"]);
    // c cannot be renamed, so b cannot take its name, so a cannot take b's.
    let plan = plan(&sandbox, &[("a", "b"), ("b", "c"), ("c", "bad?")]);
    assert!(has(&plan, 0, Issue::TargetExists));
    assert!(has(&plan, 1, Issue::TargetExists));
    assert!(has(&plan, 2, Issue::IllegalCharacter('?')));
}

#[test]
fn missing_values_and_vanished_sources() {
    let sandbox = files("vanished", &["a", "b"]);
    let gone = item_from_path(&sandbox.path("a")).unwrap();
    std::fs::rename(sandbox.path("a"), sandbox.path("moved")).unwrap();
    let proposals = vec![
        Proposal {
            item: gone,
            new_name: Ok("z".into()),
        },
        Proposal {
            item: item_from_path(&sandbox.path("b")).unwrap(),
            new_name: Err(ApplyError::MissingValue("exif.date")),
        },
    ];
    let plan = check(proposals, &Protection::default(), Check::Full);
    assert!(has(&plan, 0, Issue::SourceMissing));
    assert!(has(&plan, 1, Issue::MissingValue("exif.date")));
}

#[test]
fn files_in_use_protected_places_and_duplicates() {
    let sandbox = files("inuse", &["open.txt", "guarded/x", "twice"]);
    let _holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(sandbox.path("open.txt"))
        .unwrap();
    let mut protection = Protection::default();
    protection.tree(&sandbox.path("guarded"));
    let proposals = ["open.txt", "guarded/x", "twice", "twice"]
        .iter()
        .enumerate()
        .map(|(i, source)| Proposal {
            item: item_from_path(&sandbox.path(source)).unwrap(),
            new_name: Ok(format!("new{i}")),
        })
        .collect();
    let plan = check(proposals, &protection, Check::Full);
    assert!(has(&plan, 0, Issue::InUse));
    assert!(has(&plan, 1, Issue::ProtectedLocation));
    assert!(has(&plan, 3, Issue::DuplicateItem));
}

#[test]
fn warnings_do_not_block() {
    let sandbox = files("warnings", &["a.txt"]);
    let path = sandbox.path("a.txt");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).unwrap();
    let plan = plan(&sandbox, &[("a.txt", ".a.md")]);
    assert!(has(&plan, 0, Issue::ReadOnly));
    assert!(has(&plan, 0, Issue::ExtensionChanged));
    assert!(has(&plan, 0, Issue::LeadingSpaceOrDot));
    assert_eq!(plan.errors(), 0);
    assert!(plan.requests().is_some());
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
}
