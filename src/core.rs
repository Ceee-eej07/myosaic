//! The rules and parsing that need no Apple framework, so they can be unit tested.

use serde_json::Value;

pub const HOME: &str = "https://music.youtube.com/";
pub const HOME_HOST: &str = "music.youtube.com";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Route {
    Allow,
    Browser,
    Block,
}

const SIGN_IN: [&str; 6] = [
    "accounts.google.com",
    "myaccount.google.com",
    "consent.google.com",
    "gds.google.com",
    "accounts.youtube.com",
    "consent.youtube.com",
];

/// Where a top-level navigation may go. `clicked` is a link the user pressed, as opposed
/// to a redirect made during sign-in. `host` is the one WebKit parsed, never our own guess.
pub fn route(scheme: &str, host: &str, port: Option<u16>, has_user: bool, path: &str, clicked: bool) -> Route {
    let host = host.to_ascii_lowercase();
    if scheme != "https" || host.is_empty() || has_user || port.is_some_and(|p| p != 443) {
        return Route::Block;
    }
    if host == HOME_HOST || SIGN_IN.contains(&host.as_str()) || is_country_sign_in(&host) {
        return Route::Allow;
    }
    if host == "www.youtube.com" || host == "youtube.com" {
        return if clicked && path != "/signin" { Route::Browser } else { Route::Allow };
    }
    if clicked { Route::Browser } else { Route::Block }
}

/// Google finishes sign-in on the country's own domain, such as accounts.google.com.ph.
fn is_country_sign_in(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("accounts.google.") else { return false };
    let country = rest.strip_prefix("com.").or_else(|| rest.strip_prefix("co.")).unwrap_or(rest);
    country.len() == 2 && country.bytes().all(|b| b.is_ascii_lowercase())
}

