//! How long things take with a long list. Not part of the usual run:
//! `cargo test --release -p rn-app --test speed -- --ignored --nocapture`

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use rn_app::App;
use rn_app::tree::{Place, PlaceKind};
use rn_config::{Mode, Settings};
use rn_core::{Action, Position, Rule};
use rn_fs::testing::Sandbox;

const FILES: usize = 20_000;

fn wait(gui: &mut Harness<'static, App>) -> Duration {
    let start = Instant::now();
    loop {
        gui.step();
        if gui.state().is_idle() {
            return start.elapsed();
        }
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn frame(gui: &mut Harness<'static, App>) -> Duration {
    let start = Instant::now();
    for _ in 0..20 {
        gui.step();
    }
    start.elapsed() / 20
}

#[test]
#[ignore = "takes long and measures instead of testing"]
fn twenty_thousand_files() {
    let sandbox = Sandbox::new("speed");
    for i in 0..FILES {
        sandbox.file(&format!("w/IMG_{i} [標籤] 旅行  照片.JPG"), "");
    }
    for mode in [Mode::Classic, Mode::Smart] {
        let data = sandbox.dir(&format!("data-{mode:?}"));
        let settings = Settings {
            mode,
            ..Settings::default()
        };
        settings.save(&data).unwrap();
        let places = vec![Place::new(PlaceKind::Home, sandbox.root())];
        let start = Instant::now();
        let mut gui = Harness::builder()
            .with_size(egui::vec2(1280.0, 760.0))
            .build_eframe(move |cc| App::with_places(cc, data, places));
        println!("{mode:?}: start {:?}", start.elapsed());
        wait(&mut gui);
        gui.state_mut().open_folder(sandbox.path("w"));
        println!("  list and first preview {:?}", wait(&mut gui));
        assert_eq!(gui.state().rows().len(), FILES);
        println!("  frame at rest {:?}", frame(&mut gui));
        gui.state_mut().set_rules(vec![
            Rule::new(Action::AddText {
                text: "台南_".into(),
                position: Position::Start,
            }),
            Rule::new(Action::template("{name}_{n:5}")),
        ]);
        println!("  new preview {:?}", wait(&mut gui));
        println!("  frame at rest {:?}", frame(&mut gui));
        gui.state_mut().set_name(3, "手動.jpg");
        println!("  one name typed {:?}", wait(&mut gui));
        println!("  frame at rest {:?}", frame(&mut gui));
        gui.state_mut().move_row(5, 100);
        println!("  one row moved {:?}", wait(&mut gui));
    }
}

/// The parts of a preview, without the interface.
#[test]
#[ignore = "measures instead of testing"]
fn parts_of_a_preview() {
    use rn_app::engine::{Manual, MetaCache, Row, Source, build_preview};
    use rn_safety::{Check, Proposal, Protection, check};

    let sandbox = Sandbox::new("speed-parts");
    for i in 0..FILES {
        sandbox.file(&format!("w/IMG_{i} [標籤] 旅行  照片.JPG"), "");
    }
    let rows: Vec<Row> = rn_fs::list_directory(&sandbox.path("w"))
        .unwrap()
        .into_iter()
        .map(Row::new)
        .collect();
    let protection = Protection::system();
    let source = Source::Rules(vec![Rule::new(Action::template("台南_{name}_{n:5}"))]);
    let mut cache = MetaCache::default();
    let manual = Manual::new();
    for round in ["first", "second", "third"] {
        let start = Instant::now();
        let preview = build_preview(
            &rows,
            &source,
            &manual,
            &mut cache,
            &protection,
            Check::Preview,
        )
        .unwrap();
        let whole = start.elapsed();
        let proposals = preview
            .plan
            .entries
            .into_iter()
            .map(|e| Proposal {
                item: e.item,
                new_name: Ok(e.new_name),
            })
            .collect();
        let start = Instant::now();
        let plan = check(proposals, &protection, Check::Preview);
        println!("{round}: whole {whole:?}, check {:?}", start.elapsed());
        assert_eq!(plan.changes(), FILES);
    }
}
