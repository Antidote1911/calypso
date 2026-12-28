use super::*;
use jobs::{Choice, Progress};
use search::{Query, read};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tempfile::tempdir;

fn query(root: &Path, scope: Scope) -> Listing {
    read(root, &scope, false, &AtomicBool::new(false)).unwrap()
}

#[test]
fn flat_searches_skip_hidden_trees_and_never_descend_into_links() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("été/.secret")).unwrap();
    fs::write(d.join("été/.secret/secret.jpg"), "x").unwrap();
    fs::write(d.join("été/Photo.JPG"), "abc").unwrap();
    symlink(d, d.join("été/loop")).unwrap();
    let flat = query(d, Scope::Flat(true));
    assert_eq!(flat.rows.len(), 1);
    let mut q = Query {
        pattern: "*.png;*.jpg".into(),
        ..Default::default()
    };
    assert_eq!(query(d, Scope::Find(q.clone())).rows.len(), 1);
    q.hidden = true;
    assert_eq!(query(d, Scope::Find(q.clone())).rows.len(), 2);
    q.case = true;
    assert_eq!(query(d, Scope::Find(q.clone())).rows.len(), 1);
    q.recursive = false;
    assert!(query(d, Scope::Find(q)).rows.is_empty());
}

#[test]
fn content_search_spans_read_buffers_and_limits_size() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("notes"),
        format!("{}été et mer", ".".repeat(65534)),
    )
    .unwrap();
    let mut q = Query {
        text: "Été et mer".into(),
        ..Default::default()
    };
    assert_eq!(query(dir.path(), Scope::Find(q.clone())).rows.len(), 1);
    q.max_kb = 2;
    assert!(query(dir.path(), Scope::Find(q)).rows.is_empty());
    assert!(
        read(
            dir.path(),
            &Scope::Flat(false),
            true,
            &AtomicBool::new(true)
        )
        .is_err()
    );
}
#[test]
fn duplicate_groups_ignore_hard_links_and_different_bytes() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    for (n, v) in [
        ("a", "abc"),
        ("b", "abc"),
        ("c", "xyz"),
        ("d", "test"),
        ("e", "test"),
    ] {
        fs::write(d.join(n), v).unwrap();
    }
    fs::hard_link(d.join("a"), d.join("h")).unwrap();
    symlink("b", d.join("link")).unwrap();
    let groups = query(d, Scope::Duplicates(Query::default()));
    assert_eq!(groups.rows.len(), 4);
    assert_eq!(groups.rows.iter().filter(|e| e.group == 1).count(), 2);
    assert_eq!(groups.rows.iter().filter(|e| e.group == 2).count(), 2);
    assert!(!groups.rows.iter().any(|e| e.name == "c" || e.link));
}