/// Artwork comes from the page, so only Google's image hosts are let through.
pub fn artwork(url: &str) -> String {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    let known = ["googleusercontent.com", "ytimg.com", "ggpht.com"];
    let ok = known.iter().any(|d| host.strip_suffix(d).is_some_and(|sub| sub.is_empty() || sub.ends_with('.')));
    if ok && !host.contains(['@', ':', '\\']) { url.to_owned() } else { String::new() }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub artwork: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Player {
    pub track: Track,
    pub time: f64,
    pub playing: bool,
    pub liked: bool,
    pub ad: bool,
}

impl Player {
    pub fn parse(json: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(json).ok()?;
        let text = |k: &str| v[k].as_str().unwrap_or("").chars().take(500).collect::<String>();
        let number = |k: &str| v[k].as_f64().filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
        let flag = |k: &str| v[k].as_bool().unwrap_or(false);
        Some(Self {
            track: Track {
                title: text("title"),
                artist: text("artist"),
                artwork: artwork(v["artwork"].as_str().unwrap_or("")),
                duration: number("duration"),
            },
            time: number("time"),
            playing: flag("playing"),
            liked: flag("liked"),
            ad: flag("ad"),
        })
    }
}

/// The background's settings, checked field by field. They come from ui/background.html and are read
/// back from disk, and end up in the music page's CSS, so nothing unexpected may get through.
pub fn background(value: &Value) -> Value {
    let pick = |key: &str, allowed: &[&str]| {
        let given = value[key].as_str().unwrap_or("");
        allowed.iter().find(|a| **a == given).unwrap_or(&allowed[0]).to_string()
    };
    let color = |key: &str, fallback: &str| {
        let given = value[key].as_str().unwrap_or("");
        let ok = given.len() == 7 && given.starts_with('#') && given[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if ok { given.to_owned() } else { fallback.to_owned() }
    };
    let number = |key: &str, max: u64, fallback: u64| value[key].as_u64().map_or(fallback, |n| n.min(max));
    serde_json::json!({
        "kind": pick("kind", &["mosaic", "cover", "color", "picture"]),
        "color": color("color", "#2b2440"),
        "color2": color("color2", ""),
        "blur": number("blur", 120, 80),
        "fade": number("fade", 90, 15),
        "mosaicBlur": number("mosaicBlur", 120, 0),
        "mosaicFade": number("mosaicFade", 90, 15),
        "pictureBlur": number("pictureBlur", 120, 0),
        "pictureFade": number("pictureFade", 90, 0),
        "tone": pick("tone", &["auto", "dark", "light"]),
    })
}

/// A background picture: a JPEG the editor has already shrunk, as a data: address, or nothing.
pub fn picture(data: &str) -> Option<&str> {
    let body = data.strip_prefix("data:image/jpeg;base64,")?;
    let ok = !body.is_empty() && data.len() <= 8 << 20 && body.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
    ok.then_some(data)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub time: f64,
    pub text: String,
}

/// Lines of an .lrc file, in order. A line may carry several times.
pub fn parse_lrc(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in source.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(time) = parse_stamp(stamp) else { break };
            times.push(time);
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|time| Line { time, text: rest.to_owned() }));
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

fn parse_stamp(stamp: &str) -> Option<f64> {
    let (minutes, seconds) = stamp.split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !digits(minutes) || !digits(seconds) {
        return None;
    }
    Some(minutes.parse::<u32>().ok()? as f64 * 60.0 + seconds.parse::<f64>().ok()?)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lyrics {
    pub synced: Vec<Line>,
    pub plain: String,
}

impl Lyrics {
    fn from_entry(entry: &Value) -> Self {
        Self {
            synced: parse_lrc(entry["syncedLyrics"].as_str().unwrap_or("")),
            plain: entry["plainLyrics"].as_str().unwrap_or("").to_owned(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.synced.is_empty() && self.plain.is_empty()
    }
}

/// The best lyrics so far for a song, from one or more of lrclib.net's answers.
#[derive(Debug, Clone, Default)]
pub struct Match {
    pub lyrics: Lyrics,
    /// How far its length is from the song's, in seconds.
    off: f64,
}

impl Match {
    /// Synced lyrics of the right length: no need to look further.
    pub fn sure(&self) -> bool {
        !self.lyrics.synced.is_empty() && self.off <= 3.0
    }

    /// Sure ones first, then synced ones, then the closest in length.
    pub fn or_better(self, other: Self) -> Self {
        let rank = |m: &Self| (m.lyrics.is_empty(), !m.sure(), m.lyrics.synced.is_empty());
        match rank(&other).cmp(&rank(&self)) {
            std::cmp::Ordering::Less => other,
            std::cmp::Ordering::Equal if other.off < self.off => other,
            _ => self,
        }
    }
}

/// One of lrclib.net's answers. A video can run a little longer than the song, so up to ten
/// seconds apart still counts, unless it was slowed down or sped up. None if it isn't an answer at all.
pub fn pick_lyrics(json: &[u8], track: &Track) -> Option<Match> {
    let entries: Value = serde_json::from_slice(json).ok()?;
    let title = plain_words(&track.title);
    let altered = ["slowed", "spedup", "nightcore"].iter().any(|word| title.contains(word));
    let most = if altered { 3.0 } else { 10.0 };
    Some(entries.as_array()?.iter()
        .filter_map(|entry| {
            let off = (entry["duration"].as_f64()? - track.duration).abs();
            // A search by words finds other songs too.
            let name = plain_words(&undecorated(entry["trackName"].as_str()?));
            (off <= most && !name.is_empty() && title.contains(&name)).then(|| Match { lyrics: Lyrics::from_entry(entry), off })
        })
        .fold(Match::default(), Match::or_better))
}

/// The searches to make for a song, best first: the title and artist as they are, then without what
/// uploads add to them, then by words. They hold the title and artist, nothing else.
pub fn lyrics_urls(track: &Track) -> Vec<String> {
    let named = |title: &str, artist: &str| format!("https://lrclib.net/api/search?track_name={}&artist_name={}", encode(title), encode(artist));
    let (title, artist) = (undecorated(&track.title), first_artist(&track.artist));
    let mut urls = vec![named(&track.title, &track.artist)];
    // A label's upload: "Artist - Title (Official Lyric Video)", from the label's channel.
    if let Some((who, what)) = title.split_once(" - ") {
        urls.push(named(what.trim(), first_artist(who)));
        urls.push(format!("https://lrclib.net/api/search?q={}", encode(&format!("{} {}", what.trim(), first_artist(who)))));
    } else {
        urls.push(named(&title, artist));
        urls.push(format!("https://lrclib.net/api/search?q={}", encode(&format!("{title} {artist}"))));
    }
    urls.dedup();
    urls
}

/// Whether an upload is a karaoke or minus-one version. Those show the words themselves. A song that's only
/// called Karaoke isn't one.
pub fn is_karaoke(track: &Track) -> bool {
    let find = |text: &str| {
        let text = text.trim().to_lowercase().replace("minus-one", "minus one");
        let words = ["karaoke", "videoke", "minus one", "minusone", "backing track", "without vocal", "no vocals", "カラオケ"];
        words.iter().filter_map(|w| text.find(w)).min()
    };
    let (mut depth, mut outside, mut inside) = (0_u32, String::new(), String::new());
    for c in track.title.chars() {
        match c {
            '(' | '[' | '【' => depth += 1,
            ')' | ']' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => outside.push(c),
            _ => inside.push(c),
        }
    }
    let named = find(&outside).is_some_and(|at| at > 0 || outside.contains([':', '|']) || outside.contains(" - "));
    find(&track.artist).is_some() || find(&inside).is_some() || named
}

/// A title without its brackets, "| ..." and "feat. ...". The title itself if nothing else is left.
fn undecorated(title: &str) -> String {
    let (mut depth, mut kept) = (0_u32, String::new());
    for c in title.chars() {
        match c {
            '(' | '[' | '【' => depth += 1,
            ')' | ']' | '】' => depth = depth.saturating_sub(1),
            '|' if depth == 0 => break,
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let kept = before_guest(&kept).split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.is_empty() { title.trim().to_owned() } else { kept }
}

fn before_guest(text: &str) -> &str {
    let lower = text.to_ascii_lowercase();
    let cut = [" feat. ", " feat ", " ft. ", " ft "].iter().filter_map(|g| lower.find(g)).min();
    &text[..cut.unwrap_or(text.len())]
}

fn first_artist(artist: &str) -> &str {
    let artist = before_guest(artist);
    let cut = [", ", " & ", " x ", " and "].iter().filter_map(|s| artist.find(s)).min();
    artist[..cut.unwrap_or(artist.len())].trim()
}

/// Letters and digits only, in lower case, to compare titles by.
fn plain_words(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.chunks(3).flat_map(|three| {
        let bits = three.iter().fold(0, |sum, b| sum << 8 | usize::from(*b)) << (8 * (3 - three.len()));
        (0..4).map(move |i| if i <= three.len() { char::from(LETTERS[bits >> (18 - 6 * i) & 63]) } else { '=' })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(host: &str, path: &str, clicked: bool) -> Route {
        route("https", host, None, false, path, clicked)
    }

    #[test]
    fn music_and_sign_in_open_in_the_window() {
        for host in ["music.youtube.com", "accounts.google.com", "accounts.google.com.ph", "accounts.google.de", "accounts.google.co.uk"] {
            assert_eq!(go(host, "/", false), Route::Allow, "{host}");
        }
        assert_eq!(go("www.youtube.com", "/signin", true), Route::Allow);
    }

    #[test]
    fn clicked_links_elsewhere_go_to_the_browser() {
        assert_eq!(go("www.youtube.com", "/watch", true), Route::Browser);
        assert_eq!(go("example.com", "/", true), Route::Browser);
    }

    #[test]
    fn redirects_elsewhere_and_lookalikes_are_blocked() {
        for host in ["example.com", "accounts.google.com.evil.com", "accounts.google.evil", "music.youtube.com.co", "evilmusic.youtube.com", ""] {
            assert_eq!(go(host, "/", false), Route::Block, "{host}");
        }
        assert_eq!(route("http", HOME_HOST, None, false, "/", true), Route::Block);
        assert_eq!(route("https", HOME_HOST, Some(8443), false, "/", true), Route::Block);
        assert_eq!(route("https", HOME_HOST, None, true, "/", true), Route::Block);
        assert_eq!(route("file", "", None, false, "/etc/passwd", true), Route::Block);
        assert_eq!(route("javascript", "", None, false, "", true), Route::Block);
    }

    #[test]
    fn artwork_only_from_google() {
        assert!(!artwork("https://lh3.googleusercontent.com/a").is_empty());
        for url in ["https://evilytimg.com/a", "http://i.ytimg.com/a", "https://x@i.ytimg.com/a", "https://evil.com/i.ytimg.com", "", "data:x"] {
            assert_eq!(artwork(url), "", "{url}");
        }
    }

    #[test]
    fn player_state_survives_bad_input() {
        let p = Player::parse(r#"{"title":"T","artist":"A","time":3.5,"duration":-1,"playing":true,"liked":"yes"}"#).unwrap();
        assert_eq!((p.track.title.as_str(), p.time, p.track.duration, p.playing, p.liked), ("T", 3.5, 0.0, true, false));
        assert_eq!(Player::parse("nope"), None);
    }

    #[test]
    fn background_settings_are_checked() {
        let bad = serde_json::json!({ "kind": "url(evil)", "color": "red;}", "color2": "#12345g", "blur": 9999, "fade": -4, "pictureBlur": "x", "tone": 3 });
        let defaults = background(&Value::Null);
        assert_eq!(defaults["kind"], "mosaic");
        assert_eq!(background(&bad), serde_json::json!({ "kind": "mosaic", "color": "#2b2440", "color2": "", "blur": 120, "fade": 15, "mosaicBlur": 0, "mosaicFade": 15, "pictureBlur": 0, "pictureFade": 0, "tone": "auto" }));
        let good = serde_json::json!({ "kind": "color", "color": "#ffd9c7", "color2": "#CFE3FF", "blur": 0, "fade": 10, "mosaicBlur": 3, "mosaicFade": 0, "pictureBlur": 5, "pictureFade": 20, "tone": "light" });
        assert_eq!(background(&good), good);
        assert_eq!(background(&serde_json::json!({ "color": "#ééé" }))["color"], "#2b2440");
    }

    #[test]
    fn background_picture_is_only_ever_a_jpeg() {
        assert!(picture("data:image/jpeg;base64,/9j/4AAQ+w==").is_some());
        for data in ["", "https://evil.com/a.jpg", "data:image/svg+xml;base64,AAAA", "data:image/jpeg;base64,", "data:image/jpeg;base64,AA\")}"] {
            assert_eq!(picture(data), None, "{data}");
        }
    }

    #[test]
    fn lrc_is_sorted_and_keeps_repeats() {
        let lines = parse_lrc("[ar:Someone]\n[00:12.50]One\r\n[01:02.03][00:20]Two\n\n[00:15.1]\nno stamp\n[00:21] [x] y");
        let got: Vec<_> = lines.iter().map(|l| (l.time, l.text.as_str())).collect();
        assert_eq!(got, [(12.5, "One"), (15.1, ""), (20.0, "Two"), (21.0, "[x] y"), (62.03, "Two")]);
        assert!(parse_lrc("").is_empty());
    }

    fn track(title: &str, artist: &str, duration: f64) -> Track {
        Track { title: title.into(), artist: artist.into(), duration, ..Default::default() }
    }

    #[test]
    fn lyrics_match_on_length_and_prefer_synced() {
        let json = r#"[{"trackName":"Song","duration":300,"syncedLyrics":"[00:01]live"},{"trackName":"Song","duration":201,"plainLyrics":"plain"},
            {"trackName":"Song","duration":207,"syncedLyrics":"[00:01]longer"},{"trackName":"Other","duration":200,"syncedLyrics":"[00:01]wrong"},
            {"trackName":"SONG (Remastered)","duration":199.5,"syncedLyrics":"[00:01]right","plainLyrics":"right"}]"#.as_bytes();
        let pick = |duration| pick_lyrics(json, &track("Song (Official Video)", "A", duration)).unwrap();
        assert_eq!(pick(200.0).lyrics.synced[0].text, "right");
        assert!(pick(200.0).sure());
        assert_eq!(pick(212.0).lyrics.synced[0].text, "longer");
        assert!(!pick(212.0).sure());
        assert!(pick(100.0).lyrics.is_empty());
        assert!(pick_lyrics(json, &track("Song (slowed + reverb)", "A", 212.0)).unwrap().lyrics.is_empty());
        assert!(pick_lyrics(b"<html>", &track("Song", "A", 200.0)).is_none());
        assert_eq!(pick(212.0).or_better(pick(200.0)).or_better(pick(100.0)).lyrics.synced[0].text, "right");
    }

    #[test]
    fn lyrics_searches_drop_what_uploads_add() {
        assert_eq!(lyrics_urls(&track("A & B+", "Beyoncé", 0.0)),
            ["https://lrclib.net/api/search?track_name=A%20%26%20B%2B&artist_name=Beyonc%C3%A9", "https://lrclib.net/api/search?q=A%20%26%20B%2B%20Beyonc%C3%A9"]);
        let label = lyrics_urls(&track("Silent Sanctuary - Sa'yo (Official Lyric Video)", "Ivory Music", 0.0));
        assert_eq!(label[1], "https://lrclib.net/api/search?track_name=Sa%27yo&artist_name=Silent%20Sanctuary");
        assert_eq!(undecorated("Sining feat. Jay R [Lyrics] | Tarsier"), "Sining");
        assert_eq!(undecorated("(What's the Story)"), "(What's the Story)");
        assert_eq!((first_artist("Juan Caoile & Kyleswish"), first_artist("Ben&Ben")), ("Juan Caoile", "Ben&Ben"));
    }

    #[test]
    fn karaoke_uploads_are_told_from_songs() {
        for (title, artist) in [
            ("TADHANA - Up Dharma Down (KARAOKE VERSION)", "CoversPH"), ("TIBOK - EARL AGUSTIN | KARAOKE | MINUS ONE", "PINOY TV"),
            ("Pasilyo by Sunkissed Lola (Minus-one with back up vocals)", "AbbyCDEFG"), ("Destiny karaoke", "SingTunado"), ("Karaoke - Angels", "Someone"),
            ("My Way in the Style of Frank Sinatra", "Sunfly Karaoke"), ("【カラオケ】Lemon", "Someone"), ("Hawak Kamay (Minus One)", "Yeng Constantino"),
        ] {
            assert!(is_karaoke(&track(title, artist, 0.0)), "{title}");
        }
        for (title, artist) in [("Tadhana", "Up Dharma Down"), ("Karaoke", "Drake"), ("Karaoke Queen", "Someone"), ("Minus One", "Someone"), ("Perfect (Instrumental)", "Ed Sheeran")] {
            assert!(!is_karaoke(&track(title, artist, 0.0)), "{title}");
        }
    }

    #[test]
    fn base64_pads() {
        for (plain, coded) in [("", ""), ("M", "TQ=="), ("Ma", "TWE="), ("Man", "TWFu"), ("é✓", "w6ninJM=")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
    }
}
