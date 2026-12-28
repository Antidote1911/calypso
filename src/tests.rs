use super::*;
use std::fs;
use std::os::unix::fs::symlink;
use tempfile::tempdir;

fn request(op: Operation, src: &Path, dest: &Path) -> Request {
    Request {
        op,
        sources: vec![src.to_owned()],
        dest: dest.to_owned(),
        ..Default::default()
    }
}
fn tab_from(path: &Path) -> Tab {
    let mut tab = Tab::new(path.to_owned());
    tab.list = scan(path, false).unwrap();
    tab.sort_rows();
    tab
}

#[test]
fn root_banner_reserves_space_only_for_root() {
    let ctx = egui::Context::default();
    for root in [false, true] {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let window = ui.max_rect();
            let content = view::content_area(ui, root);
            if root {
                assert!(content.top() >= window.top() + 30.);
                assert_eq!(content.left(), window.left());
                assert_eq!(content.max, window.max);
            } else {
                assert_eq!(content, window);
            }
        });
        output.textures_delta.clear();
        let warning = output.shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Text(text) if text.galley.text().contains("ROOT")),
        );
        assert_eq!(warning, root);
    }
}

#[test]
fn sort_and_filter_update_the_selection() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    fs::create_dir(d.join("Zulu")).unwrap();
    fs::write(d.join("alpha.txt"), b"abc").unwrap();
    fs::write(d.join("BETA.txt"), b"longer").unwrap();
    fs::write(d.join(".hidden"), b"test").unwrap();
    let mut tab = tab_from(d);
    assert_eq!(tab.entry(0).name, "Zulu");
    assert_eq!(tab.list.hidden, 1);
    assert_eq!(scan(d, true).unwrap().rows.len(), 4);
    tab.select(1, false, false);
    tab.select(2, false, true);
    assert_eq!(tab.selection.bytes, 9);
    tab.sort = Column::Size;
    tab.reverse = true;
    tab.sort_rows();
    assert_eq!(tab.entry(0).name, "Zulu");
    assert_eq!(tab.entry(1).name, "BETA.txt");
    tab.filter = "beta".into();
    tab.refilter();
    assert_eq!(tab.filtered.len(), 1);
    assert_eq!(tab.selection.paths.len(), 1);
    assert_eq!(tab.selection.bytes, 6);
    tab.select(0, true, false);
    assert!(tab.selection.paths.is_empty());
}

#[test]
fn navigating_back_then_elsewhere_discards_forward_history() {
    let mut tab = Tab::new("/a".into());
    tab.visit("/b".into());
    tab.visit("/c".into());
    assert!(tab.travel(true));
    assert_eq!(tab.path, Path::new("/b"));
    assert!(tab.travel(false));
    assert!(tab.travel(true));
    tab.visit("/d".into());
    assert!(!tab.travel(false));
    assert_eq!(tab.path, Path::new("/d"));
}

#[test]
fn recursive_copy_preserves_links_and_does_not_follow_them() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(src.join("inner")).unwrap();
    fs::create_dir(&dst).unwrap();
    fs::write(src.join("inner/note"), "contenu").unwrap();
    symlink("..", src.join("inner/boucle")).unwrap();
    request(Operation::Copy, &src, &dst).run().unwrap();
    assert_eq!(
        fs::read_to_string(dst.join("src/inner/note")).unwrap(),
        "contenu"
    );
    assert_eq!(
        fs::read_link(dst.join("src/inner/boucle")).unwrap(),
        Path::new("..")
    );
    assert_eq!(fs::read_dir(dst).unwrap().count(), 1);
}

#[test]
fn copy_refuses_descendants_including_aliases() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("source");
    let child = src.join("child");
    let alias = tmp.path().join("alias");
    fs::create_dir_all(&child).unwrap();
    symlink(&child, &alias).unwrap();
    assert!(request(Operation::Copy, &src, &alias).run().is_err());
    assert_eq!(fs::read_dir(&child).unwrap().count(), 0);
}

#[test]
fn neither_copy_move_nor_rename_replaces_an_existing_file() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("example");
    let out = tmp.path().join("dest");
    fs::create_dir(&out).unwrap();
    fs::write(&src, "a").unwrap();
    fs::write(out.join("example"), "b").unwrap();
    for op in [Operation::Copy, Operation::Move] {
        assert!(request(op, &src, &out).run().is_err());
        assert_eq!(fs::read_to_string(&src).unwrap(), "a");
        assert_eq!(fs::read_to_string(out.join("example")).unwrap(), "b");
    }
    let mut req = request(Operation::Rename, &src, tmp.path());
    fs::write(tmp.path().join("taken"), "c").unwrap();
    req.input = "taken".into();
    assert!(req.run().is_err());
    assert_eq!(fs::read_to_string(tmp.path().join("taken")).unwrap(), "c");
    req.input = "libre".into();
    req.run().unwrap();
    request(Operation::Move, &tmp.path().join("libre"), &out)
        .run()
        .unwrap();
    assert_eq!(fs::read_to_string(out.join("libre")).unwrap(), "a");
    assert!(!tmp.path().join("libre").exists());
}

