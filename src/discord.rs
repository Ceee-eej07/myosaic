//! Shows the song in Discord, as "Listening to Myosaic". Discord's own app listens on a socket on this Mac
//! and does the rest. Nothing is sent unless Playback > Show Song in Discord is on and Discord is running.

use std::ffi::{CStr, c_char};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::core::Player;

/// Myosaic's application on discord.com/developers. It names the app and isn't a secret.
const APP_ID: &str = "1586322228579012693";

/// Discord takes five changes in twenty seconds.
const PAUSE: Duration = Duration::from_secs(4);
/// How often to look for Discord while a song plays: it may be opened, or restarted, later.
const RETRY: Duration = Duration::from_secs(15);

pub struct Discord {
    to: Sender<Option<Value>>,
    shown: Option<Value>,
}

impl Discord {
    pub fn start() -> Self {
        let (to, songs) = channel();
        std::thread::spawn(move || run(&songs));
        Self { to, shown: None }
    }

    /// Call it with every report from the page. Only a new song, a pause or a jump is passed on.
    pub fn show(&mut self, player: Option<&Player>) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let next = player.and_then(|p| activity(p, now));
        if same(self.shown.as_ref(), next.as_ref()) { return }
        self.shown.clone_from(&next);
        let _ = self.to.send(next);
    }
}

/// What Discord shows for a song, or nothing while it's paused or an ad plays.
fn activity(player: &Player, now: u64) -> Option<Value> {
    let track = &player.track;
    if !player.playing || player.ad || track.title.trim().is_empty() { return None }
    // Type 2 is "Listening to". Display type 2 puts the song, not the app's name, in the list of members.
    let mut activity = json!({ "type": 2, "status_display_type": 2, "details": words(&track.title) });
    if !track.artist.trim().is_empty() { activity["state"] = words(&track.artist).into() }
    if !track.artwork.is_empty() && track.artwork.len() <= 256 {
        activity["assets"] = json!({ "large_image": track.artwork });
    }
    if track.duration > 0.0 {
        let start = now.saturating_sub((player.time * 1000.0) as u64);
        activity["timestamps"] = json!({ "start": start, "end": start + (track.duration * 1000.0) as u64 });
    }
    Some(activity)
}

/// Discord refuses a whole update over a text shorter than 2 or longer than 128 characters.
fn words(text: &str) -> String {
    let mut words: String = text.trim().chars().take(128).collect();
    if words.chars().count() < 2 { words.push('\u{2800}') } // a blank that isn't trimmed
    words
}

/// The same song at the same place, give or take the page's clock.
fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    let start = |v: &Value| v["timestamps"]["start"].as_u64().unwrap_or(0);
    let length = |v: &Value| v["timestamps"]["end"].as_u64().unwrap_or(0).saturating_sub(start(v));
    ["details", "state", "assets"].iter().all(|k| a[k] == b[k]) && start(a).abs_diff(start(b)) < 2000 && length(a).abs_diff(length(b)) < 2000
}