#[test]
fn synchronization_checks_content_keeps_extras_and_backs_up_changes() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("photos");
    let dst = dir.path().join("backup");
    fs::create_dir_all(src.join("été/album")).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("été/photo.jpg"), "image").unwrap();
    fs::write(src.join("a.txt"), "abc").unwrap();
    fs::write(dst.join("a.txt"), "xyz").unwrap();
    fs::write(dst.join("extra"), "extra").unwrap();
    fs::write(dst.join("same"), "test").unwrap();
    fs::write(src.join("same"), "test").unwrap();
    symlink("/", src.join("lien")).unwrap();
    let mut plan = sync::Plan::compare(
        &src,
        &dst,
        &sync::Options {
            hidden: true,
            both: false,
            ..Default::default()
        },
        &AtomicBool::default(),
    )
    .unwrap();
    assert_eq!(plan.same, 1);
    assert_eq!(plan.skipped, 1);
    sync::annotate(Some(&plan));
    let shown = |p: PathBuf| sync::sign(&p);
    assert_eq!(
        shown(src.join("été/photo.jpg")),
        Some(sync::Sign::Difference(sync::Kind::New))
    );
    assert_eq!(shown(dst.join("été/photo.jpg")), None);
    assert_eq!(
        shown(dst.join("a.txt")),
        Some(sync::Sign::Difference(sync::Kind::Different))
    );
    assert_eq!(
        shown(dst.join("extra")),
        Some(sync::Sign::Difference(sync::Kind::Extra))
    );
    assert_eq!(shown(src.join("same")), None);
    sync::annotate(None);
    assert_eq!(shown(dst.join("extra")), None);
    let diff = plan
        .rows
        .iter_mut()
        .find(|row| row.kind == sync::Kind::Different)
        .unwrap();
    assert!(!diff.selected);
    diff.selected = true;
    plan.apply(&Progress::default()).unwrap();
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"abc");
    assert_eq!(
        fs::read(dst.join("a (avant Calypso 1).txt")).unwrap(),
        b"xyz"
    );
    assert_eq!(fs::read(dst.join("extra")).unwrap(), b"extra");
    assert_eq!(fs::read(dst.join("été/photo.jpg")).unwrap(), b"image");
    assert!(dst.join("été/album").is_dir());
    assert!(!dst.join("lien").exists());
    assert!(
        sync::Plan::compare(
            &src,
            &src.join("été"),
            &sync::Options {
                hidden: false,
                both: false,
                ..Default::default()
            },
            &AtomicBool::default()
        )
        .is_err()
    );
}
#[test]
fn synchronization_rejects_stale_results_and_redirected_parents() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let src = d.join("src");
    let dst = d.join("dst");
    fs::create_dir_all(src.join("x")).unwrap();
    fs::create_dir_all(dst.join("x")).unwrap();
    fs::write(src.join("x/file"), "abc").unwrap();
    let plan = sync::Plan::compare(
        &src,
        &dst,
        &sync::Options {
            hidden: false,
            both: false,
            ..Default::default()
        },
        &AtomicBool::default(),
    )
    .unwrap();
    fs::write(src.join("x/file"), "xyz").unwrap();
    assert!(plan.apply(&Progress::default()).is_err());
    fs::write(src.join("x/file"), "abc").unwrap();
    fs::remove_dir(dst.join("x")).unwrap();
    symlink(d, dst.join("x")).unwrap();
    assert!(plan.apply(&Progress::default()).is_err());
    assert!(!d.join("file").exists());
}
#[test]
fn cancelled_copies_and_conflict_policies_preserve_data() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let src = d.join("a.txt");
    let dst = d.join("target");
    fs::write(&src, "in").unwrap();
    fs::create_dir(&dst).unwrap();
    let p = Progress::default();
    let run = || {
        Job::Files(Request {
            op: Operation::Copy,
            sources: vec![src.clone()],
            dest: dst.clone(),
            input: String::new(),
            ..Default::default()
        })
        .run(&p)
    };
    p.stop.store(true, Relaxed);
    assert!(run().is_err());
    assert!(fs::read_dir(&dst).unwrap().next().is_none());
    p.stop.store(false, Relaxed);
    fs::write(dst.join("a.txt"), "out").unwrap();
    for choice in [Choice::Skip, Choice::Both, Choice::Backup] {
        *p.apply_all.lock().unwrap() = Some(choice);
        run().unwrap();
        if choice != Choice::Backup {
            assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"out");
        }
    }
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"in");
    assert_eq!(fs::read(dst.join("a (copie 1).txt")).unwrap(), b"in");
    assert_eq!(
        fs::read(dst.join("a (avant Calypso 1).txt")).unwrap(),
        b"out"
    );
    assert!(
        jobs::with_backup(&dst.join("a.txt"), || Err(io::Error::other(
            "simulated failure"
        )))
        .is_err()
    );
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"in");
}
#[test]
fn batch_undo_checks_occupied_paths_and_original_identity() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let src = d.join("a");
    let dst = d.join("b");
    fs::write(&src, "note").unwrap();
    let rename = || {
        Job::Rename(vec![(src.clone(), dst.clone())])
            .run(&Progress::default())
            .unwrap()
    };
    let report = rename();
    Job::Undo(report.undo).run(&Progress::default()).unwrap();
    assert_eq!(fs::read(&src).unwrap(), b"note");
    let report = rename();
    fs::rename(&dst, d.join("elsewhere")).unwrap();
    fs::write(&dst, "replacement").unwrap();
    assert!(Job::Undo(report.undo).run(&Progress::default()).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"replacement");
}
#[test]
fn zip_roundtrip_and_rejection_of_external_paths() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("album/vide")).unwrap();
    fs::write(d.join("album/été.txt"), "été").unwrap();
    let dest = d.join("mes photos.zip");
    archives::create(
        &[d.join("album")],
        &dest,
        &Default::default(),
        &Progress::default(),
    )
    .unwrap();
    assert!(archives::listing(&dest).unwrap().contains("été.txt"));
    archives::extract(&dest, &d.join("sortie"), &Progress::default()).unwrap();
    assert_eq!(
        fs::read_to_string(d.join("sortie/album/été.txt")).unwrap(),
        "été"
    );
    assert!(d.join("sortie/album/vide").is_dir());
    assert!(archives::extract(&dest, &d.join("sortie"), &Progress::default()).is_err());
    let path = d.join("incorrect.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create_new(&path).unwrap());
    zip.start_file("../../outside", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"o").unwrap();
    zip.finish().unwrap();
    assert!(archives::extract(&path, &d.join("nouveau"), &Progress::default()).is_err());
    assert!(!d.join("outside").exists());
    assert!(!d.join("nouveau").exists());
}

