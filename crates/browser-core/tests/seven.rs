//! What came with 0.7: looks, tab groups, the list of downloads, profiles, extensions and media.

use browser_core::{download_log::*, extension::*, groups::*, json_file, look::*, media::Media, profiles::*, stores::*};
use std::fs;

mod look {
    use super::*;

    fn readable(p: &Palette, what: &str) {
        for s in ["strip", "bar", "page", "field"] {
            for (part, least) in [("text", 4.5), ("muted", 4.5), ("ink", 4.5), ("danger", 4.5)] {
                let name = format!("{s}-{part}");
                let got = contrast(&p[s], &p[name.as_str()]);
                assert!(got >= least, "{what}: {name} {} on {} is only {got:.2}", p[name.as_str()], p[s]);
            }
        }
        assert!(contrast(&p["accent"], &p["on-accent"]) >= 4.5, "{what}: text on the accent");
    }

    #[test]
    fn every_colour_dust_offers_is_readable_in_light_and_dark() {
        for (name, color) in SWATCHES {
            let style = Style { color: (!color.is_empty()).then(|| color.to_string()), ..Default::default() };
            for dark in [false, true] {
                readable(&palette(&style, dark), &format!("{name}, dark {dark}"));
            }
        }
        readable(&private_palette(), "private");
    }

    #[test]
    fn any_colour_at_all_stays_readable() {
        for color in ["#ffffff", "#000000", "#ffff00", "#0000ff", "#ff00ff", "#7f7f7f", "#00ff00", "#010203"] {
            for dark in [false, true] {
                readable(&palette(&Style { color: Some(color.into()), ..Default::default() }, dark), color);
                for part in PARTS {
                    let mut style = Style::default();
                    let own = if dark { &mut style.dark } else { &mut style.light };
                    own.insert(part.to_string(), color.into());
                    let p = palette(&style, dark);
                    readable(&p, &format!("{part} {color} dark {dark}"));
                }
            }
        }
    }

    #[test]
    fn a_part_gets_exactly_the_colour_that_was_chosen_only_in_its_own_mode() {
        let mut style = Style::default();
        style.light.insert("strip".into(), "#123456".into());
        assert_eq!(palette(&style, false)["strip"], "#123456");
        assert_eq!(palette(&style, true)["strip"], palette(&Style::default(), true)["strip"]);
    }

    #[test]
    fn a_text_colour_that_cannot_be_read_is_not_used() {
        let mut style = Style::default();
        style.light.insert("text".into(), "#ffffff".into());
        style.light.insert("strip".into(), "#101010".into());
        let p = palette(&style, false);
        assert_eq!(p["strip-text"], "#ffffff");
        assert_ne!(p["page-text"], "#ffffff");
    }

    #[test]
    fn nonsense_is_cleaned_away() {
        let mut look: Look = serde_json::from_value(serde_json::json!({
            "style": { "color": "red;}", "light": { "strip": "#12345", "page": "#AABBCC", "evil": "#000000" }, "corners": 99, "font": "Papyrus" },
            "buttons": ["devtools", "nothing", "devtools", "downloads"], "density": "huge", "dim": 500,
        })).unwrap_or_default();
        look.clean();
        assert_eq!(look.style.color, None);
        assert_eq!(look.style.light.into_iter().collect::<Vec<_>>(), [("page".to_string(), "#aabbcc".to_string())]);
        assert!(look.style.corners <= 20 && look.dim <= 90);
        assert_eq!(look.style.font, "dust");
        assert_eq!(look.density, "normal");
        assert_eq!(look.buttons, ["devtools", "downloads"]);
    }

    #[test]
    fn a_look_survives_a_restart_and_an_empty_file_gives_the_normal_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut look = Look::load(dir.path()).unwrap();
        assert_eq!(look, Look::default());
        assert!(look.buttons.iter().any(|b| b == "downloads"));
        look.style.color = Some("#3b6fd4".into());
        look.saved.push(Saved { name: "Mine".into(), style: look.style.clone(), back: None });
        look.save(dir.path()).unwrap();
        assert_eq!(Look::load(dir.path()).unwrap(), look);
    }

    #[test]
    fn only_a_real_picture_becomes_the_background() {
        assert!(is_picture("data:image/jpeg;base64,/9j/4AAQ+w=="));
        for bad in ["https://a.test/x.png", "data:text/html;base64,AAAA", "data:image/svg+xml;base64,AAAA", "data:image/png;base64,AA\")AA", "", "data:image/png;base64,"] {
            assert!(!is_picture(bad), "{bad}");
        }
    }
}

