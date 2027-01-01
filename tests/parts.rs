//! Parts that need no window: files, saved data, releases, containers.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use gtk::glib;
use serde_json::json;
use xorez_terminal::options::Environment;
use xorez_terminal::store::{self, Layout, SavedTab, SavedWindow};
use xorez_terminal::terminal::{count_matches, short_folder};
use xorez_terminal::uninstall::{self, Kind, Outcome};
use xorez_terminal::userdata::{self, UserData};
use xorez_terminal::{containers, defaultterm, dirs, identity, integration, paths, process};
use xorez_terminal::{releases, search, shells, update, window};

/// A folder that is deleted at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let name = std::env::temp_dir().join("xorez-test-XXXXXX");
        Folder(glib::mkdtemp(name).expect("a folder"))
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A home folder of its own. One test at a time, because all share the
/// environment, and always the same folder, because GLib remembers it.
fn home() -> (MutexGuard<'static, ()>, Folder) {
    static ONE: Mutex<()> = Mutex::new(());
    let guard = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    let name = format!("xorez-home-{}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));
    fs::create_dir_all(&folder.0).unwrap();
    std::env::set_var("HOME", &folder.0);
    for (name, place) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_DATA_HOME", ".local/share"),
    ] {
        std::env::set_var(name, folder.0.join(place));
    }
    (guard, folder)
}

// Paths

#[test]
fn host_of_an_ssh_command() {
    for (words, host) in [
        (vec!["web"], Some("web")),
        (vec!["me@web"], Some("web")),
        (vec!["-p", "22", "me@web", "ls"], Some("web")),
        (vec!["-p22", "web"], Some("web")),
        (vec!["-4v", "-i", "key", "web"], Some("web")),
        (vec!["ssh://me@web/x"], Some("web")),
        (vec!["-v"], None),
        (vec![], None),
    ] {
        let words: Vec<String> = words.into_iter().map(String::from).collect();
        assert_eq!(paths::ssh_host(&words).as_deref(), host, "{words:?}");
    }
}

#[test]
fn files_named_in_output() {
    let folder = Folder::new();
    let file = folder.write("a.py", "x");
    let find = |text| paths::resolve(text, &folder.0);
    assert_eq!(find("a.py:7"), Some((file.clone(), Some(7))));
    assert_eq!(find("./a.py"), Some((file.clone(), None)));
    assert_eq!(find("b/../a.py"), Some((file, None)));
    assert_eq!(find("missing.py"), None);
    assert_eq!(find(":7"), None);
}

#[test]
fn text_or_not() {
    let folder = Folder::new();
    assert!(paths::is_text(&folder.write("t", "hello")));
    assert!(!paths::is_text(&folder.write("b", b"\x7fELF\0\0")));
    assert!(!paths::is_text(&folder.0.join("none")));
    assert!(!paths::is_text(&folder.0));
}

#[test]
fn a_pipe_is_not_opened() {
    let folder = Folder::new();
    let pipe = folder.0.join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    assert!(!paths::is_text(&pipe)); // reading it would wait for ever
}

