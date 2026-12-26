//! `./build.sh probe`: plays a song muted and signed out, presses the buttons through
//! bridge.js and says what worked. Run it when YouTube Music changes its page.
//! `./build.sh probe -theme black` does it with a theme on, and YTM_PROBE_BACKGROUND takes the
//! background's settings as JSON, such as {"kind":"color","color":"#ffd9c7"}. YTM_PROBE_PICTURE is
//! a file holding a picture as a data: address.

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::*;

use crate::app::{App, text};

/// What each page says about itself, to tell a broken selector from a page that isn't being drawn.
const FACTS: &str = "JSON.stringify({
  visible: document.visibilityState,
  bar: document.querySelector('ytmusic-player-bar')?.getBoundingClientRect().toJSON(),
  buttons: ['#play-pause-button', '.next-button', '.previous-button', '#button-shape-like button'].map((s) => !!document.querySelector('ytmusic-player-bar ' + s)),
  icons: [...document.querySelectorAll('yt-icon')].filter((i) => i.querySelector('svg') || i.shadowRoot?.querySelector('svg')).length + '/' + document.querySelectorAll('yt-icon').length,
  bg: getComputedStyle(document.body, '::before').backgroundImage.slice(0, 40) + ' ' + getComputedStyle(document.body, '::before').backgroundImage.length,
  filter: getComputedStyle(document.body, '::before').filter,
  barAt: window.barAt || 'never', now: Math.round(performance.now()), idle: typeof requestIdleCallback,
  footer: (() => { const e = document.querySelector('ytmusic-player-bar, ytmusic-miniplayer'); return e && [getComputedStyle(e).backgroundColor, 'under it ' + getComputedStyle(document.querySelector('#player-bar-background') || e).backgroundColor, e.matches(':hover') ? 'pointer on it' : 'pointer away', 'focus: ' + (e.querySelector(':focus-visible')?.outerHTML.slice(0, 70) || 'none'), 'window active: ' + document.hasFocus(), 'a pointer there meets ' + (document.elementFromPoint(500, innerHeight - 30)?.closest('ytmusic-player-bar, ytmusic-miniplayer') === e ? 'the footer' : 'something else')]; })(),
  bars: ['ytmusic-player-bar #play-pause-button', 'ytmusic-miniplayer .ytmusicPlayerControlsPlayPauseButton button'].map((s) => !!document.querySelector(s)),
  lyricsButton: document.querySelector('#app-lyrics-button')?.getBoundingClientRect().toJSON(),
  tone: document.documentElement.dataset.appTone,
  veil: document.documentElement.style.getPropertyValue('--app-veil'),
  accent: document.documentElement.style.getPropertyValue('--app-accent'),
  theme: (document.getElementById('app-theme')?.textContent.match(/(Vinyl|Ember|Float|Mono|Vivid|Soft):|#000/) || document.getElementById('app-theme')?.textContent.match(/Glass look/) || ['none'])[0],
  cards: document.querySelectorAll('ytmusic-two-row-item-renderer').length,
  lyrics: [document.documentElement.dataset.appLyrics, document.documentElement.hasAttribute('data-app-lyrics-open')],
  cover: (() => { const c = document.querySelector('#app-lyrics-full .app-cover'); return c && [getComputedStyle(c).animationName, getComputedStyle(c).animationPlayState, getComputedStyle(c).transform, getComputedStyle(c).borderRadius]; })(),
  filling: document.documentElement.hasAttribute('data-app-fullscreen'),
  film: (() => { const f = document.querySelector('.app-film'); return f && [document.querySelector('#app-lyrics-full').hasAttribute('data-film'), f.width, f.height, 'brightest ' + Math.max(...f.getContext('2d').getImageData(0, 0, f.width, f.height).data.filter((_, i) => i % 4 < 3 && i % 28 < 3))]; })(),
  karaoke: document.querySelector('#app-lyrics-full')?.hasAttribute('data-karaoke'),
  next: document.querySelectorAll('#app-lyrics-full .app-line.next').length,
  lines: [...document.querySelectorAll('.app-line.on')].map((l) => [l.parentNode.id || 'full', l.textContent, Math.round(l.getBoundingClientRect().y)]),
})";