#[test]
fn names_must_be_single_path_components() {
    for s in ["", "  ", ".", "..", "../escape", "a/b", "/tmp"] {
        assert!(!valid_name(s))
    }
    assert!(valid_name("Dossier d’été"));
}

#[test]
fn aborted_copy_cleans_the_staging_directory() {
    let tmp = tempdir().unwrap();
    let source = tmp.path().join("folder");
    let dest = tmp.path().join("other");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&dest).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(source.join("socket")).unwrap();
    assert!(request(Operation::Copy, &source, &dest).run().is_err());
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
}

#[test]
fn preview_reads_bounded_text_and_images() {
    let tmp = tempdir().unwrap();
    let txt = tmp.path().join("texte");
    fs::write(&txt, "t".repeat(30000)).unwrap();
    assert!(matches!(preview(&txt, 960).unwrap(), Preview::Reader(_)));
    fs::write(&txt, [0, 1, 2]).unwrap();
    assert!(matches!(preview(&txt, 960).unwrap(), Preview::Unsupported));
    let image = tmp.path().join("pic.png");
    image::RgbImage::new(1200, 600).save(&image).unwrap();
    assert!(
        matches!(preview(&image, 960).unwrap(),Preview::Picture(pic) if pic.resolution()==[960,480])
    );
}

#[test]
fn launcher_passes_unmodified_paths_as_separate_arguments() {
    use launchers::Argument;
    let selected = BTreeSet::from([
        PathBuf::from("/tmp/a b.jpg"),
        PathBuf::from("/tmp/été (1).png"),
    ]);
    let folder = Path::new("/tmp/Dossier actif");
    let mut launcher = Launcher {
        name: "Images".into(),
        command: "visionneuse --title 'Album été'".into(),
        argument: Argument::Selection,
        ..Default::default()
    };
    let cmd = launcher.prepare(folder, &selected).unwrap();
    assert_eq!(cmd.get_program(), "visionneuse");
    assert_eq!(cmd.get_current_dir(), Some(folder));
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["--title", "Album été", "/tmp/a b.jpg", "/tmp/été (1).png"]
    );
    assert!(launcher.prepare(folder, &BTreeSet::new()).is_err());
    launcher.argument = Argument::Folder;
    let cmd = launcher.prepare(folder, &selected).unwrap();
    assert_eq!(cmd.get_args().last(), Some(folder.as_os_str()));
    launcher.command = "application 'inachevé".into();
    assert!(launcher.prepare(folder, &selected).is_err());
    launcher.command = "./programme".into();
    assert!(launcher.prepare(folder, &selected).is_err());
}

#[test]
fn desktop_launcher_uses_gio_and_respects_argument_mode() {
    let launcher = Launcher {
        name: "Photos".into(),
        desktop: Some("/opt/Mes apps/photos.desktop".into()),
        ..Default::default()
    };
    let selected = BTreeSet::from([PathBuf::from("/tmp/photo.png")]);
    let cmd = launcher.prepare(Path::new("/tmp"), &selected).unwrap();
    assert_eq!(cmd.get_program(), "gio");
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        ["launch", "/opt/Mes apps/photos.desktop"]
    );
}

#[test]
fn preferences_migrate_bars_once_and_keep_a_copy() {
    use launchers::Argument;
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("config/calypso/preferences.json");
    let copy = path.with_extension("json.avant-0.4");
    assert_eq!(Preferences::load(&path).unwrap(), Preferences::default());
    let mut prefs = Preferences {
        sizes: [64, 208],
        views: [View::Thumbnails, View::Tiles],
        dark: true,
        ..Default::default()
    };
    prefs.save(&path).unwrap();
    assert_eq!(Preferences::load(&path).unwrap(), prefs);
    assert!(!copy.exists());

    // Fichier de la version 0.3, avec ses quatre réglages séparés.
    let old = r##"{
        "dark": true,
        "sizes": [0, 9999],
        "toolbar": ["Copier", "Doublons"],
        "personal": {
            "menus": {"Aller": ["#3"]},
            "scripts": {"trier": "commande Actualiser"},
            "buttons": ["@trier"],
            "floating": true
        },
        "launchers": [{
            "name": "Photothèque", "command": "photos", "icon": "photos",
            "argument": "Folder", "toolbar": "Operations", "compact": true
        }]
    }"##;
    fs::write(&path, old).unwrap();
    let new = Preferences::load(&path).unwrap();
    assert_eq!(fs::read_to_string(&copy).unwrap(), old);
    assert_eq!(new.sizes, [thumbnails::MIN, thumbnails::MAX]);
    let setup = new.bars.clone().unwrap();
    assert_eq!(
        setup.launchers(),
        [Launcher {
            name: "Photothèque".into(),
            command: "photos".into(),
            icon: "photos".into(),
            toolbar: Toolbar::Operations,
            argument: Argument::Folder,
            compact: true,
            ..Default::default()
        }]
    );
    assert_eq!(
        setup.commands_in("operations"),
        ["copy", "duplicates", "utilities"]
    );
    assert!(setup.bars[3].visible);
    assert_eq!(setup.bars[0].items[2].items.len(), 1);
    assert_eq!(new.personal.scripts.len(), 1);

    // Une fois repris, les anciens réglages ne reviennent plus.
    prefs = new.clone();
    prefs.save(&path).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    for gone in [
        "\"toolbar\": [",
        "\"launchers\": [",
        "\"menus\": {",
        "\"buttons\"",
    ] {
        assert!(!text.contains(gone), "{gone}");
    }
    assert_eq!(Preferences::load(&path).unwrap(), new);

    fs::write(&path, "JSON incomplet").unwrap();
    assert!(Preferences::load(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "JSON incomplet");
}