#[test]
fn editor_and_line() {
    let command = |line, wanted: &str| {
        let words = paths::editor_command(Path::new("/f"), line, |name| name == wanted);
        let words = words.unwrap_or_default().into_iter();
        words
            .map(|word| word.into_string().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(command(Some(3), "code"), ["code", "--goto", "/f:3"]);
    assert_eq!(command(Some(3), "gedit"), ["gedit", "+3", "/f"]);
    assert_eq!(
        command(None, "gnome-text-editor"),
        ["gnome-text-editor", "/f"]
    );
    assert!(command(Some(1), "nothing").is_empty());
}

#[test]
fn folders_are_shortened_for_tabs() {
    let short = |folder: &str| short_folder(Path::new(folder), Path::new("/home/me"));
    assert_eq!(short("/home/me"), "~");
    assert_eq!(short("/home/me/code"), "~/code");
    assert_eq!(short("/home/mel"), "/home/mel");
    assert_eq!(short("/"), "/");
}

#[test]
fn dots_and_the_home_sign_in_paths() {
    let (_one, home) = home();
    assert_eq!(dirs::normal(Path::new("/a/./b/../c")), Path::new("/a/c"));
    assert_eq!(dirs::normal(Path::new("/../x")), Path::new("/x"));
    assert_eq!(dirs::expand(Path::new("~/x")), home.0.join("x"));
    assert_eq!(dirs::expand(Path::new("/~/x")), Path::new("/~/x"));
}

// Finding

#[test]
fn matches_are_counted_by_line() {
    assert_eq!(count_matches("a", false, "a A\nb\na"), (3, 2));
    assert_eq!(count_matches("a", true, "a A\nb\na"), (2, 2));
    assert_eq!(count_matches("^$|x*", false, "ab"), (0, 0));
    assert_eq!(count_matches("[", false, "["), (0, 0));
}

#[test]
fn words_for_the_count() {
    for ((total, lines, position), text) in [
        ((0, 0, 0), "No matches"),
        ((1, 1, 0), "1 match"),
        ((5, 5, 0), "5 matches"),
        ((4, 4, 2), "2 of 4"),
        ((4, 2, 1), "4 matches, line 1/2"),
    ] {
        assert_eq!(search::count_text(total, lines, position), text);
    }
}

#[test]
fn words_for_a_time() {
    assert_eq!(window::duration(9.9), "10 s");
    assert_eq!(window::duration(59.6), "1 min 0 s");
    assert_eq!(window::duration(185.0), "3 min 5 s");
    assert_eq!(window::duration(7260.0), "2 h 1 min");
}

// Saved data

#[test]
fn saved_commands() {
    let folder = Folder::new();
    let path = folder.0.join("app/saved.json");
    let mut data = UserData::load(&path);
    assert_eq!(data, UserData::default());
    assert!(data.add_command(" ls -l "));
    assert!(!data.add_command("ls -l"));
    assert!(!data.add_command("   "));
    assert!(data.save(&path));
    assert_eq!(UserData::load(&path).commands, ["ls -l"]);
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    data.remove_command("ls -l");
    assert!(data.commands.is_empty());
    for number in 0..250 {
        data.add_command(&number.to_string());
    }
    assert_eq!(data.commands.len(), 200);
    assert_eq!(data.commands[0], "50");
}

fn tab(layout: Layout) -> SavedTab {
    SavedTab {
        title: "T".into(),
        layout,
        pinned: true,
        focused: 1,
    }
}

fn pane(folder: &str) -> Layout {
    Layout::Pane(folder.into())
}

#[test]
fn saved_groups_and_switches() {
    let folder = Folder::new();
    let path = folder.0.join("saved.json");
    let mut data = UserData::default();
    data.set_group("work", vec![tab(pane("/"))]);
    data.set_group("work", vec![tab(pane("/srv"))]);
    data.update_check = false;
    data.last_check = 12.5;
    data.save(&path);
    assert_eq!(UserData::load(&path), data);
    assert_eq!(data.group("work"), [tab(pane("/srv"))]);
    data.remove_group("work");
    assert!(data.groups.is_empty() && data.group("work").is_empty());
}

#[test]
fn damaged_files_are_ignored() {
    let folder = Folder::new();
    for text in [
        "[1",
        "[]",
        "{\"windows\": 3}",
        "{\"windows\": [{\"tabs\": []}, 1]}",
        "",
    ] {
        let path = folder.write("x.json", text);
        assert_eq!(UserData::load(&path), UserData::default(), "{text}");
        assert!(store::load(&path).is_empty(), "{text}");
    }
}

#[test]
fn a_file_that_cannot_be_written_is_no_disaster() {
    let folder = Folder::new();
    let file = folder.write("file", "");
    assert!(!UserData::default().save(&file.join("x")));
    store::save(&file.join("x"), &[]);
}

#[test]
fn windows_are_saved_and_loaded() {
    let folder = Folder::new();
    let path = folder.0.join("session.json");
    let windows = [SavedWindow {
        tabs: vec![
            tab(Layout::split(
                false,
                pane("/a"),
                Layout::split(true, pane("/b"), pane("/c")),
            )),
            tab(pane("/d")),
        ],
        selected: 1,
        width: 1000,
        height: 700,
    }];
    store::save(&path, &windows);
    assert_eq!(store::load(&path), windows);
    store::forget(&path);
    assert!(!path.exists());
}

#[test]
fn a_file_from_the_first_release_still_loads() {
    let folder = Folder::new();
    let text = r#"{"version": 1, "windows": [{"tabs": [{"title": "Work", "panes":
        ["/usr/share", "/etc"], "layout": ["h", "/usr/share", "/etc"], "pinned": false,
        "focused": 1}], "selected": 0, "width": 940, "height": 600}]}"#;
    let windows = store::load(&folder.write("session.json", text));
    assert_eq!(windows[0].tabs[0].title, "Work");
    let layout = Layout::split(false, pane("/usr/share"), pane("/etc"));
    assert_eq!(windows[0].tabs[0].layout, layout);
}