const MUTE: &str = "for (const e of ['play', 'playing', 'volumechange']) document.addEventListener(e, (x) => { if (!x.target.muted) x.target.muted = true; }, true); setInterval(() => { if (!window.barAt && document.querySelector('ytmusic-player-bar #play-pause-button')) window.barAt = Math.round(performance.now()); }, 100);";

impl App {
    pub fn probe_configure(&self, config: &WKWebViewConfiguration) {
        let mtm = MainThreadMarker::from(self);
        unsafe {
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            let mute = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                WKUserScript::alloc(mtm), &text(MUTE), WKUserScriptInjectionTime::AtDocumentStart, false);
            config.userContentController().addUserScript(&mute);
        }
    }

    pub fn probe_start(&self) {
        self.probe_age();
        self.set_lyrics(true);
        let background = std::env::var("YTM_PROBE_BACKGROUND").ok().and_then(|b| serde_json::from_str(&b).ok());
        println!("--- background {background:?}");
        self.set_background(&background.unwrap_or_default());
        if let Some(data) = std::env::var("YTM_PROBE_PICTURE").ok().and_then(|path| std::fs::read_to_string(path).ok()) {
            println!("--- picture accepted: {}", self.set_picture(&data));
        }
        // YTM_PROBE_DISCORD=1: show the song in Discord, pause, play and jump, and print what Discord answers.
        if std::env::var_os("YTM_PROBE_DISCORD").is_some() { self.probe_discord() }
        self.probe_show_windows();
        if std::env::var_os("YTM_PROBE_HIDE").is_some() { self.probe_hide(true) }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(80));
            println!("--- gave up after 80 s: the page stopped reporting, or never played");
            std::process::exit(1);
        });
        // YTM_PROBE_SONG=id: another song.
        let song = std::env::var("YTM_PROBE_SONG").unwrap_or_else(|_| "fJ9rUzIMcZQ".into());
        self.probe_width(0);
        let page = if std::env::var_os("YTM_PROBE_GUIDE").is_some() { String::new() } else { format!("watch?v={song}") };
        self.load(&format!("https://music.youtube.com/{page}"));
    }

    /// Reports come about once a second, and up to four times a second while playing.
    pub fn probe_tick(&self) {
        let (player, status, lines) = self.probe_state();
        // Signed out, ads come first. Let them play, and count only the song.
        static ADS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if player.ad {
            if ADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 { println!("--- an ad: {}", player.track.title) }
            return;
        }
        if self.ivars().ticks.get() == 0 || player.time > 0.0 && self.ivars().ticks.get() < 3 {
            println!("--- {:.1} s after launch: {} at {:.1}", self.probe_age(), player.track.title, player.time);
        }
        let tick = self.ivars().ticks.get() + 1;
        self.ivars().ticks.set(tick);
        if tick.is_multiple_of(10) {
            println!("{tick} {player:?} lyrics={status}/{lines}");
        }
        let step = |name: &str| println!("--- {name}");
        // YTM_PROBE_BAR=new or old: stop with 3 unless this session got that one of YouTube's player bars. Try again until it does.
        if tick == 6 && let Ok(bar) = std::env::var("YTM_PROBE_BAR") {
            self.command(&format!("if (!!document.querySelector('ytmusic-player-bar #play-pause-button') !== {}) window.webkit.messageHandlers.player.postMessage('{{\"cmd\":\"wrongBar\"}}')", bar == "old"));
        }
        // YTM_PROBE_SWAP=1: F for full screen with lyrics, then the mini player and back.
        if std::env::var_os("YTM_PROBE_SWAP").is_some() {
            match tick {
                8 => { self.probe_unpin(); self.command("ytm.seek(60)") }
                20 => { self.probe_key(0, 'f'); self.probe_swap("pressed F") }
                30 => self.probe_point(400.0),
                36 => { self.probe_swap("full screen"); self.probe_facts(); self.probe_snapshots("fs") }
                38 => self.command("document.querySelector('.app-swap').click()"),
                40..=42 => self.probe_point(30.0),
                43 => { self.probe_facts(); self.probe_snapshots("fs2") }
                46 => self.probe_key(0, 'f'),
                62 => { self.probe_swap("pressed F again"); self.probe_facts() }
                66 => self.toggle_mini(),
                74 => { self.probe_swap("mini player on"); self.probe_snapshots("swap") }
                78 => self.show_main(),
                84 => self.probe_swap("main window back"),
                88 => std::process::exit(0),
                _ => {}
            }
            return;
        }
        // YTM_PROBE_GUIDE=1200,800: collapse and open the sidebar from the button at the top left, on Home, in a window
        // that's 1200 wide while the page loads and 800 after.
        if std::env::var_os("YTM_PROBE_GUIDE").is_some() {
            let press = "document.querySelector('ytmusic-nav-bar #guide-button, #guide-button').click()";
            match tick {
                2 => self.probe_width(1),
                5 => { self.probe_guide("open"); self.probe_snapshots("guide1") }
                6 => { self.command(press); self.probe_guide("just collapsed") }
                8 => { self.probe_guide("collapsed"); self.probe_snapshots("guide2") }
                9 => { self.command(press); self.probe_guide("just opened") }
                11 => { self.probe_guide("open again"); self.probe_snapshots("guide3") }
                13 => std::process::exit(0),
                _ => {}
            }
            return;
        }
        // YTM_PROBE_KARAOKE=1, with a karaoke YTM_PROBE_SONG: its video over the whole window, without lyrics.
        if std::env::var_os("YTM_PROBE_KARAOKE").is_some() {
            match tick {
                10 => self.command("document.querySelector('#app-lyrics-button').click(); ytm.seek(40)"),
                20 => { self.probe_facts(); self.probe_snapshots("karaoke") }
                26 => std::process::exit(0),
                _ => {}
            }
            return;
        }
        if std::env::var_os("YTM_PROBE_DISCORD").is_some() {
            match tick {
                24 => { step("pause"); self.command("ytm.toggle()") }
                32 => { step("play"); self.command("ytm.toggle()") }
                56 => { step("jump to 100"); self.command("ytm.seek(100)") }
                84 => std::process::exit(0),
                _ => {}
            }
            return;
        }
        // YTM_PROBE_DIVIDER=1: open and hide the terminal both ways round. No line may stay behind.
        if std::env::var_os("YTM_PROBE_DIVIDER").is_some() {
            match tick {
                4 => { self.show_terminal(true); self.probe_window("open") }
                7 => self.show_terminal(false),
                9 => self.probe_window("hidden"),
                10 => self.move_terminal(),
                12 => { self.probe_window("moved"); self.show_terminal(false) }
                14 => { self.probe_window("hidden again"); self.move_terminal() }
                16 => { self.probe_window("moved back"); self.show_terminal(false) }
                17 => std::process::exit(0),
                _ => {}
            }
            return;
        }
        // YTM_PROBE_SHORT=60: only load, wait that many reports and say what the page looks like.
        if let Some(end) = std::env::var("YTM_PROBE_SHORT").ok().and_then(|n| n.parse::<u32>().ok()) {
            // YTM_PROBE_HIDE=1: the window is away while the page loads, then comes back.
            if tick == 8 && std::env::var_os("YTM_PROBE_HIDE").is_some() { self.probe_facts(); self.probe_hide(false) }
            if tick == end { self.probe_facts() }
            if tick == end + 3 { std::process::exit(0) }
            return;
        }
        match tick {
            25 => { step("seek 60"); self.command("ytm.seek(60)") }
            // The lyrics, in the player's tab and then over the whole window from the button.
            27 => { step("lyrics tab"); self.command("[...document.querySelectorAll('ytmusic-player-page tp-yt-paper-tab')].find((t) => /lyrics/i.test(t.textContent)).click()") }
            37 => { step("facts"); self.probe_facts() }
            38 => { step("tab snapshot"); self.probe_snapshots("tab") }
            40 => { step("full lyrics"); self.command("document.querySelector('#app-lyrics-button').click()") }
            48 => { step("facts"); self.probe_facts() }
            49 => { step("lyrics snapshot"); self.probe_snapshots("full") }
            51 => { step("close lyrics, home"); self.command("ytm.fullLyrics(false); document.querySelector('ytmusic-guide-entry-renderer tp-yt-paper-item').click()") }
            58 => { step("home snapshot"); self.probe_snapshots("home") }
            60 => { step("pause"); self.command("ytm.toggle()") }
            64 => { step("play"); self.command("ytm.toggle()") }
            80 => { step("next"); self.command("ytm.next()") }
            // The terminal: a shell in the helper, a lot of output, then a tab closed on a running program.
            66 => { step("terminal"); self.show_terminal(true) }
            74 => { step("type"); self.probe_type("claude --version; codex --version; pwd; tty; tput cols; time seq 1 200000 | tail -c 1200000; echo é✓ $((6*7))") }
            92 => { step("terminal snapshot"); self.probe_snapshots("terminal"); self.probe_screen() }
            94 => { step("side"); self.move_terminal() }
            98 => { step("side snapshot"); self.probe_snapshots("side"); self.move_terminal(); self.probe_type("clear; cat > /dev/null; sleep 98765"); self.terminal("add", &serde_json::json!("echo by-button")) }
            101 => { step("press keys"); for key in "echo by-keys\r".chars() { self.probe_key(2, key) } }
            107 => self.probe_screen(),
            104 => { step("close the tab"); self.terminal("(() => document.querySelector('.tab button:last-child').click())", &serde_json::json!([])) }
            110 => { println!("--- ad reports: {}", ADS.load(std::sync::atomic::Ordering::Relaxed)); step("done"); std::process::exit(0) }
            _ => {}
        }
    }

    fn probe_width(&self, place: usize) {
        let width = std::env::var("YTM_PROBE_GUIDE").ok().and_then(|w| w.split(',').nth(place)?.parse().ok());
        let window = self.probe_views()[0].1.window().expect("it's in the main window");
        if let Some(width) = width { window.setContentSize(objc2_foundation::NSSize::new(width, 800.0)) }
    }

    fn probe_guide(&self, when: &'static str) {
        let read = "(() => { const at = (s) => { const e = document.querySelector(s); if (!e) return s + ' none'; const r = e.getBoundingClientRect(), c = getComputedStyle(e); return s.replace(/ytmusic-/g, '') + ' ' + [r.x, r.y, r.width, r.height].map(Math.round) + (c.display === 'none' ? ' none' : '') + (c.visibility === 'hidden' ? ' hidden' : '') + (c.zIndex === 'auto' ? '' : ' z' + c.zIndex); }; const app = document.querySelector('ytmusic-app'); return [innerWidth + ' ' + [...app.attributes].map((a) => a.name).join(' '), 'guide ' + getComputedStyle(document.querySelector('ytmusic-app-layout')).getPropertyValue('--ytmusic-guide-width'), ...['ytmusic-nav-bar', '#left-content', '#app-nav', 'tp-yt-app-drawer#guide', '#guide-wrapper', '#guide-wrapper #guide-button', '#guide-wrapper ytmusic-guide-entry-renderer', '#mini-guide ytmusic-guide-entry-renderer', 'ytmusic-carousel-shelf-renderer', 'tp-yt-app-drawer#guide #scrim'].map(at), 'header ' + (() => { let e = document.querySelector('#guide-wrapper #guide-button'), p = []; for (; e && e.id !== 'guide-wrapper'; e = e.parentElement) p.push(e.localName + '#' + e.id + '.' + e.className); return p.join(' < '); })()].join(' | '); })()";
        let done = RcBlock::new(move |answer: *mut AnyObject, error: *mut NSError| {
            let (answer, error) = unsafe { (answer.as_ref(), error.as_ref()) };
            println!("--- sidebar {when}: {}", answer.and_then(|a| a.downcast_ref::<NSString>()).map_or_else(|| format!("{error:?}"), |a| a.to_string()));
        });
        unsafe { self.probe_views()[0].1.evaluateJavaScript_completionHandler(&text(read), Some(&done)) };
    }

    fn probe_type(&self, words: &str) {
        self.terminal("((keys) => send('keys', { id: 1, keys: keys + '\\r' }))", &serde_json::json!(words));
    }

    /// What the window itself draws, without the web pages in it: just the divider, if there is one.
    fn probe_window(&self, when: &str) {
        use objc2_app_kit::NSView;
        let (_, web) = self.probe_views()[0];
        let split = web.window().and_then(|w| w.contentView()).expect("it's in the main window");
        split.layoutSubtreeIfNeeded();
        let size = split.bounds().size;
        let frames: Vec<_> = split.subviews().iter().filter(|v: &objc2::rc::Retained<NSView>| !v.isHidden()).map(|v| {
            let f = v.frame();
            [f.origin.x, f.origin.y, f.size.width, f.size.height]
        }).collect();
        println!("--- terminal {when}: window {}x{}, showing {frames:?}", size.width, size.height);
        if let Some(picture) = split.bitmapImageRepForCachingDisplayInRect(split.bounds()) {
            split.cacheDisplayInRect_toBitmapImageRep(split.bounds(), &picture);
            let path = std::env::temp_dir().join(format!("myosaic-probe-window-{}.png", when.replace(' ', "-")));
            let png = unsafe { picture.representationUsingType_properties(objc2_app_kit::NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) };
            if let Some(png) = png { println!("saved {} {}", path.display(), std::fs::write(&path, png.to_vec()).is_ok()) }
        }
    }

    /// The pointer moving to a height above the bottom of the main window, without touching the real one.
    fn probe_point(&self, up: f64) {
        use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
        let (_, web) = self.probe_views()[0];
        let window = web.window().expect("it's in the main window");
        for x in [500.0, 510.0] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                NSEventType::MouseMoved, objc2_foundation::NSPoint::new(x, up), NSEventModifierFlags::empty(), objc2_foundation::NSProcessInfo::processInfo().systemUptime(), window.windowNumber(), None, 0, 0, 0.0);
            if let Some(event) = event { web.mouseMoved(&event) }
        }
    }

    /// A key press as macOS would deliver it, to check the terminal really has the focus.
    fn probe_key(&self, view: usize, key: char) {
        use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
        let window = self.probe_views()[view].1.window().expect("it's in the main window");
        let code = match key { '\r' => 36, 'f' => 3, _ => 0 };
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, objc2_foundation::NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0, window.windowNumber(), None,
                &text(&key.to_string()), &text(&key.to_string()), false, code);
            if let Some(event) = event { window.sendEvent(&event) }
        }
    }

    fn probe_screen(&self) {
        let read = "(() => { const b = [...tabs.values()].at(-1)?.term.buffer.active; return b ? Array.from({ length: b.length }, (_, i) => b.getLine(i).translateToString(true)).filter((l) => l && !/^[0-9]+$/.test(l)).join('\\n') : 'no tab'; })()";
        let done = RcBlock::new(|answer: *mut AnyObject, _: *mut NSError| {
            let answer = unsafe { answer.as_ref() }.and_then(|a| a.downcast_ref::<NSString>());
            println!("screen: {}", answer.map(ToString::to_string).unwrap_or_default());
        });
        let (_, web) = self.probe_views()[2];
        unsafe { web.evaluateJavaScript_completionHandler(&text(read), Some(&done)) };
    }

    fn probe_age(&self) -> f64 {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
    }

    fn probe_facts(&self) {
        for (name, web) in self.probe_views() {
            let done = RcBlock::new(move |answer: *mut AnyObject, error: *mut NSError| {
                let (answer, error) = unsafe { (answer.as_ref(), error.as_ref()) };
                println!("{name}: {}", answer.and_then(|a| a.downcast_ref::<NSString>()).map_or_else(|| format!("{error:?}"), |a| a.to_string()));
            });
            unsafe { web.evaluateJavaScript_completionHandler(&text(FACTS), Some(&done)) };
        }
    }

    fn probe_snapshots(&self, when: &str) {
        for (name, web) in self.probe_views() {
            let path = std::env::temp_dir().join(format!("myosaic-probe-{when}-{name}-{}.png", std::process::id()));
            let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
                let png = unsafe { image.as_ref() }.and_then(|i| i.TIFFRepresentation())
                    .and_then(|t| NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &t))
                    .and_then(|r| unsafe { r.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) });
                match png.map(|p| std::fs::write(&path, p.to_vec())) {
                    Some(Ok(())) => println!("saved {}", path.display()),
                    _ => println!("no snapshot of {}", path.display()),
                }
            });
            unsafe { web.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        }
    }
}
