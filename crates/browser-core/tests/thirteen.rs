use browser_core::saved_groups::{SavedGroups, SavedTab};

fn tab(url: &str, title: &str) -> SavedTab {
    SavedTab { url: url.into(), title: title.into() }
}

#[test]
fn new_tabs_in_a_saved_group_survive_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let mut groups = SavedGroups::open(dir.path()).unwrap();
    let tabs = vec![tab("https://a.test/", "A"), tab(browser_core::stores::HOME, ""), tab(browser_core::stores::HOME, "")];
    let id = groups.keep(None, "Work", "blue", tabs.clone()).unwrap();
    assert_eq!(SavedGroups::open(dir.path()).unwrap().get(id).unwrap().tabs, tabs);
}

#[test]
fn a_group_stays_when_its_tabs_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut groups = SavedGroups::open(dir.path()).unwrap();
    let id = groups.keep(None, "Work", "green", vec![tab("https://a.test/", "A"), tab("https://b.test/", "B")]).unwrap();
    // Not loaded yet after a restart, and then without any page at all.
    assert_eq!(groups.keep(Some(id), "Work", "green", vec![tab("https://a.test/", ""), tab("https://b.test/", "B")]).unwrap(), id);
    assert_eq!(groups.get(id).unwrap().tabs[0].title, "A");
    groups.keep(Some(id), "Work", "red", Vec::new()).unwrap();
    let again = SavedGroups::open(dir.path()).unwrap();
    assert_eq!((again.get(id).unwrap().tabs.len(), again.get(id).unwrap().color.as_str()), (2, "red"));
}

#[test]
fn a_deleted_group_never_gives_its_number_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let mut groups = SavedGroups::open(dir.path()).unwrap();
    let first = groups.keep(None, "One", "blue", Vec::new()).unwrap();
    groups.remove(first).unwrap();
    let mut again = SavedGroups::open(dir.path()).unwrap();
    assert!(again.all().is_empty());
    let second = again.keep(Some(first), "Two", "blue", Vec::new()).unwrap();
    assert_ne!(first, second);
}

#[test]
fn groups_move_take_tabs_and_change_their_look() {
    let dir = tempfile::tempdir().unwrap();
    let mut groups = SavedGroups::open(dir.path()).unwrap();
    let [a, b] = ["A", "B"].map(|n| groups.keep(None, n, "blue", Vec::new()).unwrap());
    groups.place(b, 0).unwrap();
    groups.add_tab(a, tab("https://a.test/", "A")).unwrap();
    groups.edit(a, "Study", "no colour").unwrap();
    let again = SavedGroups::open(dir.path()).unwrap();
    assert_eq!(again.all().iter().map(|g| (g.name.as_str(), g.color.as_str(), g.tabs.len())).collect::<Vec<_>>(), [("B", "blue", 0), ("Study", "grey", 1)]);
}

#[test]
fn a_file_changed_by_hand_opens_no_strange_addresses() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("groups.json"), r#"{"list":[{"id":4,"name":"X","color":"red","tabs":[{"url":"file:///c:/secret"},{"url":"https://a.test/"}]},{"id":4,"name":"Y","color":"red"}]}"#).unwrap();
    let groups = SavedGroups::open(dir.path()).unwrap();
    assert_eq!((groups.all().len(), groups.all()[0].tabs.len()), (1, 1));
}