mod groups {
    use super::*;

    #[test]
    fn a_tab_dropped_inside_a_group_joins_it() {
        assert_eq!(after_move(&[Some(1), None, Some(1)], 1), Some(1));
    }
    #[test]
    fn a_tab_pulled_away_from_its_group_leaves_it() {
        assert_eq!(after_move(&[Some(1), None, Some(1)], 2), None);
        assert_eq!(after_move(&[None, None, Some(1), Some(1)], 0), None);
    }
    #[test]
    fn a_tab_at_the_edge_of_its_group_stays_in_it() {
        assert_eq!(after_move(&[None, Some(1), Some(1)], 1), Some(1));
        assert_eq!(after_move(&[Some(1), Some(1), Some(2)], 1), Some(1));
    }
    #[test]
    fn a_tab_beside_a_group_does_not_join_it() {
        assert_eq!(after_move(&[None, Some(1), Some(1)], 0), None);
    }
    #[test]
    fn the_only_tab_of_a_group_takes_it_along() {
        assert_eq!(after_move(&[None, None, Some(3)], 2), Some(3));
        assert_eq!(after_move(&[Some(2), Some(3), Some(2)], 1), Some(2));
    }
    #[test]
    fn tabs_of_a_group_are_brought_together() {
        let mut tabs = vec![('a', None), ('b', Some(1)), ('c', None), ('d', Some(1)), ('e', Some(2))];
        gather(&mut tabs, |t| t.1);
        assert_eq!(tabs.iter().map(|t| t.0).collect::<String>(), "abdce");
    }
    #[test]
    fn groups_come_back_after_a_restart_and_old_files_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::open(dir.path());
        fs::write(dir.path().join("session.json"), r#"{"urls":["https://a.test/"],"active":0}"#).unwrap();
        assert!(store.load().unwrap().groups.is_empty());
        let session = Session { urls: vec!["https://a.test/".into(), "https://b.test/".into()], active: 1, pinned: 0,
            groups: vec![Group { name: "Work".into(), color: "blue".into(), folded: true, ..Group::default() }], grouped: vec![None, Some(0)],
            splits: vec![browser_core::split::Split::new(0, 1)] };
        store.save(&session).unwrap();
        assert_eq!(store.load().unwrap(), session);
        // A damaged number must not point at a group that is not there.
        store.save(&Session { grouped: vec![Some(9)], splits: vec![browser_core::split::Split::new(1, 9)], ..session }).unwrap();
        assert_eq!(store.load().unwrap().grouped, [None, None]);
        assert!(store.load().unwrap().splits.is_empty());
    }
    #[test]
    fn a_group_has_a_short_name_and_a_known_colour() {
        let g = Group::new(&format!("  {}  ", "x".repeat(200)), "javascript");
        assert!(g.name.len() <= 40 && g.color == GROUP_COLORS[0]);
        assert_eq!(Group::new(" Work ", "green"), Group { name: "Work".into(), color: "green".into(), ..Group::default() });
    }
}

mod downloads {
    use super::*;

    fn done(name: &str) -> Logged {
        Logged { id: 0, path: format!("C:\\d\\{name}").into(), from: "a.test".into(), size: 5, at: 9, end: End::Done }
    }

    #[test]
    fn the_list_is_kept_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = DownloadLog::open(dir.path()).unwrap();
        log.add(done("a.txt")).unwrap();
        let b = log.add(done("b.txt")).unwrap();
        let log = DownloadLog::open(dir.path()).unwrap();
        assert_eq!(log.items().iter().map(Logged::name).collect::<Vec<_>>(), ["b.txt", "a.txt"]);
        assert_ne!(log.items()[0].id, log.items()[1].id);
        assert_eq!(log.items()[0].id, b);
    }
    #[test]
    fn one_can_be_removed_and_all_can_be_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = DownloadLog::open(dir.path()).unwrap();
        let a = log.add(done("a.txt")).unwrap();
        log.add(done("b.txt")).unwrap();
        log.remove(a).unwrap();
        assert_eq!(log.items().len(), 1);
        log.clear().unwrap();
        assert!(DownloadLog::open(dir.path()).unwrap().items().is_empty());
    }
    #[test]
    fn it_does_not_grow_without_end() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = DownloadLog::open(dir.path()).unwrap();
        for i in 0..210 { log.add(done(&i.to_string())).unwrap(); }
        assert_eq!((log.items().len(), log.items()[0].name()), (200, "209".to_string()));
    }
}

