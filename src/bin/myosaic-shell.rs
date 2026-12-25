//! Runs the terminal's shells. The player is sandboxed and a shell can't work in there, so this
//! small helper runs outside: one connection from the player is one shell, and closing it ends
//! that shell. It has no window, opens no network port, and leaves when nothing is connected.

#[path = "../link.rs"]
#[allow(dead_code)] // sending input is the app's half
mod link;

use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use link::Input;

static OPEN: AtomicUsize = AtomicUsize::new(0);
static STARTING: Mutex<()> = Mutex::new(());

fn main() -> io::Result<()> {
    let (folder, path) = (link::folder(), link::socket());
    fs::create_dir_all(&folder)?;
    fs::set_permissions(&folder, Permissions::from_mode(0o700))?;
    if UnixStream::connect(&path).is_ok() { return Ok(()) } // another helper is already here
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;

    std::thread::spawn(move || {
        let mut idle = 0;
        while idle < 4 {
            std::thread::sleep(Duration::from_secs(5));
            idle = if OPEN.load(SeqCst) == 0 { idle + 1 } else { 0 };
        }
        let _ = fs::remove_file(&path);
        std::process::exit(0);
    });
    for stream in listener.incoming().flatten() {
        if !same_user(&stream) { continue }
        OPEN.fetch_add(1, SeqCst);
        std::thread::spawn(move || {
            if let Err(error) = serve(&stream) {
                let _ = write!(&stream, "\r\nCouldn’t run a shell: {error}\r\n");
            }
            let _ = stream.shutdown(Shutdown::Both);
            OPEN.fetch_sub(1, SeqCst);
        });
    }
    Ok(())
}

fn same_user(stream: &UnixStream) -> bool {
    let (mut user, mut group) = (0, 0);
    // SAFETY: a live socket and two places to write to.
    unsafe { libc::getpeereid(stream.as_raw_fd(), &raw mut user, &raw mut group) == 0 && user == libc::getuid() }
}

fn serve(stream: &UnixStream) -> io::Result<()> {
    let mut input = stream.try_clone()?;
    let Input::Size { cols, rows } = Input::receive(&mut input)? else { return Err(io::Error::other("no size")) };
    let (master, mut child) = shell(cols, rows)?;
    let pid = child.id().cast_signed();

    let (mut screen, mut output) = (master.try_clone()?, stream.try_clone()?);
    std::thread::spawn(move || {
        let mut buffer = [0; 32 * 1024];
        while let Ok(n @ 1..) = screen.read(&mut buffer) {
            if output.write_all(&buffer[..n]).is_err() { break }
        }
    });
    std::thread::spawn(move || {
        let mut keys = &master;
        while let Ok(input) = Input::receive(&mut input) {
            match input {
                Input::Keys(typed) => if keys.write_all(&typed).is_err() { break },
                Input::Size { cols, rows } => resize(&master, cols, rows),
            }
        }
        // The tab was closed: hang up on the shell and on whatever runs in front of it.
        // SAFETY: plain system calls. A group that's gone already is just an error to ignore.
        unsafe {
            let front = libc::tcgetpgrp(master.as_raw_fd());
            if front > 1 { libc::kill(-front, libc::SIGHUP); }
            libc::kill(-pid, libc::SIGHUP);
        }
    });
    child.wait()?;
    std::thread::sleep(Duration::from_millis(150)); // let its last words through
    Ok(())
}

fn size(cols: u16, rows: u16) -> libc::winsize {
    libc::winsize { ws_row: rows.max(2), ws_col: cols.max(2), ws_xpixel: 0, ws_ypixel: 0 }
}

fn resize(master: &File, cols: u16, rows: u16) {
    let size = size(cols, rows);
    // SAFETY: the terminal is open and the size outlives the call.
    unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &raw const size) };
}

/// The user's own login shell on a new terminal, in ~/CODES if there is one.
fn shell(cols: u16, rows: u16) -> io::Result<(File, Child)> {
    // One at a time, so a shell never inherits another's terminal before it's marked close-on-exec.
    let _one = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty fills in both descriptors, and they're owned from here on.
    let (master, slave) = unsafe {
        let mut size = size(cols, rows);
        if libc::openpty(&raw mut master, &raw mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut size) != 0 {
            return Err(io::Error::last_os_error());
        }
        for fd in [master, slave] { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC); }
        (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    };
    let program = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let name = program.rsplit('/').next().unwrap_or("zsh").to_owned();
    let home = link::home();
    let start = Some(home.join("CODES")).filter(|p| p.is_dir()).unwrap_or_else(|| home.clone());
    let mut command = Command::new(&program);
    command.arg0(format!("-{name}")).current_dir(start)
        .env("HOME", &home).env("TERM", "xterm-256color").env("COLORTERM", "truecolor").env("TERM_PROGRAM", "Myosaic")
        .stdin(slave.try_clone()?).stdout(slave.try_clone()?).stderr(slave);
    if std::env::var_os("LANG").is_none() { command.env("LANG", "en_US.UTF-8"); }
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY.into(), 0) < 0 { return Err(io::Error::last_os_error()) }
            Ok(())
        });
    }
    Ok((master, command.spawn()?))
}
