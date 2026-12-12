use super::{atspi, hypr::Window};
use crate::surface::{
    Field,
    write::{self, Paste, Refusal},
};
use squiggle_core::{Fix, Kind, Source};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Display {
    input: RefCell<ChildStdin>,
    output: RefCell<BufReader<ChildStdout>>,
    window: String,
}

impl Display {
    fn ask(&self, command: &str) -> String {
        writeln!(self.input.borrow_mut(), "{command}").unwrap();
        let mut reply = String::new();
        self.output.borrow_mut().read_line(&mut reply).unwrap();
        reply.trim().to_owned()
    }
}

fn x(args: &[&str]) -> String {
    let result = Command::new("xdotool").args(args).output().unwrap();
    assert!(result.status.success(), "{args:?}");
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

// Only the compositor boundary is replaced. The X server and clipboard belong to scripts/linux-lab.
impl Paste for Display {
    fn stage(&self, text: &str) -> Result<(), Refusal> {
        assert_eq!(self.ask("clipboard"), "saved clipboard");
        assert_eq!(self.ask(text), "ok");
        assert_eq!(self.ask("clipboard"), text);
        Ok(())
    }
    fn send(&self) -> Result<(), Refusal> {
        assert_eq!(x(&["getwindowfocus"]), self.window);
        x(&["key", "ctrl+v"]);
        std::thread::sleep(Duration::from_millis(250));
        self.unstage();
        Ok(())
    }
    fn unstage(&self) {
        assert_eq!(self.ask("saved clipboard"), "ok");
    }
    fn delete_selection(&self) -> Result<(), Refusal> {
        unreachable!()
    }
}

#[test]
#[ignore = "scripts/linux-lab supplies an isolated display and accessibility bus"]
fn editors() {
    let browser = std::env::var("SQUIGGLE_LAB_BROWSER").expect("run scripts/linux-lab");
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    assert!(
        home.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("squiggle-lab-")
    );
    atspi::enable().unwrap();
    let conn = atspi::connect().unwrap();
    let _registry = App(Command::new("/usr/lib/at-spi2-registryd").spawn().unwrap());
    std::thread::sleep(Duration::from_millis(300));
    let focus = atspi::listen(&conn).unwrap();
    let mut host = App(Command::new("python3")
        .arg("scripts/lab/host.py")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap());
    let mut display = Display {
        input: RefCell::new(host.0.stdin.take().unwrap()),
        output: RefCell::new(BufReader::new(host.0.stdout.take().unwrap())),
        window: String::new(),
    };
    for web in [false, true] {
        let _chrome = web.then(|| {
            App(Command::new(&browser)
                .args([
                    "--ozone-platform=x11",
                    "--no-first-run",
                    "--disable-background-networking",
                    "--disable-sync",
                    "--password-store=basic",
                    "--disable-extensions",
                    "--no-default-browser-check",
                    "--force-renderer-accessibility",
                    "--host-resolver-rules=MAP * ~NOTFOUND",
                ])
                .arg(format!("--user-data-dir={}/profile", home.display()))
                .arg(format!(
                    "--app=file://{}/scripts/lab/editor.html",
                    env!("CARGO_MANIFEST_DIR")
                ))
                .spawn()
                .unwrap())
        });
        let title = if web {
            "Squiggle rich lab"
        } else {
            "Squiggle native lab"
        };
        let id = x(&["search", "--sync", "--onlyvisible", "--name", title])
            .lines()
            .next()
            .unwrap()
            .to_owned();
        x(&["windowfocus", "--sync", &id]);
        let window = Window {
            address: String::new(),
            pid: x(&["getwindowpid", &id]).parse().unwrap(),
            class: "lab".into(),
            at: (0., 0.),
            size: (500., 100.),
        };
        display.window = id;
        let start = Instant::now();
        let (field, before) = loop {
            if let Ok((field, _)) = atspi::explain_focus(&conn, &focus, &window)
                && let Some(text) = field.value()
                && text.contains("wrold")
            {
                break (field, text);
            }
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "no field for {title}"
            );
            std::thread::sleep(Duration::from_millis(80));
        };
        assert_eq!(field.is_web(), web);
        assert_eq!(before.contains('\u{fffc}'), web);
        let start = before[..before.find("wrold").unwrap()].chars().count();
        assert!(field.bounds(start, 5).is_some());
        let fix = Fix {
            start,
            end: start + 5,
            replacement: "world".into(),
            kind: Kind::Spelling,
            message: String::new(),
            source: Source::Local,
        };
        let expected = write::one(&field, &before, &fix, &display).unwrap();
        assert!(write::settle(|| field.value().as_deref() == Some(&expected)));
        if web {
            assert!(write::settle(
                || x(&["getwindowname", &display.window]).contains("Squiggle rich passed")
            ));
        } else {
            assert_eq!(display.ask("native"), "Hello 😀 world 1");
        }
        assert_eq!(display.ask("clipboard"), "saved clipboard");
        println!("{title} passed");
    }
    std::fs::write(home.join("passed"), "ok").unwrap();
}