mod profiles {
    use super::*;

    #[test]
    fn there_is_always_a_first_profile_in_the_old_place() {
        let dir = tempfile::tempdir().unwrap();
        let p = Profiles::load(dir.path()).unwrap();
        assert_eq!((p.list.len(), p.list[0].id.as_str()), (1, FIRST));
        assert_eq!(p.folder(dir.path(), FIRST), Some(dir.path().to_owned()));
    }
    #[test]
    fn a_new_profile_has_its_own_folder_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let id = Profiles::change(dir.path(), |p| p.add(" Work ", "blue")).unwrap();
        let p = Profiles::load(dir.path()).unwrap();
        assert_eq!(p.get(&id).unwrap().name, "Work");
        let folder = p.folder(dir.path(), &id).unwrap();
        assert!(folder.starts_with(dir.path().join("Profiles")) && folder != dir.path().join("Profiles"));
        let other = Profiles::change(dir.path(), |p| p.add("", "nothing")).unwrap();
        assert_ne!(id, other);
        assert!(!Profiles::load(dir.path()).unwrap().get(&other).unwrap().name.is_empty());
    }
    #[test]
    fn an_unknown_or_dangerous_name_has_no_folder() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("profiles.json"), r#"{"list":[{"id":"..","name":"x","color":"blue"},{"id":"a/b","name":"y","color":"blue"}],"start":".."}"#).unwrap();
        let p = Profiles::load(dir.path()).unwrap();
        assert_eq!((p.list.len(), p.start.as_str()), (1, FIRST));
        for id in ["..", "a/b", "nobody", "C:\\"] { assert_eq!(p.folder(dir.path(), id), None, "{id}"); }
    }
    #[test]
    fn removing_a_profile_deletes_only_its_folder_and_never_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let id = Profiles::change(dir.path(), |p| p.add("Work", "blue")).unwrap();
        let folder = Profiles::load(dir.path()).unwrap().folder(dir.path(), &id).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(dir.path().join("history.json"), "[]").unwrap();
        Profiles::change(dir.path(), |p| p.start = id.clone()).unwrap();
        delete(dir.path(), &id).unwrap();
        assert!(!folder.exists() && dir.path().join("history.json").exists());
        assert_eq!(Profiles::load(dir.path()).unwrap().start, FIRST);
        assert!(delete(dir.path(), FIRST).is_err());
        assert!(dir.path().join("history.json").exists());
    }
}

mod extensions {
    use super::*;

