use browser_core::menu_watch::Watch;

const AWAY: u64 = 800;

#[test]
fn a_press_outside_closes_a_menu_but_the_press_that_opened_it_does_not() {
    let mut w = Watch::new(true);
    assert!(!w.step(0, 90, true, true), "still held from opening");
    assert!(!w.step(50, 90, false, true));
    assert!(w.step(100, 1, true, true));
    let mut w = Watch::new(true);
    w.step(0, 0, false, true);
    assert!(!w.step(50, 0, true, true), "a press inside");
    assert!(!w.step(100, 90, true, true), "dragged out of it");
}

#[test]
fn a_menu_goes_away_by_itself_once_the_mouse_has_left_it() {
    let mut w = Watch::new(true);
    assert!(!w.step(0, 500, false, true) && !w.step(5000, 500, false, true), "it was never inside, such as with the keyboard");
    w.step(5050, 0, false, true);
    assert!(!w.step(5100, 200, false, true));
    assert!(!w.step(5100 + AWAY - 1, 200, false, true));
    assert!(w.step(5100 + AWAY, 200, false, true));
    let mut w = Watch::new(true);
    w.step(0, 0, false, true);
    w.step(50, 200, false, true);
    w.step(600, 0, false, true);
    assert!(!w.step(900, 200, false, true), "back in time");
    assert!(!w.step(5000, 20, false, true), "just beside it counts as inside");
}

#[test]
fn what_is_typed_into_waits_for_a_press_and_everything_closes_when_another_program_is_in_front() {
    let mut w = Watch::new(false);
    w.step(0, 0, false, true);
    assert!(!w.step(50, 900, false, true) && !w.step(9000, 900, false, true));
    assert!(w.step(9050, 0, false, false));
}

#[test]
fn an_extension_says_in_a_few_words_where_it_runs() {
    use browser_core::extension::reach;
    let powers = |p: &[&str]| p.iter().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(reach(&powers(&["Read and change everything on all websites", "Show notifications"])), "On all websites");
    assert_eq!(reach(&powers(&["Read and change https://a.example/*"])), "On some websites");
    assert_eq!(reach(&powers(&["Read and change bookmarks"])), "No website access");
    assert_eq!(reach(&[]), "No website access");
}
