//! The app's side of the terminal: passes keys and output between ui/terminal.html and the
//! shells in the helper (src/bin/myosaic-shell.rs).

use std::collections::HashMap;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::DefinedClass;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSBundle, NSOperationQueue};
use serde_json::{Value, json};

use crate::app::{App, text};
use crate::core::base64;
use crate::link::{self, Input};

/// Pieces of output the page may be behind by before the shell has to wait for it.
const AHEAD: usize = 8;

pub struct Shell {
    keys: Sender<Input>,
    drawn: Sender<()>,
}

#[derive(Default)]
pub struct Shells(HashMap<u64, Shell>);

impl Shells {
    pub fn count(&self) -> usize { self.0.len() }
}

/// Run something on the main thread, with the app.
fn on_main(work: impl Fn(&App) + Send + 'static) {
    let block = RcBlock::new(move || {
        let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
        let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else { return };
        let delegate: &AnyObject = (*delegate).as_ref();
        if let Some(app) = delegate.downcast_ref::<App>() { work(app) }
    });
    // SAFETY: `work` is Send, and the block runs once.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Started through macOS rather than by us, or it would be inside our sandbox too.
fn start_helper() {
    #[cfg(feature = "probe")]
    if let Some(beside) = std::env::current_exe().ok().map(|p| p.with_file_name("myosaic-shell")).filter(|p| p.exists()) {
        let _ = std::process::Command::new(beside).spawn();
        return;
    }
    let Some(contents) = NSBundle::mainBundle().bundleURL().URLByAppendingPathComponent(&text("Contents/Helpers/Myosaic Shell.app")) else { return };
    let options = NSWorkspaceOpenConfiguration::configuration();
    options.setActivates(false);
    options.setAddsToRecentItems(false);
    NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(&contents, &options, None);
}

fn connect() -> Option<UnixStream> {
    let path = link::socket();
    if let Ok(stream) = UnixStream::connect(&path) { return Some(stream) }
    on_main(|_| start_helper());
    (0..80).find_map(|_| {
        std::thread::sleep(Duration::from_millis(100));
        UnixStream::connect(&path).ok()
    })
}

fn run(id: u64, keys: Receiver<Input>, drawn: &Receiver<()>) {
    let Some(mut stream) = connect() else {
        let words = base64("The terminal’s helper didn’t start. Reinstall the app with ./build.sh install.\r\n".as_bytes());
        return on_main(move |app| {
            app.ivars().shells.borrow_mut().0.remove(&id);
            app.terminal("output", &json!([id, words]));
        });
    };
    let Ok(mut writer) = stream.try_clone() else { return };
    std::thread::spawn(move || {
        // Ends when the tab is closed, and takes the shell with it.
        while let Ok(input) = keys.recv() {
            if input.send(&mut writer).is_err() { break }
        }
        let _ = writer.shutdown(Shutdown::Both);
    });
    let (mut buffer, mut ahead) = ([0; 32 * 1024], 0);
    while let Ok(n @ 1..) = stream.read(&mut buffer) {
        let words = base64(&buffer[..n]);
        on_main(move |app| app.terminal("output", &json!([id, words])));
        ahead += 1;
        while ahead >= AHEAD {
            if drawn.recv().is_err() { return }
            ahead -= 1;
        }
    }
    on_main(move |app| app.shell_ended(id));
}

impl App {
    /// Messages from ui/terminal.html, and from nothing else: only its view has this channel.
    pub fn receive_terminal(&self, body: &str) {
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        let number = |key: &str| message[key].as_u64().unwrap_or(0);
        let small = |key: &str| u16::try_from(number(key)).unwrap_or(80);
        let id = number("id");
        let send = |input: Input| {
            if let Some(shell) = self.ivars().shells.borrow().0.get(&id) { let _ = shell.keys.send(input); }
        };
        match message["cmd"].as_str().unwrap_or("") {
            "open" => {
                let ((keys, typed), (drawn, done)) = (channel(), channel());
                let _ = keys.send(Input::Size { cols: small("cols"), rows: small("rows") });
                self.ivars().shells.borrow_mut().0.insert(id, Shell { keys, drawn });
                std::thread::spawn(move || run(id, typed, &done));
            }
            "keys" => send(Input::Keys(message["keys"].as_str().unwrap_or("").into())),
            "size" => send(Input::Size { cols: small("cols"), rows: small("rows") }),
            "drawn" => if let Some(shell) = self.ivars().shells.borrow().0.get(&id) { let _ = shell.drawn.send(()); },
            "close" => { self.ivars().shells.borrow_mut().0.remove(&id); }
            "hide" => self.show_terminal(false),
            "side" => self.move_terminal(),
            _ => {}
        }
    }

    fn shell_ended(&self, id: u64) {
        self.ivars().shells.borrow_mut().0.remove(&id);
        self.terminal("ended", &json!([id]));
    }
}