#[test]
fn interop_csv_images_and_permissions() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    assert_eq!(
        archives::csv(["a\"b".into(), "=x".into()].into_iter()),
        "\"a\"\"b\";\"'=x\"\r\n"
    );
    let source = d.join("été.2026.png");
    image::RgbImage::new(240, 120).save(&source).unwrap();
    let recipe = recipe::Recipe {
        edge: 80,
        ..Default::default()
    };
    recipe::run(
        std::slice::from_ref(&source),
        d,
        &recipe,
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(
        image::image_dimensions(d.join("été.2026 - converti.jpg")).unwrap(),
        (80, 40)
    );
    assert_eq!(image::image_dimensions(&source).unwrap(), (240, 120));
    linux::chmod(&source, 0o640).unwrap();
    assert_eq!(
        source.metadata().unwrap().permissions().mode() & 0o777,
        0o640
    );
    symlink(&source, d.join("link")).unwrap();
    assert!(linux::chmod(&d.join("link"), 0o777).is_err());
}

#[test]
fn inotify_reports_changes_per_pane_and_follows_navigation() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let a = d.join("a");
    let b = d.join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let mut w = session::Watcher::default();
    let paths = [Some(a.clone()), Some(b.clone())];
    w.poll(paths.clone());
    fs::write(a.join("new"), "test").unwrap();
    assert_eq!(w.poll(paths.clone()), [true, false]);
    fs::rename(a.join("new"), b.join("new")).unwrap();
    assert_eq!(w.poll(paths), [true, true]);
    let paths = [Some(b.clone()), None];
    // Un programme lancé par un autre test garde un instant nos fichiers
    // ouverts : leur fermeture arrive alors en retard.
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(40));
        w.poll(paths.clone());
    }
    fs::write(a.join("more"), "data").unwrap();
    assert_eq!(w.poll(paths), [false, false]);
}
#[test]
fn saved_settings_load_old_configs_and_retain_views_and_collections() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cfg");
    fs::write(&path, r#"{"dark":true,"views":["Details","Tiles"]}"#).unwrap();
    let mut settings = Preferences::load(&path).unwrap();
    assert!(settings.restore);
    assert!(settings.general.show_queue);
    assert!(!settings.general.confirm_transfers);
    settings.general.show_queue = false;
    settings.general.confirm_transfers = true;
    settings.general.slideshow_seconds = 17;
    settings
        .collections
        .insert("Fête".into(), vec!["/tmp/a".into()]);
    settings.shortcuts.insert("Terminal".into(), "F9".into());
    settings.session = Some(preferences::Workspace {
        mode: LayoutMode::Horizontal,
        hidden: true,
        ..Default::default()
    });
    settings.save(&path).unwrap();
    assert_eq!(Preferences::load(&path).unwrap(), settings);
}

#[test]
fn sync_both_directions_preserves_old_versions_and_allows_per_file_direction() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir_all(b.join("extra")).unwrap();
    fs::write(a.join("only-a"), "first").unwrap();
    fs::write(b.join("extra/only-b"), "second").unwrap();
    fs::write(a.join("shared"), "old").unwrap();
    fs::write(b.join("shared"), "new").unwrap();
    let mut plan = sync::Plan::compare(
        &a,
        &b,
        &sync::Options {
            hidden: false,
            both: true,
            ..Default::default()
        },
        &AtomicBool::default(),
    )
    .unwrap();
    let diff = plan
        .rows
        .iter_mut()
        .find(|r| r.kind == sync::Kind::Different)
        .unwrap();
    assert!(!diff.selected);
    diff.reverse = true;
    diff.selected = true;
    plan.apply(&Progress::default()).unwrap();
    assert_eq!(fs::read(b.join("only-a")).unwrap(), b"first");
    assert_eq!(fs::read(a.join("extra/only-b")).unwrap(), b"second");
    assert_eq!(fs::read(a.join("shared")).unwrap(), b"new");
    assert_eq!(
        fs::read(a.join("shared (avant Calypso 1)")).unwrap(),
        b"old"
    );
}

