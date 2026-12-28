//! What is there after a restart. The second program is this one, started again.

use std::path::Path;
use std::process::Command;

use dust_view::*;

/// Runs a script on a page of a site and gives what it logs.
fn run(script: &str) -> String {
    let mut said = String::new();
    let at = Url::parse("https://site.test/").unwrap();
    snapshot_with_log(Source::Html(&format!("<script>{script}</script>"), &at), 50, Some(50), 1.0, &mut |_, text| said += text).unwrap();
    said
}

#[test]
fn part() {
    let (Ok(folder), Ok(what)) = (std::env::var("DUST_TEST_PROFILE"), std::env::var("DUST_TEST_PART")) else { return };
    open_profile(Path::new(&folder)).unwrap();
    assert!(open_profile(Path::new(&folder)).is_err());
    let look = "console.log(document.cookie + '|' + localStorage.length + localStorage.a)";
    match what.as_str() {
        "write" => {
            run("document.cookie = 'long=1; max-age=1000'; document.cookie = 'short=2'; localStorage.a = 'ü'; localStorage.b = 1; delete localStorage.b");
            save_profile().unwrap();
        }
        "read" => {
            assert_eq!(run(look), "long=1|1ü");
            clear_profile().unwrap();
            assert_eq!(run(look), "|0undefined");
        }
        _ => assert_eq!(run(look), "|0undefined"),
    }
}

#[test]
fn outlasts_the_program() {
    let folder = std::env::temp_dir().join(format!("dust-view-test-{}", std::process::id()));
    let start = |what: &str| {
        let out = Command::new(std::env::current_exe().unwrap()).args(["part", "--exact"]).env("DUST_TEST_PROFILE", &folder).env("DUST_TEST_PART", what).output().unwrap();
        assert!(out.status.success(), "{what}: {}", String::from_utf8_lossy(&out.stdout));
    };
    start("write");
    let files: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 3, "{files:?}");
    for file in &files {
        let data = std::fs::read(file).unwrap();
        assert!(!data.windows(4).any(|w| w == b"long" || w == b"site"), "nothing can be read in {file:?}");
    }
    start("read");
    start("after clearing");
    // Files that are broken are no reason to fail.
    start("write");
    for file in files.iter().filter(|f| !f.ends_with("lock")) {
        std::fs::write(file, b"broken").unwrap();
    }
    start("broken");
    std::fs::remove_dir_all(&folder).unwrap();
}
