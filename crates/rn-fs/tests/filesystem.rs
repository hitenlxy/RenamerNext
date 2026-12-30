use std::os::windows::fs::OpenOptionsExt;
use std::sync::atomic::AtomicBool;

use rn_fs::testing::Sandbox;
use rn_fs::{
    Access, ScanOptions, item_from_path, probe, read_metadata, rename_access, rename_no_replace,
    scan_folder, verbatim_path,
};

fn scan(sandbox: &Sandbox, options: ScanOptions) -> Vec<String> {
    let outcome = scan_folder(
        sandbox.root(),
        options,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    outcome
        .items
        .iter()
        .map(|i| {
            i.path
                .strip_prefix(sandbox.root())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

#[test]
fn rename_never_replaces() {
    let sandbox = Sandbox::new("noreplace");
    sandbox.file("a.txt", "A");
    sandbox.file("b.txt", "B");
    let error = rename_no_replace(&sandbox.path("a.txt"), &sandbox.path("b.txt"));
    assert!(error.is_err());
    let error = rename_no_replace(&sandbox.path("a.txt"), &sandbox.path("B.TXT"));
    assert!(error.is_err());
    assert_eq!(sandbox.read("a.txt"), "A");
    assert_eq!(sandbox.read("b.txt"), "B");
}

#[test]
fn identity_survives_rename_and_case_change() {
    let sandbox = Sandbox::new("identity");
    sandbox.file("報告 😀.txt", "A");
    let before = probe(&sandbox.path("報告 😀.txt")).unwrap().unwrap();
    rename_no_replace(&sandbox.path("報告 😀.txt"), &sandbox.path("x.txt")).unwrap();
    rename_no_replace(&sandbox.path("x.txt"), &sandbox.path("X.txt")).unwrap();
    let after = probe(&sandbox.path("x.txt")).unwrap().unwrap();
    assert_eq!(after.name, "X.txt", "probe reports the stored case");
    assert!(before.fingerprint.matches(&after.fingerprint));
    assert!(probe(&sandbox.path("gone")).unwrap().is_none());
}

#[test]
fn scanning_options() {
    let sandbox = Sandbox::new("scan");
    sandbox.file("file10.txt", "");
    sandbox.file("file2.txt", "");
    sandbox.file("sub/inner.txt", "");
    let flat = scan(&sandbox, ScanOptions::default());
    assert_eq!(flat, ["file2.txt", "file10.txt"]);
    let all = scan(
        &sandbox,
        ScanOptions {
            recursive: true,
            folders: true,
            ..ScanOptions::default()
        },
    );
    assert_eq!(all, ["sub", "file2.txt", "file10.txt", "sub/inner.txt"]);
}

#[test]
fn junctions_are_listed_but_not_entered() {
    let sandbox = Sandbox::new("junction");
    sandbox.file("real/secret.txt", "");
    sandbox.dir("scanned");
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(sandbox.path("scanned/link"))
        .arg(sandbox.path("real"))
        .output()
        .expect("run mklink");
    assert!(status.status.success(), "mklink failed");
    let outcome = scan_folder(
        &sandbox.path("scanned"),
        ScanOptions {
            recursive: true,
            folders: true,
            ..ScanOptions::default()
        },
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(outcome.items.len(), 1);
    assert!(outcome.items[0].is_link && outcome.items[0].is_dir);
    // Renaming the junction leaves its target untouched.
    rename_no_replace(
        &sandbox.path("scanned/link"),
        &sandbox.path("scanned/renamed"),
    )
    .unwrap();
    assert_eq!(sandbox.names("real"), ["secret.txt"]);
    // Remove the junction itself before the sandbox is cleaned up.
    std::fs::remove_dir(sandbox.path("scanned/renamed")).unwrap();
}

#[test]
fn long_paths_and_trailing_dots() {
    let sandbox = Sandbox::new("long");
    let deep = ["d".repeat(100), "e".repeat(100), "f".repeat(100)].join("/");
    sandbox.file(&format!("{deep}/old.txt"), "deep");
    let old = sandbox.path(&format!("{deep}/old.txt"));
    assert!(old.to_string_lossy().len() > 300);
    let item = item_from_path(&old).unwrap();
    assert_eq!(item.name, "old.txt");
    rename_no_replace(&old, &sandbox.path(&format!("{deep}/new.txt"))).unwrap();
    assert_eq!(sandbox.read(&format!("{deep}/new.txt")), "deep");

    // "a." and "a" are different files; the dot must not be stripped.
    sandbox.file("a", "plain");
    sandbox.file("a.", "dotted");
    rename_no_replace(&sandbox.path("a."), &sandbox.path("fixed")).unwrap();
    assert_eq!(sandbox.read("a"), "plain");
    assert_eq!(sandbox.read("fixed"), "dotted");
}

#[test]
fn files_opened_without_delete_sharing_are_reported() {
    let sandbox = Sandbox::new("inuse");
    let path = sandbox.file("locked.txt", "x");
    assert_eq!(rename_access(&path), Access::Ok);
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(verbatim_path(&path).unwrap())
        .unwrap();
    assert_eq!(rename_access(&path), Access::InUse);
    drop(holder);
    assert_eq!(rename_access(&path), Access::Ok);
    assert_eq!(rename_access(&sandbox.path("nope")), Access::Missing);
}

/// A minimal ID3v2.3 tag followed by nothing.
fn id3v2(frames: &[(&str, &str)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, value) in frames {
        let mut data = vec![1u8, 0xFF, 0xFE]; // UTF-16 with byte-order mark
        data.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
        body.extend_from_slice(id.as_bytes());
        body.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(&[0, 0]);
        body.extend(data);
    }
    let size = body.len() as u32;
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend([21, 14, 7, 0].map(|shift| ((size >> shift) & 0x7F) as u8));
    tag.extend(body);
    tag
}

/// A little-endian TIFF with Make and DateTime in the first directory.
fn tiff_with_exif() -> Vec<u8> {
    let make = b"Acme\0";
    let date = b"2023:07:08 09:10:11\0";
    let mut out = b"II\x2A\x00\x08\x00\x00\x00".to_vec();
    let entries: u16 = 2;
    let data_start = 8 + 2 + u32::from(entries) * 12 + 4;
    out.extend(entries.to_le_bytes());
    let mut offset = data_start;
    for (tag, value) in [(0x010Fu16, &make[..]), (0x0132, &date[..])] {
        out.extend(tag.to_le_bytes());
        out.extend(2u16.to_le_bytes()); // ASCII
        out.extend((value.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += value.len() as u32;
    }
    out.extend(0u32.to_le_bytes());
    out.extend_from_slice(make);
    out.extend_from_slice(date);
    out
}

#[test]
fn reads_exif_and_id3() {
    let sandbox = Sandbox::new("meta");
    let mp3 = sandbox.path("song.mp3");
    std::fs::write(
        &mp3,
        id3v2(&[("TIT2", "夜曲"), ("TPE1", "周杰倫"), ("TRCK", "3/12")]),
    )
    .unwrap();
    let tiff = sandbox.path("photo.tif");
    std::fs::write(&tiff, tiff_with_exif()).unwrap();
    let needs = rn_core::MetaNeeds {
        exif: true,
        id3: true,
        image: false,
    };

    let song = read_metadata(&item_from_path(&mp3).unwrap(), needs);
    let tag = song.id3.expect("id3 tag");
    assert_eq!(tag.title.as_deref(), Some("夜曲"));
    assert_eq!(tag.artist.as_deref(), Some("周杰倫"));
    assert_eq!(tag.track, Some(3));
    assert!(song.modified.is_some() && song.exif.is_none());

    let photo = read_metadata(&item_from_path(&tiff).unwrap(), needs);
    let exif = photo.exif.expect("exif");
    assert_eq!(exif.make.as_deref(), Some("Acme"));
    assert_eq!(
        exif.taken.map(|t| t.to_string()).as_deref(),
        Some("2023-07-08T09:10:11")
    );
}

#[test]
fn reads_the_size_of_a_picture_from_its_header() {
    let sandbox = Sandbox::new("imagesize");
    // The signature and header of a 1920 by 1080 PNG, without any pixels.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(1920u32.to_be_bytes());
    png.extend(1080u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    let path = sandbox.path("a.png");
    std::fs::write(&path, png).unwrap();
    let text = sandbox.file("b.png", "not a picture");
    let needs = rn_core::MetaNeeds {
        image: true,
        ..Default::default()
    };
    let size = |path| read_metadata(&item_from_path(path).unwrap(), needs).image;
    assert_eq!(size(&path), Some((1920, 1080)));
    assert_eq!(size(&text), None);
}