#[test]
fn expansion_preserves_family_order_and_selects_parents_once() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("B/d")).unwrap();
    fs::create_dir(d.join("C")).unwrap();
    fs::write(d.join("B/d/Z"), b"x").unwrap();
    fs::write(d.join("B/y"), b"x").unwrap();
    fs::write(d.join("a"), b"xx").unwrap();
    let mut tab = Tab::new(d.to_path_buf());
    tab.expanded = BTreeSet::from([d.join("B"), d.join("B/d")]);
    tab.list = expanded_listing(d, false, &tab.expanded, || Ok(())).unwrap();
    tab.sort_rows();
    assert_eq!(
        tab.list
            .rows
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["B", "d", "Z", "y", "C", "a"]
    );
    tab.select(0, false, false);
    tab.select(3, false, true);
    assert_eq!(selected(&tab), vec![d.join("B")]);
    tab.filter = "?".into();
    tab.refilter();
    assert_eq!(tab.filtered.len(), 6);
    tab.list.rows[1].tags = "rouge 3 important".into();
    tab.filter = "#rouge".into();
    tab.refilter();
    assert_eq!(tab.filtered.len(), 1);
    let sizes = search::folder_sizes(vec![d.join("B")], &AtomicBool::default()).unwrap();
    assert_eq!(sizes[&d.join("B")], 2);
}

#[test]
fn pdf_pages_use_bounded_resolution_when_poppler_is_installed() {
    if std::process::Command::new("pdftoppm")
        .arg("-v")
        .output()
        .is_err()
    {
        return;
    }
    let dir = tempdir().unwrap();
    let path = dir.path().join("page.pdf");
    let mut pdf = String::from("%PDF-1.4\n");
    let mut xref = String::from("xref\n0 5\n0000000000 65535 f \n");
    for (i, obj) in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 150] /Resources << >> >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 150 300] /Resources << >> >>",
    ]
    .iter()
    .enumerate()
    {
        xref += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{} 0 obj\n{obj}\nendobj\n", i + 1);
    }
    let pos = pdf.len();
    pdf += &xref;
    pdf += &format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF\n");
    fs::write(&path, pdf).unwrap();
    assert_eq!(video::pdf_page(&path, 144).unwrap().resolution(), [144, 72]);
    if std::process::Command::new("pdfinfo")
        .arg("-v")
        .output()
        .is_ok()
    {
        assert_eq!(video::pdf_count(&path), 2);
    }
    assert_eq!(
        video::pdf_at(&path, 144, 2).unwrap().resolution(),
        [72, 144]
    );
}