fn run(songs: &Receiver<Option<Value>>) {
    let mut discord: Option<UnixStream> = None;
    let (mut song, mut told) = (None, true);
    let mut last: Option<Instant> = None;
    loop {
        let rest = last.map_or(Duration::ZERO, |l| PAUSE.saturating_sub(l.elapsed()));
        let wait = if !told && discord.is_some() { rest } else { RETRY };
        match songs.recv_timeout(wait) {
            Ok(next) => {
                song = next;
                told = false;
                // A paused song leaves nothing to show, so there's no need to look for Discord.
                if song.is_none() && discord.is_none() { told = true }
                if !rest.is_zero() { continue }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(open) = &mut discord && !still_there(open) {
            discord = None;
            told = song.is_none();
        }
        if told { continue }
        last = Some(Instant::now());
        if discord.is_none() {
            discord = connect().inspect_err(|error| if cfg!(feature = "probe") { println!("--- no Discord: {error}") }).ok();
        }
        let Some(open) = &mut discord else { continue };
        let update = json!({ "cmd": "SET_ACTIVITY", "nonce": "song", "args": { "pid": std::process::id(), "activity": song } });
        match send(open, 1, &update).and_then(|()| answer(open)) {
            Ok(reply) => {
                #[cfg(feature = "probe")]
                println!("--- Discord: {reply}");
                let _ = reply;
                told = true;
            }
            Err(_) => discord = None,
        }
    }
}

fn connect() -> io::Result<UnixStream> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    let mut open = (0..10).find_map(|n| UnixStream::connect(folder.join(format!("discord-ipc-{n}"))).ok())
        .ok_or(io::ErrorKind::NotFound)?;
    open.set_read_timeout(Some(Duration::from_secs(5)))?;
    open.set_write_timeout(Some(Duration::from_secs(5)))?;
    send(&mut open, 0, &json!({ "v": 1, "client_id": APP_ID }))?;
    answer(&mut open)?;
    Ok(open)
}

/// This user's folder for temporary files, where Discord puts its socket: /var/folders/xx/yyy/T. In the
/// sandbox, macOS answers with a folder of the app's own when asked for it, but not when asked for the
/// one beside it, /var/folders/xx/yyy/0.
fn folder() -> Option<PathBuf> {
    let mut path = [0 as c_char; 1024];
    // SAFETY: confstr writes at most that many bytes, and ends them with a zero.
    let length = unsafe { libc::confstr(libc::_CS_DARWIN_USER_DIR, path.as_mut_ptr(), path.len()) };
    if length == 0 || length > path.len() { return None }
    // SAFETY: just filled in and zero-ended.
    temporary(unsafe { CStr::from_ptr(path.as_ptr()) }.to_str().ok()?)
}

fn temporary(user: &str) -> Option<PathBuf> {
    let (first, rest) = user.strip_prefix("/var/folders/")?.split_once('/')?;
    Some(["/var/folders", first, rest.split('/').next()?, "T"].iter().collect())
}

/// A frame is its kind and length, four bytes each, then JSON.
fn send(to: &mut impl Write, kind: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string();
    let length = u32::try_from(body.len()).map_err(io::Error::other)?;
    to.write_all(&[&kind.to_le_bytes(), &length.to_le_bytes(), body.as_bytes()].concat())
}

fn receive(from: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut head = [0; 8];
    from.read_exact(&mut head)?;
    let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    if number(4) > 1 << 20 { return Err(io::Error::other("too long")) }
    let mut body = vec![0; number(4) as usize];
    from.read_exact(&mut body)?;
    Ok((number(0), serde_json::from_slice(&body)?))
}

/// The next answer. 3 asks whether the app is still there, 4 says it is, and 2 closes the connection.
fn answer(open: &mut UnixStream) -> io::Result<Value> {
    loop {
        match receive(open)? {
            (3, body) => send(open, 4, &body)?,
            (1, body) => return Ok(body),
            (kind, body) => {
                #[cfg(feature = "probe")]
                println!("--- Discord closed it ({kind}): {body}");
                let _ = (kind, body);
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
        }
    }
}

/// Discord quitting only shows as an end to read, so look without waiting. Anything else can wait for `answer`.
fn still_there(open: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut byte = 0u8;
    // SAFETY: a live socket and one byte to look into.
    let seen = unsafe { libc::recv(open.as_raw_fd(), (&raw mut byte).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    seen > 0 || seen < 0 && io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(title: &str, time: f64) -> Player {
        let mut p = Player { time, playing: true, ..Player::default() };
        p.track.title = title.into();
        p.track.artist = "Someone".into();
        p.track.duration = 200.0;
        p
    }

    #[test]
    fn a_song_becomes_an_activity() {
        let mut p = player("Song", 50.0);
        p.track.artwork = "https://lh3.googleusercontent.com/a".into();
        let a = activity(&p, 1_000_000).unwrap();
        assert_eq!((a["type"].as_u64(), a["details"].as_str(), a["state"].as_str()), (Some(2), Some("Song"), Some("Someone")));
        assert_eq!(a["timestamps"], json!({ "start": 950_000, "end": 1_150_000 }));
        assert_eq!(a["assets"]["large_image"], p.track.artwork);
        p.playing = false;
        assert_eq!(activity(&p, 0), None);
        assert_eq!(activity(&Player { ad: true, ..player("Ad", 0.0) }, 0), None);
        assert_eq!(activity(&player(" ", 0.0), 0), None);
        assert_eq!(words("A").chars().count(), 2);
        assert_eq!(words(&"é".repeat(300)).chars().count(), 128);
    }

    #[test]
    fn only_a_change_is_passed_on() {
        let at = |title, time, now| activity(&player(title, time), now);
        assert!(same(at("A1", 10.0, 100_000).as_ref(), at("A1", 11.0, 101_300).as_ref()));
        assert!(!same(at("A1", 10.0, 100_000).as_ref(), at("A1", 60.0, 101_000).as_ref()));
        assert!(!same(at("A1", 10.0, 100_000).as_ref(), at("B2", 10.0, 100_000).as_ref()));
        assert!(!same(at("A1", 10.0, 100_000).as_ref(), None));
        assert!(same(None, None));
    }

    #[test]
    fn the_folder_is_the_real_one() {
        for user in ["/var/folders/nj/6h7q_x/0/", "/var/folders/nj/6h7q_x/0/local.app/"] {
            assert_eq!(temporary(user), Some("/var/folders/nj/6h7q_x/T".into()));
        }
        assert_eq!(temporary("/Users/someone/Library/"), None);
    }

    #[test]
    fn frames_survive_the_trip() {
        let mut wire = vec![];
        send(&mut wire, 1, &json!({ "a": "é" })).unwrap();
        assert_eq!(wire[..8], [1, 0, 0, 0, 10, 0, 0, 0]);
        assert_eq!(receive(&mut wire.as_slice()).unwrap(), (1, json!({ "a": "é" })));
        assert!(receive(&mut [1, 0, 0, 0, 255, 255, 255, 255].as_slice()).is_err());
    }
}