#[test]
fn a_bad_layout_becomes_side_by_side() {
    let side_by_side = Layout::split(false, pane("/a"), pane("/b"));
    for layout in [
        json!(null),
        json!(["x", "/a", "/b"]),
        json!(["h", "/a"]),
        json!(["h", 1, "/b"]),
        json!("/a"),
    ] {
        let saved = json!({"panes": ["/a", "/b"], "layout": layout});
        let tab = SavedTab::from_json(&saved).expect("a tab");
        assert_eq!(tab.layout, side_by_side, "{saved}");
    }
    assert_eq!(SavedTab::from_json(&json!({"panes": []})), None);
    assert_eq!(SavedTab::from_json(&json!("x")), None);
    let many = json!({"panes": ["/", "/", "/", "/", "/", "/"]});
    let many = SavedTab::from_json(&many).unwrap();
    assert_eq!(many.layout.panes().len(), store::MAX_PANES);
}

#[test]
fn history_of_each_shell() {
    let folder = Folder::new();
    folder.write(".bash_history", "#1700000000\na\nb\na\n");
    folder.write(".zsh_history", ": 17:0;make\nls\n");
    let fish = "- cmd: pwd\n  when: 1\n- cmd: df\n  when: 2\n";
    folder.write("fish/fish_history", fish);
    let history = |shell| {
        let file = userdata::history_file(shell, &folder.0, &folder.0);
        userdata::shell_history(shell, &file, 100)
    };
    assert_eq!(history("bash"), ["a", "b"]);
    assert_eq!(history("zsh"), ["ls", "make"]);
    assert_eq!(history("fish"), ["df", "pwd"]);
    assert!(userdata::shell_history("sh", &folder.0.join("no"), 100).is_empty());
    let file = userdata::history_file("bash", &folder.0, &folder.0);
    assert_eq!(userdata::shell_history("bash", &file, 1), ["a"]);
}

// Releases

#[test]
fn newer_versions() {
    assert!(releases::is_newer("v1.10.0", "1.9.0"));
    assert!(!releases::is_newer("v1.0.0", "1.0.0"));
    assert!(!releases::is_newer("nightly", "1.0.0"));
}