#[test]
fn cross_device_move_checks_the_copy_and_trashes_the_source_in_a_private_home() {
    use std::os::unix::fs::MetadataExt;
    if let Some(private) = std::env::var_os("CALYPSO_TEST_CHILD") {
        let home = dirs::home_dir().unwrap();
        assert_eq!(Path::new(&private), home);
        assert_eq!(dirs::data_dir().unwrap(), home.join("data"));
        let paths = tempfile::Builder::new()
            .prefix("calypso-test-")
            .tempdir_in("/dev/shm")
            .unwrap();
        let path = home.join("sample");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("note"), "test").unwrap();
        symlink("note", path.join("link")).unwrap();
        assert_ne!(
            path.metadata().unwrap().dev(),
            paths.path().metadata().unwrap().dev()
        );
        let job = Job::Files(Request {
            op: Operation::Move,
            sources: vec![path.clone()],
            dest: paths.path().to_owned(),
            input: String::new(),
            ..Default::default()
        });
        job.run(&Progress::default()).unwrap();
        assert_eq!(fs::read(paths.path().join("sample/note")).unwrap(), b"test");
        assert_eq!(
            fs::read_link(paths.path().join("sample/link")).unwrap(),
            Path::new("note")
        );
        assert!(!path.exists());
        assert_eq!(
            fs::read(home.join("data/Trash/files/sample/note")).unwrap(),
            b"test"
        );
        return;
    }
    let home = tempdir().unwrap();
    let Ok(shm) = fs::metadata("/dev/shm") else {
        return;
    };
    if shm.dev() == home.path().metadata().unwrap().dev() {
        return;
    }
    fs::create_dir(home.path().join("data")).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("workflow_tests::cross_device_move_checks_the_copy_and_trashes_the_source_in_a_private_home")
        .env("CALYPSO_TEST_CHILD", home.path())
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join("data"))
        .output().unwrap();
    assert!(
        status.status.success(),
        "{} {}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn tar_and_gzip_restore_regular_files_and_refuse_symbolic_links() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    let root = d.join("album");
    fs::create_dir_all(root.join("vide")).unwrap();
    fs::write(root.join("été.txt"), "été").unwrap();
    for suffix in ["tar", "tar.gz", "tgz"] {
        let file = d.join(format!("archives.{suffix}"));
        let dest = d.join(format!("dossier-{suffix}"));
        archives::create(
            std::slice::from_ref(&root),
            &file,
            &Default::default(),
            &Progress::default(),
        )
        .unwrap();
        assert!(archives::listing(&file).unwrap().contains("été.txt"));
        archives::extract(&file, &dest, &Progress::default()).unwrap();
        assert_eq!(
            fs::read_to_string(dest.join("album/été.txt")).unwrap(),
            "été"
        );
        assert!(dest.join("album/vide").is_dir());
    }
    let file = d.join("untrusted.tar");
    let mut tar = tar::Builder::new(fs::File::create_new(&file).unwrap());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    tar.append_link(&mut header, "link", "../other").unwrap();
    tar.finish().unwrap();
    assert!(archives::extract(&file, &d.join("bad"), &Progress::default()).is_err());
    assert!(!d.join("bad").exists());
    let gzip = d.join("archives.tar.gz");
    fs::OpenOptions::new()
        .write(true)
        .open(&gzip)
        .unwrap()
        .set_len(gzip.metadata().unwrap().len() - 5)
        .unwrap();
    assert!(archives::extract(&gzip, &d.join("partial"), &Progress::default()).is_err());
    assert!(!d.join("partial").exists());
}
#[test]
fn merge_with_metadata_and_hardlinks() {
    use std::os::unix::fs::MetadataExt;
    use std::sync::atomic::Ordering::Relaxed;
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("source");
    let dst = d.path().join("destination");
    let out = dst.join("source");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(src.join("a"), b"fichier").unwrap();
    std::fs::hard_link(src.join("a"), src.join("b")).unwrap();
    std::fs::write(src.join("c"), b"nouveau").unwrap();
    std::fs::write(out.join("c"), b"ancien").unwrap();
    let supported = xattr::set(src.join("a"), "user.calypso", b"essai").is_ok();
    let acl = std::process::Command::new("setfacl")
        .args(["-m", "u:65534:r--"])
        .arg(src.join("a"))
        .status()
        .is_ok_and(|s| s.success());
    let p = crate::jobs::Progress::default();
    p.merge_dirs.store(true, Relaxed);
    *p.apply_all.lock().unwrap() = Some(crate::jobs::Choice::Skip);
    crate::jobs::Job::Files(crate::files::Request {
        op: crate::files::Operation::Copy,
        sources: vec![src.clone()],
        dest: dst,
        input: String::new(),
        ..Default::default()
    })
    .run(&p)
    .unwrap();
    assert_eq!(std::fs::read(out.join("c")).unwrap(), b"ancien");
    assert_eq!(
        out.join("a").metadata().unwrap().ino(),
        out.join("b").metadata().unwrap().ino()
    );
    if supported {
        assert_eq!(
            xattr::get(out.join("a"), "user.calypso").unwrap().unwrap(),
            b"essai"
        );
    }
    if acl {
        assert_eq!(
            xattr::get(src.join("a"), "system.posix_acl_access").unwrap(),
            xattr::get(out.join("a"), "system.posix_acl_access").unwrap()
        );
    }
}

