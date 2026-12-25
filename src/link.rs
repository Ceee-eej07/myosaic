//! What the app and its shell helper share: where they meet, and how input is framed.
//! Output from the shell comes back as plain bytes.

use std::ffi::{CStr, OsStr};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

/// The one folder outside its sandbox that the app may use; see macos/app.entitlements.
const FOLDER: &str = "Library/Application Support/Myosaic Terminal";

/// The real home folder. In the sandbox, $HOME is the app's container.
pub fn home() -> PathBuf {
    // SAFETY: getpwuid's answer is read before anything else can call it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        assert!(!entry.is_null(), "every user has a home");
        PathBuf::from(OsStr::from_bytes(CStr::from_ptr((*entry).pw_dir).to_bytes()))
    }
}

pub fn folder() -> PathBuf {
    home().join(FOLDER)
}

pub fn socket() -> PathBuf {
    folder().join("socket")
}

#[derive(Debug, PartialEq)]
pub enum Input {
    Keys(Vec<u8>),
    Size { cols: u16, rows: u16 },
}

impl Input {
    pub fn send(&self, to: &mut impl Write) -> io::Result<()> {
        let (kind, body) = match self {
            Self::Keys(keys) => (0, keys.clone()),
            Self::Size { cols, rows } => (1, [cols.to_be_bytes(), rows.to_be_bytes()].concat()),
        };
        let mut frame = vec![kind];
        frame.extend(u32::try_from(body.len()).map_err(io::Error::other)?.to_be_bytes());
        frame.extend(body);
        to.write_all(&frame)
    }

    pub fn receive(from: &mut impl Read) -> io::Result<Self> {
        let mut head = [0; 5];
        from.read_exact(&mut head)?;
        let length = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
        if length > 64 << 20 { return Err(io::Error::other("too long")) }
        let mut body = vec![0; length as usize];
        from.read_exact(&mut body)?;
        match (head[0], body.as_slice()) {
            (0, _) => Ok(Self::Keys(body)),
            (1, &[a, b, c, d]) => Ok(Self::Size { cols: u16::from_be_bytes([a, b]), rows: u16::from_be_bytes([c, d]) }),
            _ => Err(io::Error::other("unknown frame")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_survives_the_trip() {
        let sent = [Input::Size { cols: 300, rows: 40 }, Input::Keys("é\r".into()), Input::Keys(vec![])];
        let mut wire = vec![];
        for input in &sent { input.send(&mut wire).unwrap() }
        let mut wire = wire.as_slice();
        for input in &sent { assert_eq!(Input::receive(&mut wire).unwrap(), *input) }
        assert!(Input::receive(&mut wire).is_err());
        assert!(Input::receive(&mut [9, 0, 0, 0, 0].as_slice()).is_err());
    }
}