    fn folder(manifest: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("manifest.json"), manifest).unwrap();
        dir
    }

    #[test]
    fn says_in_plain_words_what_an_extension_can_do() {
        let dir = folder(r#"{"manifest_version":3,"name":"Reader","version":"1.2","permissions":["storage","tabs","madeUp"],"host_permissions":["<all_urls>"],"options_page":"o.html","action":{"default_popup":"p.html"}}"#);
        let m = Manifest::read(dir.path()).unwrap();
        assert_eq!((m.name.as_str(), m.version.as_str(), m.options.as_deref(), m.popup.as_deref()), ("Reader", "1.2", Some("o.html"), Some("p.html")));
        assert!(m.powers.iter().any(|p| p == "Read and change everything on all websites"));
        assert!(m.powers.iter().any(|p| p.contains("madeUp")), "an unknown permission is shown as it is");
        assert!(!m.powers.iter().any(|p| p.contains("storage")), "harmless ones are left out");
    }
    #[test]
    fn pages_that_run_scripts_on_all_sites_count_as_reading_them() {
        let dir = folder(r#"{"manifest_version":2,"name":"X","version":"1","permissions":["*://*/*"],"content_scripts":[{"matches":["https://a.test/*"]}],"options_ui":{"page":"o.html"},"browser_action":{"default_popup":"p.html"}}"#);
        let m = Manifest::read(dir.path()).unwrap();
        assert!(m.powers.iter().any(|p| p == "Read and change everything on all websites"));
        assert_eq!((m.options.as_deref(), m.popup.as_deref()), (Some("o.html"), Some("p.html")));
        let one = folder(r#"{"manifest_version":3,"name":"X","version":"1","content_scripts":[{"matches":["https://a.test/*"]}]}"#);
        assert_eq!(Manifest::read(one.path()).unwrap().powers, ["Read and change https://a.test/*"]);
    }
    #[test]
    fn a_translated_name_is_looked_up() {
        let dir = folder(r#"{"manifest_version":3,"name":"__MSG_appName__","version":"1","default_locale":"en"}"#);
        fs::create_dir_all(dir.path().join("_locales/en")).unwrap();
        fs::write(dir.path().join("_locales/en/messages.json"), "\u{feff}{\"appname\":{\"message\":\"Nice name\"}}").unwrap();
        assert_eq!(Manifest::read(dir.path()).unwrap().name, "Nice name");
    }
    #[test]
    fn something_else_is_refused_in_plain_words() {
        assert!(Manifest::read(tempfile::tempdir().unwrap().path()).unwrap_err().contains("extension"));
        assert!(Manifest::read(folder("{").path()).is_err());
        assert!(Manifest::read(folder(r#"{"name":"theme"}"#).path()).is_err());
    }
    #[test]
    fn pages_of_an_extension_cannot_point_outside_it() {
        let dir = folder(r#"{"manifest_version":3,"name":"X","version":"1","options_page":"https://evil.test/","action":{"default_popup":"//evil.test/x"}}"#);
        let m = Manifest::read(dir.path()).unwrap();
        assert_eq!((m.options, m.popup), (None, None));
    }
    #[test]
    fn a_folder_inside_the_archive_is_found() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("inner")).unwrap();
        fs::write(dir.path().join("inner/manifest.json"), "{}").unwrap();
        assert_eq!(find_root(dir.path()), Some(dir.path().join("inner")));
        assert_eq!(find_root(tempfile::tempdir().unwrap().path()), None);
    }
    #[test]
    fn the_header_of_a_crx_file_is_taken_off() {
        let mut three = b"Cr24\x03\0\0\0\x04\0\0\0abcd".to_vec();
        three.extend(b"PK\x03\x04rest");
        assert_eq!(zip_part(&three), Some(&b"PK\x03\x04rest"[..]));
        let mut two = b"Cr24\x02\0\0\0\x02\0\0\0\x03\0\0\0kksss".to_vec();
        two.extend(b"PK\x03\x04");
        assert_eq!(zip_part(&two), Some(&b"PK\x03\x04"[..]));
        assert_eq!(zip_part(b"PK\x03\x04"), Some(&b"PK\x03\x04"[..]));
        for bad in [&b"Cr24\x03\0\0\0\xff\xff\xff\xffx"[..], b"Cr24", b"MZ", b""] { assert_eq!(zip_part(bad), None); }
    }
}

mod media {
    use super::*;

    #[test]
    fn reads_what_a_page_says_and_doubts_the_rest() {
        let m = Media::parse(r#"{"title":"Song","artist":"Band","paused":false,"at":12.5,"length":200,"volume":0.5,"muted":false,"picture":true}"#).unwrap();
        assert_eq!((m.title.as_str(), m.artist.as_str(), m.paused, m.at, m.length, m.picture), ("Song", "Band", false, 12.5, 200.0, true));
        for odd in ["null", "", "[]", "7", r#"{"title":4}"#] { assert_eq!(Media::parse(odd), None, "{odd}"); }
        let long = Media::parse(&format!(r#"{{"title":"{}","paused":true,"at":900,"length":10,"volume":7}}"#, "x".repeat(5000))).unwrap();
        assert!(long.title.len() <= 200 && long.at <= long.length && long.volume <= 1.0);
    }
}

#[test]
fn a_bookmark_can_be_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = FavoritesStore::open(dir.path()).unwrap();
    store.toggle(PageEntry { url: "https://a.test/".into(), title: "A".into(), at: 1, ..Default::default() }).unwrap();
    store.rename("https://a.test/", "  Better  ").unwrap();
    store.rename("https://a.test/", "   ").unwrap();
    let kept: Vec<PageEntry> = json_file::load(&dir.path().join("favorites.json")).unwrap();
    assert_eq!(kept[0].title, "Better");
}

#[test]
fn passwords_are_saved_unless_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = SettingsStore::open(dir.path()).unwrap();
    assert!(s.save_passwords() && !s.autofill());
    s.set_save_passwords(false).unwrap();
    s.set_autofill(true).unwrap();
    let s = SettingsStore::open(dir.path()).unwrap();
    assert!(!s.save_passwords() && s.autofill());
}