#[test]
fn grouping_keeps_visible_selection_and_correct_order() {
    let dir = tempdir().unwrap();
    for file in ["photo.jpg", "note.txt", "autre.jpg"] {
        fs::write(dir.path().join(file), b"x").unwrap();
    }
    let mut tab = Tab::new(dir.path().to_owned());
    tab.list = scan(dir.path(), false).unwrap();
    tab.grouping = GroupBy::Kind;
    tab.sort_rows();
    assert_eq!(tab.headers.len(), 2);
    assert_eq!(tab.headers[1].first, 2);
    tab.select(0, false, false);
    tab.select(2, true, false);
    tab.folded.insert("JPG".into());
    tab.refilter();
    assert_eq!(tab.headers[1].first, 0);
    assert_eq!(tab.filtered.len(), 1);
    assert_eq!(selected(&tab), vec![dir.path().join("note.txt")]);
    tab.folded.clear();
    tab.refilter();
    assert_eq!(tab.filtered.len(), 3);
}

#[test]
fn recursive_patch_visits_only_changes_and_keeps_filters() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("a")).unwrap();
    fs::create_dir(root.join("b")).unwrap();
    fs::write(root.join("a/note.txt"), b"texte").unwrap();
    fs::write(root.join("b/note.txt"), b"texte").unwrap();
    fs::write(root.join("b/readme.log"), b"texte").unwrap();
    let scope = Scope::Find(Query {
        pattern: "*.txt".into(),
        text: "texte".into(),
        ..Default::default()
    });
    let all = query(root, scope.clone());
    assert_eq!(all.rows.len(), 2);
    assert_eq!(all.watched.len(), 2);
    let modified = [root.join("b")].into();
    let part = search::read_with(
        root,
        &scope,
        false,
        &AtomicBool::new(false),
        Some(&modified),
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(part.rows.len(), 1);
    assert_eq!(part.rows[0].path, root.join("b/note.txt"));
}

#[test]
fn incremental_scan_can_be_stopped_before_completion() {
    let dir = tempdir().unwrap();
    for i in 0..300 {
        fs::write(dir.path().join(i.to_string()), b"").unwrap();
    }
    let mut seen = 0;
    let result = scan_progress(dir.path(), true, |rows| {
        seen = rows.len();
        if seen == 256 {
            Err(io::Error::other("arrêt"))
        } else {
            Ok(())
        }
    });
    assert!(result.is_err());
    assert_eq!(seen, 256);
}

#[test]
fn transfer_progress_tracks_bytes_inside_one_file_and_counts_skips() {
    let progress = Progress::default();
    progress.count.store(1, Relaxed);
    progress.total_bytes.store(1000, Relaxed);
    progress
        .stream(&mut &[0u8; 250][..], &mut io::sink())
        .unwrap();
    assert_eq!(progress.done.load(Relaxed), 0);
    assert_eq!(progress.fraction(), 0.25);
    progress.paused.store(true, Relaxed);
    assert_eq!(progress.status(), "En pause");

    let dir = tempdir().unwrap();
    let folder = dir.path().join("album");
    let dest = dir.path().join("sortie");
    fs::create_dir_all(folder.join("sous-dossier")).unwrap();
    fs::create_dir(&dest).unwrap();
    fs::write(folder.join("sous-dossier/photo"), b"abcd").unwrap();
    fs::hard_link(folder.join("sous-dossier/photo"), folder.join("lien")).unwrap();
    symlink("..", folder.join("parent")).unwrap();
    fs::write(dir.path().join("ignore"), b"diff").unwrap();
    fs::write(dest.join("ignore"), b"original").unwrap();
    let progress = Progress::default();
    *progress.apply_all.lock().unwrap() = Some(Choice::Skip);
    Job::Files(Request {
        op: Operation::Copy,
        sources: vec![folder, dir.path().join("ignore")],
        dest: dest.clone(),
        input: String::new(),
        ..Default::default()
    })
    .run(&progress)
    .unwrap();
    assert_eq!(progress.total_bytes.load(Relaxed), 4);
    assert_eq!(progress.bytes.load(Relaxed), 4);
    assert_eq!(progress.done.load(Relaxed), 1);
    assert_eq!(progress.cursor.load(Relaxed), 2);
    assert_eq!(progress.fraction(), 1.);
    assert_eq!(fs::read(dest.join("ignore")).unwrap(), b"original");
}