#[test]
fn the_answer_from_github() {
    let plain = b"HTTP/1.1 200 OK\r\nX: y\r\n\r\n{\"tag_name\": \"v2.0.0\"}";
    assert_eq!(releases::tag_in(plain).as_deref(), Some("v2.0.0"));
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
        b\r\n{\"tag_name\"\r\nb\r\n: \"v2.0.1\"}\r\n0\r\n\r\n";
    assert_eq!(releases::tag_in(chunked).as_deref(), Some("v2.0.1"));
    for bad in [
        &b""[..],
        b"HTTP/1.1 200 OK\r\n\r\n",
        b"HTTP/1.1 404 Not Found\r\n\r\n{\"tag_name\": \"v9\"}",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n{}",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n{}",
        b"HTTP/1.1 200 OK\r\n\r\n{\"tag_name\": 7}",
    ] {
        assert_eq!(releases::tag_in(bad), None);
    }
}

// Containers

#[test]
fn containers_are_listed_once() {
    let distrobox = "ID | NAME | STATUS\n1 | fedora | Up\n";
    let found = containers::list(Some(distrobox), Some("fedora\ndb\n-bad\n"));
    let names: Vec<_> = found.iter().map(|c| (c.name.as_str(), c.kind)).collect();
    assert_eq!(names, [("fedora", "Distrobox"), ("db", "Podman")]);
    // The name is an argument, never part of the script.
    assert_eq!(found[1].command.last().unwrap(), "db");
    assert!(containers::list(None, None).is_empty());
}

#[test]
fn helpers_that_fail_or_hang() {
    let second = Duration::from_secs(1);
    let run = |program, args: &[&str]| process::output_of(program, args, second);
    assert_eq!(run("echo", &["hi"]).as_deref(), Some("hi\n"));
    assert_eq!(run("false", &[]), None);
    assert_eq!(run("/no/such", &[]), None);
    assert_eq!(run("sleep", &["20"]), None);
}

// Default terminal

const UBUNTU: &str = "ubuntu:GNOME";

#[test]
fn goes_first_in_every_list_that_counts() {
    let folder = Folder::new();
    folder.write("gnome-xdg-terminals.list", "# mine\nother.desktop\n");
    defaultterm::set_default(&folder.0, UBUNTU).unwrap();
    defaultterm::set_default(&folder.0, UBUNTU).unwrap(); // twice adds nothing
    let entry = defaultterm::ENTRY;
    let only = format!("{entry}\n");
    assert_eq!(folder.read("ubuntu-xdg-terminals.list"), only);
    assert_eq!(folder.read("xdg-terminals.list"), only);
    let both = format!("{entry}\n# mine\nother.desktop\n");
    assert_eq!(folder.read("gnome-xdg-terminals.list"), both);
}

#[test]
fn no_new_list_for_a_second_desktop_name() {
    let folder = Folder::new();
    defaultterm::set_default(&folder.0, UBUNTU).unwrap();
    assert!(!folder.0.join("gnome-xdg-terminals.list").exists());
}

#[test]
fn without_a_desktop_name() {
    let folder = Folder::new();
    defaultterm::set_default(&folder.0, "").unwrap();
    let general = folder.0.join("xdg-terminals.list");
    assert_eq!(defaultterm::targets(&folder.0, ""), [general]);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}

#[test]
fn forgetting_restores_what_was_there() {
    let folder = Folder::new();
    let list = "ubuntu-xdg-terminals.list";
    folder.write(list, "org.gnome.Ptyxis.desktop\n");
    defaultterm::set_default(&folder.0, UBUNTU).unwrap();
    defaultterm::forget(&folder.0);
    assert_eq!(folder.read(list), "org.gnome.Ptyxis.desktop\n");
    assert!(!folder.0.join("xdg-terminals.list").exists());
    defaultterm::forget(&folder.0); // nothing left to do
}

#[test]
fn an_unreadable_list_is_left_alone() {
    let folder = Folder::new();
    let list = folder.write("xdg-terminals.list", b"\xff\xfe");
    defaultterm::forget(&folder.0);
    assert!(defaultterm::set_default(&folder.0, UBUNTU).is_err());
    assert_eq!(fs::read(list).unwrap(), b"\xff\xfe");
}

#[test]
fn what_the_system_answers() {
    let answer = format!("{}:new-window", defaultterm::ENTRY);
    assert!(defaultterm::is_this_app(&answer));
    assert!(!defaultterm::is_this_app("other.desktop"));
    assert!(defaultterm::ENTRY.starts_with(identity::APP_ID));
}

// Shells

#[test]
fn which_shell_is_started() {
    let with = |shell: &str| -> Environment { [("SHELL".into(), shell.into())].into() };
    let choose = |account: Option<&str>, environment: &Environment| {
        process::choose_shell(account.map(PathBuf::from), environment)
    };
    assert_eq!(
        choose(Some("/bin/sh"), &with("/bin/cat")),
        Path::new("/bin/sh")
    );
    assert_eq!(
        choose(Some("/no/such"), &with("/bin/cat")),
        Path::new("/bin/cat")
    );
    assert_eq!(choose(None, &with("cat")), Path::new("/bin/sh"));
    assert_eq!(choose(None, &Environment::new()), Path::new("/bin/sh"));
}

#[test]
fn each_shell_gets_its_own_start() {
    let files = Path::new("/it's here");
    let launch = |shell: &str, environment: &mut Environment| {
        let command = integration::launch(Path::new(shell), Some(files), environment);
        let words = command.into_iter().map(|word| word.into_string().unwrap());
        words.collect::<Vec<_>>()
    };
    let mut none = Environment::new();
    let bash = launch("/bin/bash", &mut none);
    assert_eq!(bash, ["/bin/bash", "--rcfile", "/it's here/gap.bash"]);
    let fish = launch("/usr/bin/fish", &mut none);
    assert_eq!(
        fish[1..],
        ["--init-command", "source '/it\\'s here/gap.fish'"]
    );
    assert_eq!(launch("/bin/sh", &mut none), ["/bin/sh"]);
    assert!(none.is_empty());
    let mut mine: Environment = [("ZDOTDIR".into(), "/mine".into())].into();
    assert_eq!(launch("/bin/zsh", &mut mine), ["/bin/zsh"]);
    assert_eq!(mine[std::ffi::OsStr::new("XOREZ_ZDOTDIR")], "/mine");
    let plain = integration::launch(Path::new("/bin/bash"), None, &mut none);
    assert_eq!(plain, ["/bin/bash"]);
}

#[test]
fn shell_files_are_private_and_deleted() {
    let files = integration::ShellFiles::write().unwrap();
    let folder = files.folder().to_path_buf();
    assert!(folder.join("gap.bash").is_file() && folder.join("zsh/.zshenv").is_file());
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    drop(files);
    assert!(!folder.exists());
}

// Updating and uninstalling

#[test]
fn a_new_copy_is_noticed() {
    let folder = Folder::new();
    let path = folder.write("app", "one");
    let before = update::fingerprint(&path);
    assert_eq!(before, update::fingerprint(&path));
    fs::remove_file(&path).unwrap();
    assert_eq!(update::fingerprint(&path), None);
    folder.write("app", "another");
    assert_ne!(before, update::fingerprint(&path));
}

#[test]
fn starting_again_waits_for_the_old_one() {
    let folder = Folder::new();
    let app = folder.write("app", "#!/bin/sh\necho \"$MARK\" > \"$0.ran\"\n");
    fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();
    let old = std::process::Command::new("sleep")
        .arg("1")
        .spawn()
        .unwrap();
    let mut old = old;
    let mark: Environment = [
        ("MARK".into(), "new".into()),
        ("PATH".into(), "/usr/bin:/bin".into()),
    ]
    .into();
    let mut new = update::relaunch_command(&app, &mark, old.id())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(!folder.0.join("app.ran").exists());
    old.wait().unwrap();
    new.wait().unwrap();
    assert_eq!(folder.read("app.ran"), "new\n");
}

#[test]
fn how_it_was_installed() {
    let (_one, home) = home();
    let package = Path::new("/usr/bin/xorez-terminal");
    assert_eq!(uninstall::kind(package), Some(Kind::Package));
    let own = home.write(".local/bin/xorez-terminal", "");
    assert_eq!(uninstall::kind(&own), Some(Kind::User));
    assert_eq!(
        uninstall::kind(Path::new("/src/target/xorez-terminal")),
        None
    );
}

/// Uninstall and wait for the outcome.
fn outcome(kind: Kind, command: &[&str]) -> Outcome {
    let context = glib::MainContext::new();
    let run = || {
        let main = glib::MainLoop::new(Some(&context), false);
        let found = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (into, quit) = (found.clone(), main.clone());
        uninstall::run(kind, command, move |outcome| {
            into.replace(Some(outcome));
            quit.quit();
        });
        if found.borrow().is_none() {
            main.run();
        }
        let outcome = found.take();
        outcome.expect("an outcome")
    };
    context.with_thread_default(run).expect("our own context")
}

#[test]
fn a_user_install_is_removed() {
    let (_one, home) = home();
    let id = identity::APP_ID;
    let app = home.write(".local/bin/xorez-terminal", "");
    let entry = home.write(&format!(".local/share/applications/{id}.desktop"), "");
    let list = format!("{id}.desktop\nother.desktop\n");
    home.write(".config/xdg-terminals.list", list);
    userdata::update(|data| data.add_command("x"));
    store::save(&store::path(), &[]);
    assert_eq!(outcome(Kind::User, &[]), Outcome::Done);
    for path in [app, entry, userdata::path(), store::path()] {
        assert!(!path.exists(), "{path:?}");
    }
    assert_eq!(home.read(".config/xdg-terminals.list"), "other.desktop\n");
}

#[test]
fn a_user_install_that_cannot_be_removed() {
    let (_one, _home) = home(); // with nothing in it to delete
    assert!(matches!(outcome(Kind::User, &[]), Outcome::Failed(why) if !why.is_empty()));
}

#[test]
fn how_removing_the_package_can_end() {
    let (_one, _home) = home();
    let failed = |why: &str| Outcome::Failed(why.into());
    for (command, expected) in [
        (vec!["true"], Outcome::Done),
        (vec!["sh", "-c", "exit 126"], Outcome::Cancelled),
        (
            vec!["sh", "-c", "echo no rights >&2; exit 1"],
            failed("no rights"),
        ),
        (vec!["false"], failed("apt-get ended with 1")),
    ] {
        assert_eq!(outcome(Kind::Package, &command), expected, "{command:?}");
    }
    let missing = outcome(Kind::Package, &["/no/such"]);
    assert!(matches!(missing, Outcome::Failed(_)));
}

/// Which shells are listed, each once, with the ones the app works fully with first.
#[test]
fn shells_are_found_once_each() {
    let folder = Folder::new();
    let bin = folder.0.join("bin");
    let usr = folder.0.join("usr");
    std::fs::create_dir(&bin).unwrap();
    std::fs::create_dir(&usr).unwrap();
    for name in ["bash", "rbash", "dash", "tmux", "nu"] {
        folder.write(&format!("bin/{name}"), "#!/bin/sh\n");
        run_it(&bin.join(name));
    }
    std::os::unix::fs::symlink(bin.join("dash"), bin.join("sh")).unwrap();
    folder.write("usr/bash", "#!/bin/sh\n");
    run_it(&usr.join("bash"));
    let at = |name: &str| bin.join(name).display().to_string();
    let list = format!(
        "# /etc/shells\n\n{}\n{}\n{}\n{}\n{}\n{}\n/no/such/fish\n",
        at("sh"),
        at("bash"),
        usr.join("bash").display(),
        at("rbash"),
        at("dash"),
        at("tmux"),
    );
    let found = shells::find(&list, std::slice::from_ref(&bin));
    let names: Vec<_> = found.iter().map(|shell| shell.name.as_str()).collect();
    assert_eq!(names, ["bash", "dash", "nu"]);
    assert!(found[0].listed && found[1].listed);
    assert!(!found[2].listed, "only on PATH");
    assert!(shells::full_support("zsh") && !shells::full_support("nu"));
    assert!(shells::same(&found[0].path, &found[0].path));
    assert!(!shells::same(&found[0].path, &found[1].path));
    assert!(shells::find("", &[]).is_empty());
}

fn run_it(file: &Path) {
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The chosen shell is remembered, and ignored once it has gone.
#[test]
fn the_chosen_shell_is_remembered() {
    let (_guard, folder) = home();
    assert_eq!(userdata::load().shell, None);
    let fish = folder.write("fish", "#!/bin/sh\n");
    run_it(&fish);
    shells::choose(Some(&fish));
    assert_eq!(shells::chosen(), Some(fish.clone()));
    fs::remove_file(&fish).unwrap();
    assert_eq!(shells::chosen(), None);
    shells::choose(None);
    assert_eq!(userdata::load().shell, None);
}

#[test]
fn what_was_kept_under_the_old_name_is_carried_over() {
    let home = std::env::temp_dir().join(format!("xorez-migrate-{}", std::process::id()));
    let (config, state) = (home.join("config"), home.join("state"));
    // Nothing of the old name: nothing happens.
    xorez_terminal::migrate::run(&config, &state);
    assert!(!config.exists());
    fs::create_dir_all(state.join("slash-terminal")).unwrap();
    fs::write(state.join("slash-terminal/session.json"), "{}").unwrap();
    fs::create_dir_all(&config).unwrap();
    let list = config.join("ubuntu-xdg-terminals.list");
    fs::write(&list, "io.github.khavishauckaloo.SlashTerminal.desktop\n").unwrap();
    xorez_terminal::migrate::run(&config, &state);
    assert!(state.join("xorez-terminal/session.json").exists());
    let list = fs::read_to_string(list).unwrap();
    assert!(list.starts_with(xorez_terminal::identity::APP_ID));
    fs::remove_dir_all(home).unwrap();
}