#[test]
fn image_thumbnail_fits_the_box_without_distortion() {
    let tmp = tempdir().unwrap();
    for suffix in ["PNG", "jpg", "gif", "bmp", "webp", "tiff"] {
        let file = tmp.path().join(format!("été.{suffix}"));
        let image = image::RgbImage::new(192, 96);
        image.save(&file).unwrap();
        assert!(is_image(&file));
        assert_eq!(picture(&file, 64).unwrap().resolution(), [64, 32]);
        assert_eq!(picture(&file, 256).unwrap().resolution(), [192, 96]);
    }
    let file = tmp.path().join("incorrect.jpg");
    fs::write(&file, b"broken").unwrap();
    assert!(picture(&file, 64).is_err());
}

#[test]
fn vector_thumbnail_preserves_aspect_ratio() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("rectangle.svg");
    fs::write(&p,r#"<svg xmlns="http://www.w3.org/2000/svg" width="50" height="100"><rect width="50" height="100" fill="red"/></svg>"#).unwrap();
    let img = picture(&p, 112).unwrap();
    assert_eq!(img.resolution(), [56, 112]);
    assert_eq!(img.pixels()[0], Color32::RED);
}

#[test]
fn dropping_into_the_same_folder_does_nothing() {
    let files = [PathBuf::from("/a/x"), PathBuf::from("/b/y")];
    assert!(view::dropped(&files[..1], "/a".into(), false).is_none());
    assert!(view::dropped(&files, "/a/x".into(), true).is_none());
    match view::dropped(&files, "/a".into(), true) {
        Some(Action::Drop(f, dest, true)) => {
            assert_eq!(f, [PathBuf::from("/b/y")]);
            assert_eq!(dest, Path::new("/a"));
        }
        _ => panic!("transfert attendu"),
    }
}

#[test]
fn big_copies_resume_inside_the_file() {
    use crate::files::copy_resumable;
    let d = tempfile::tempdir().unwrap();
    let (src, dest) = (d.path().join("source"), d.path().join("copie"));
    let data: Vec<u8> = (0..500_000u32).map(|i| (i * 7 % 251) as u8).collect();
    fs::write(&src, &data).unwrap();
    let p = jobs::Progress::default();
    // `None` : verrou encore tenu, un instant, par un programme d'un autre test.
    let run = || {
        for _ in 0..50 {
            let done = copy_resumable(&src, d.path(), &dest, 65_536, &p);
            if !matches!(done, Ok(None)) {
                return done;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(None)
    };
    run().unwrap().unwrap();
    // Retrouver le nom du partiel, puis simuler une coupure au milieu.
    fs::remove_file(&dest).unwrap();
    fs::create_dir(&dest).unwrap();
    assert!(run().is_err());
    let find = || {
        let list = fs::read_dir(d.path()).unwrap().flatten();
        let mut list = list.filter(|f| f.file_name().to_string_lossy().ends_with(".partiel"));
        list.next().map(|f| f.path())
    };
    let part = find().unwrap();
    fs::remove_dir(&dest).unwrap();
    let mut half = data[..200_000].to_vec();
    // La dernière part a pu être mal écrite.
    half[199_000..].fill(0);
    fs::write(&part, &half).unwrap();
    let before = p.bytes.load(std::sync::atomic::Ordering::Relaxed);
    run().unwrap().unwrap();
    let copied = p.bytes.load(std::sync::atomic::Ordering::Relaxed) - before;
    assert_eq!(copied, 500_000 - 3 * 65_536);
    assert_eq!(fs::read(&dest).unwrap(), data);
    assert!(find().is_none());
    // Un partiel étranger est refait depuis le début.
    fs::remove_file(&dest).unwrap();
    fs::write(&part, vec![9; 300_000]).unwrap();
    run().unwrap().unwrap();
    assert_eq!(fs::read(&dest).unwrap(), data);
    // Un arrêt voulu ne laisse rien.
    fs::remove_file(&dest).unwrap();
    fs::write(&part, &data[..200_000]).unwrap();
    p.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(run().is_err());
}