#[test]
fn paste_starts_and_queues_without_confirmation_and_keeps_real_conflicts() {
    // Give the app its own configuration and journal, independent of the desktop.
    let Some(home) = std::env::var_os("CALYPSO_PASTE_HOME") else {
        let root = tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("workflow_tests::paste_starts_and_queues_without_confirmation_and_keeps_real_conflicts")
            .env("CALYPSO_PASTE_HOME", root.path())
            .env("HOME", root.path())
            .env("XDG_CONFIG_HOME", root.path())
            .status().unwrap();
        assert!(result.success());
        return;
    };
    let root = PathBuf::from(home);
    let dst = root.join("dest");
    let file = root.join("copie");
    let other = root.join("coupe");
    fs::create_dir(&dst).unwrap();
    fs::write(&file, "a").unwrap();
    fs::write(&other, "b").unwrap();
    let mut app = Calypso::new(&Context::default(), Default::default());
    app.panes[0] = Pane::new(dst.clone(), View::Details, 112);
    app.clipboard.local = Some((vec![file.clone()], false));
    app.action(0, Action::Paste);
    assert!(app.dialog.is_none());
    assert!(!app.queue.running.is_empty());
    assert!(app.utility.tool == Some(Tool::Queue));
    app.clipboard.local = Some((vec![other.clone()], true));
    app.action(0, Action::Paste);
    assert!(app.clipboard.local.is_none());
    assert_eq!(app.queue.waiting.len(), 1);
    let wait = |app: &mut Calypso| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.queue.running.is_empty() {
            assert!(Instant::now() < deadline);
            app.receive();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(&mut app);
    assert!(file.exists() && !other.exists());
    assert_eq!(fs::read(dst.join("copie")).unwrap(), b"a");
    assert_eq!(fs::read(dst.join("coupe")).unwrap(), b"b");
    fs::write(&file, "nouveau").unwrap();
    app.clipboard.local = Some((vec![file], false));
    app.utility.tool = None;
    app.settings.general.show_queue = false;
    app.action(0, Action::Paste);
    assert!(app.dialog.is_none() && app.utility.tool.is_none());
    let progress = &app.queue.running[0].progress;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(conflict) = progress.conflict.lock().unwrap().as_mut() {
            assert_eq!(conflict.to, dst.join("copie"));
            conflict.answer = Some(Choice::Skip);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    wait(&mut app);
    assert_eq!(fs::read(dst.join("copie")).unwrap(), b"a");
    app.settings.general.confirm_transfers = true;
    app.action(0, Action::Paste);
    assert!(matches!(app.dialog, Some(Dialog::Confirm(..))));
    assert!(app.queue.running.is_empty());
    app.settings.general.confirm_transfers = false;
    app.action(0, Action::Op(Operation::Mkdir));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Confirm(
            Request {
                op: Operation::Mkdir,
                ..
            },
            _
        ))
    ));
}

#[test]
fn mirror_removes_only_what_was_compared() {
    let dir = tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(b.join("vieux/sous")).unwrap();
    fs::write(a.join("x"), "1234").unwrap();
    fs::write(b.join("x"), "4321").unwrap();
    fs::write(b.join("vieux/sous/f"), "f").unwrap();
    fs::write(b.join("garde.tmp"), "t").unwrap();
    let mut options = sync::Options {
        mirror: true,
        exclude: "*.tmp".into(),
        method: sync::Method::Size,
        ..Default::default()
    };
    let stop = AtomicBool::default();
    let mut plan = sync::Plan::compare(&a, &b, &options, &stop).unwrap();
    // Même taille : identiques dans ce mode, différents par contenu.
    assert_eq!((plan.same, plan.rows.len()), (1, 3));
    assert!(plan.removals().is_empty(), "rien n’est coché d’office");
    for r in &mut plan.rows {
        r.selected = true;
    }
    assert_eq!(plan.removals().len(), 1);
    let f = plan
        .rows
        .iter()
        .position(|r| r.relative.ends_with("f"))
        .unwrap();
    plan.rows[f].selected = false;
    assert!(plan.removals().is_empty(), "un dossier entamé reste");
    plan.rows[f].selected = true;
    fs::write(b.join("vieux/nouveau"), "n").unwrap();
    assert!(plan.apply(&Progress::default()).is_err());
    assert!(b.join("vieux/sous/f").exists() && b.join("garde.tmp").exists());
    options.method = sync::Method::Content;
    assert_eq!(
        sync::Plan::compare(&a, &b, &options, &stop).unwrap().same,
        0
    );
    let old: custom::Personal =
        serde_json::from_str(r#"{"syncs":{"photos":[true,false]}}"#).unwrap();
    assert!(old.syncs["photos"].both && !old.syncs["photos"].hidden);
}
#[test]
fn searches_take_regex_accents_exclusions_and_roots() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("un/node_modules")).unwrap();
    fs::create_dir(d.join("deux")).unwrap();
    fs::write(d.join("un/Été 2024.txt"), "Crème brûlée").unwrap();
    fs::write(d.join("un/node_modules/ete.txt"), "x").unwrap();
    fs::write(d.join("deux/ete.txt"), "x").unwrap();
    let count = |q: Query| query(d, Scope::Find(q)).rows.len();
    let base = Query {
        pattern: "ete".into(),
        ..Default::default()
    };
    assert_eq!(count(base.clone()), 2);
    let wide = Query {
        accents: true,
        ..base.clone()
    };
    assert_eq!(count(wide.clone()), 3);
    let mut q = wide.clone();
    q.exclude = "node_modules".into();
    assert_eq!(count(q.clone()), 2);
    q.roots = vec![d.join("un"), d.join("un"), d.join("absent")];
    assert_eq!(count(q.clone()), 1);
    q.text = "creme BRULEE".into();
    assert_eq!(count(q.clone()), 1);
    q.to = "2001-01-01".into();
    assert_eq!(count(q), 0);
    let mut q = wide;
    q.pattern = r"\d{4}".into();
    q.regex = true;
    assert_eq!(count(q), 1);
    let twins = Query {
        twins: search::Twins::Name,
        ..Default::default()
    };
    assert_eq!(query(d, Scope::Duplicates(twins)).rows.len(), 2);
    // Les recherches enregistrées avant ces options restent lisibles.
    let old: Query = serde_json::from_str(r#"{"pattern":"a","days":3}"#).unwrap();
    assert!(old.recursive && old.roots.is_empty());
}

#[test]
fn filtered_copies_keep_the_tree_and_leave_the_rest() {
    use clause::{Filter, Rule, Test};
    let dir = tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::create_dir_all(a.join("un/deux")).unwrap();
    fs::create_dir(a.join("vide")).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("un/deux/x.jpg"), "x").unwrap();
    fs::write(a.join("un/y.txt"), "y").unwrap();
    let req = Request {
        op: Operation::Move,
        sources: vec![a.clone()],
        dest: b.clone(),
        filter: Filter {
            any: false,
            rules: vec![Rule {
                not: false,
                test: Test::Name {
                    mask: "*.jpg".into(),
                    regex: false,
                },
            }],
        },
        ..Default::default()
    };
    let report = Job::Files(req.clone()).run(&Progress::default()).unwrap();
    assert!(b.join("a/un/deux/x.jpg").exists() && !b.join("a/vide").exists());
    assert!(a.join("un/y.txt").exists() && !a.join("un/deux/x.jpg").exists());
    assert_eq!(report.undo.len(), 1);
    let inside = Request {
        dest: a.join("un"),
        ..req
    };
    assert!(Job::Files(inside).run(&Progress::default()).is_err());
}
#[test]
fn collections_nest_and_filters_take_expressions() {
    let list = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
    let all = BTreeMap::from([
        ("Voyages".to_owned(), list(&["/a"])),
        ("Voyages/Bretagne".to_owned(), list(&["/a", "/b"])),
        ("Voyages2".to_owned(), list(&["/c"])),
    ]);
    assert_eq!(collection(&all, "Voyages"), list(&["/a", "/b"]));
    assert_eq!(collection(&all, "Voyages/Bretagne").len(), 2);
    let dir = tempdir().unwrap();
    for n in ["a1.txt", "a22.txt", "b.txt"] {
        fs::write(dir.path().join(n), "").unwrap();
    }
    let mut tab = Tab::new(dir.path().into());
    tab.list = scan(dir.path(), false).unwrap();
    tab.filter = r"^a\d{2}".into();
    tab.filter_regex = true;
    tab.sort_rows();
    assert_eq!(tab.filtered.len(), 1);
    tab.filter = "(".into();
    tab.refilter();
    assert!(tab.filter_bad && tab.filtered.len() == 3);
}
