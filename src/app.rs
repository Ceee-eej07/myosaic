use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_web_kit::*;
use serde_json::{Value, json};

use crate::core::{self, HOME, HOME_HOST, Lyrics, Player, Route};
use crate::discord::Discord;
use crate::menu;
use crate::terminal::Shells;

const TONE: &str = include_str!("../ui/tone.js");
const MOSAIC: &[u8] = include_bytes!("../ui/mosaic.webp");
const BACKDROP: &str = include_str!("../ui/backdrop.css");
const BRIDGE: &str = concat!(include_str!("../ui/tone.js"), include_str!("../ui/lyrics.js"), include_str!("../ui/bridge.js"));
const AD_FREE: &str = include_str!("../ui/adfree.js");
const AD_RULES: &str = include_str!("adblock.json");
const GLASS: &str = concat!(include_str!("../ui/backdrop.css"), include_str!("../ui/glass.css"), include_str!("../ui/brand.css"));
const BLACK: &str = concat!(include_str!("../ui/black.css"), include_str!("../ui/brand.css"));
const MINI: &str = include_str!("../ui/mini.html");
const LYRICS: &str = include_str!("../ui/lyrics.css");
const EDITOR: &str = include_str!("../ui/background.html");
const TERMINAL: &str = include_str!("../ui/terminal.html");
const XTERM: &str = include_str!("../ui/vendor/xterm.js");
const XTERM_FIT: &str = include_str!("../ui/vendor/addon-fit.js");
const XTERM_CSS: &str = include_str!("../ui/vendor/xterm.css");

const THEME: &str = "theme";
const CUSTOM_CSS: &str = "customCSS";
const LYRICS_ON: &str = "syncedLyrics";
const ADS_ALLOWED: &str = "adsAllowed";
const LYRICS_CENTERED: &str = "lyricsCentered";
const IN_DISCORD: &str = "showInDiscord";
const TERMINAL_BESIDE: &str = "terminalBeside";

struct Views {
    window: Retained<NSWindow>,
    web: Retained<WKWebView>,
    split: Retained<NSSplitView>,
    terminal: Retained<WKWebView>,
    mini: Retained<NSPanel>,
    mini_web: Retained<WKWebView>,
    editor: Retained<NSWindow>,
    editor_web: Retained<WKWebView>,
    world: Retained<WKContentWorld>,
    song: Retained<NSMenuItem>,
    _tray: Retained<NSStatusItem>,
}

#[derive(Default)]
struct LyricsState {
    enabled: bool,
    /// The song on now and since when, to wait until its title, artist and length have settled.
    seen: Option<(core::Track, Instant)>,
    /// The song asked for last. An answer for any other is dropped.
    asked: Option<core::Track>,
    status: &'static str,
    found: Lyrics,
    /// Seconds to show them later, or earlier if it's negative.
    shift: f64,
    /// A karaoke version is on: its video is shown as it is, without lyrics.
    karaoke: bool,
}

#[derive(Default)]
pub struct Ivars {
    views: OnceCell<Views>,
    player: RefCell<Player>,
    lyrics: RefCell<LyricsState>,
    background: RefCell<Value>,
    picture: RefCell<String>,
    timing: RefCell<Value>,
    /// Only there once it has been turned on.
    discord: RefCell<Option<Discord>>,
    /// Hide the window once it has left full screen; macOS can't do both at once.
    hide_next: Cell<bool>,
    session: OnceCell<Retained<NSURLSession>>,
    pub shells: RefCell<Shells>,
    #[cfg(feature = "probe")]
    pub ticks: std::cell::Cell<u32>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MyosaicApp"]
    #[ivars = Ivars]
    pub struct App;

    unsafe impl NSObjectProtocol for App {}

    unsafe impl NSApplicationDelegate for App {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            self.start();
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _: &NSApplication, _: bool) -> bool {
            self.show_main();
            false
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            let open = self.ivars().shells.borrow().count();
            let tabs = if open == 1 { "a terminal tab".to_owned() } else { format!("{open} terminal tabs") };
            if open == 0 || self.ask("Quit Myosaic?", &format!("This closes {tabs} and anything still running there."), &["Quit", "Cancel"]) {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn secure_state(&self, _: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for App {
        // Closing the window keeps the music going, as Apple's Music does.
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, window: &NSWindow) -> bool {
            if std::ptr::eq(window, &*self.views().window) { self.hide_main() } else { window.orderOut(None) }
            false
        }

        #[unsafe(method(windowDidEnterFullScreen:))]
        fn did_fill(&self, _: &NSNotification) { self.command("ytm.filling(true)"); }

        #[unsafe(method(windowWillExitFullScreen:))]
        fn will_shrink(&self, _: &NSNotification) { self.command("ytm.filling(false)"); }

        #[unsafe(method(windowDidExitFullScreen:))]
        fn did_shrink(&self, _: &NSNotification) {
            if self.ivars().hide_next.replace(false) { self.views().window.orderOut(None) }
        }
    }

    // Neither the music nor the terminal can be dragged away to nothing.
    unsafe impl NSSplitViewDelegate for App {
        #[unsafe(method(splitView:constrainMinCoordinate:ofSubviewAt:))]
        fn least(&self, _: &NSSplitView, _: f64, _: isize) -> f64 { 220.0 }

        #[unsafe(method(splitView:constrainMaxCoordinate:ofSubviewAt:))]
        fn most(&self, split: &NSSplitView, _: f64, _: isize) -> f64 { length(split) - 160.0 }
    }

    unsafe impl NSMenuDelegate for App {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, _: &NSMenu) {
            let player = self.ivars().player.borrow();
            let parts: Vec<&str> = [player.track.title.as_str(), player.track.artist.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
            let song: String = parts.join(" – ").chars().take(60).collect();
            self.views().song.setTitle(&text(if song.is_empty() { "Nothing playing" } else { &song }));
        }
    }

    unsafe impl WKScriptMessageHandler for App {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            self.receive(message);
        }
    }

    unsafe impl WKNavigationDelegate for App {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, web: &WKWebView, action: &WKNavigationAction, reply: &DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            self.decide_navigation(web, action, reply);
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit(&self, web: &WKWebView, _: Option<&WKNavigation>) {
            if !self.is_main(web) { return }
            self.apply_theme();
            self.push_background();
            self.push_picture();
            self.push_lyrics();
            self.command(&format!("ytm.arrange({}); ytm.filling({})", is_on(LYRICS_CENTERED), self.fills_screen()));
            // On any page but YouTube Music, the window's title is the site you're really on.
            let host = unsafe { web.URL() }.and_then(|u| u.host()).map(|h| h.to_string()).unwrap_or_default();
            let title = if host.is_empty() || host == HOME_HOST { "Myosaic" } else { &host };
            self.views().window.setTitle(&text(title));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, web: &WKWebView, _: Option<&WKNavigation>) {
            if self.is_main(web) { return }
            self.push_background();
            self.push_picture();
            self.push_player();
            self.push_lyrics();
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn did_terminate(&self, web: &WKWebView) {
            if self.is_main(web) { unsafe { web.reload() }; }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail(&self, web: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            // -999: replaced by a newer load. 102: stopped by decide_navigation.
            if !self.is_main(web) || matches!(error.code(), -999 | 102) { return }
            if self.ask("YouTube Music didn’t load", &error.localizedDescription().to_string(), &["Try Again", "Cancel"]) {
                self.go_home();
            }
        }
    }

    unsafe impl WKUIDelegate for App {
        // A page that wants a new window gets this one, if decide_navigation allows the address there.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(&self, web: &WKWebView, _: &WKWebViewConfiguration, action: &WKNavigationAction, _: &WKWindowFeatures) -> Option<Retained<WKWebView>> {
            let request = unsafe { action.request() };
            if self.is_main(web) && request.URL().is_some_and(|u| route(&u, true) == Route::Allow) {
                unsafe { web.loadRequest(&request) };
            }
            None
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn media_capture(&self, _: &WKWebView, _: &WKSecurityOrigin, _: &WKFrameInfo, _: WKMediaCaptureType, reply: &DynBlock<dyn Fn(WKPermissionDecision)>) {
            reply.call((WKPermissionDecision::Deny,));
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn open_panel(&self, _: &WKWebView, parameters: &WKOpenPanelParameters, _: &WKFrameInfo, reply: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>) {
            let panel = NSOpenPanel::openPanel(self.mtm());
            panel.setAllowsMultipleSelection(unsafe { parameters.allowsMultipleSelection() });
            if panel.runModal() == NSModalResponseOK {
                reply.call((Retained::as_ptr(&panel.URLs()).cast_mut(),));
            } else {
                reply.call((std::ptr::null_mut(),));
            }
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(&self, _: &WKWebView, message: &NSString, _: &WKFrameInfo, reply: &DynBlock<dyn Fn(Bool)>) {
            reply.call((Bool::new(self.ask(&message.to_string(), "", &["OK", "Cancel"])),));
        }
    }

    // Menu actions. Their names are used in menu.rs.
    impl App {
        #[unsafe(method(toggle:))]
        fn action_toggle(&self, _: Option<&AnyObject>) { self.command("ytm.toggle()"); }
        #[unsafe(method(next:))]
        fn action_next(&self, _: Option<&AnyObject>) { self.command("ytm.next()"); }
        #[unsafe(method(previous:))]
        fn action_previous(&self, _: Option<&AnyObject>) { self.command("ytm.previous()"); }
        #[unsafe(method(like:))]
        fn action_like(&self, _: Option<&AnyObject>) { self.command("ytm.like()"); }
        #[unsafe(method(goHome:))]
        fn action_home(&self, _: Option<&AnyObject>) { self.go_home(); }
        #[unsafe(method(back:))]
        fn action_back(&self, _: Option<&AnyObject>) { unsafe { self.views().web.goBack() }; }
        #[unsafe(method(forward:))]
        fn action_forward(&self, _: Option<&AnyObject>) { unsafe { self.views().web.goForward() }; }
        #[unsafe(method(reload:))]
        fn action_reload(&self, _: Option<&AnyObject>) { unsafe { self.views().web.reload() }; }
        #[unsafe(method(toggleMain:))]
        fn action_main(&self, _: Option<&AnyObject>) { if self.main_in_view() { self.hide_main() } else { self.show_main() } }
        #[unsafe(method(toggleMini:))]
        fn action_mini(&self, _: Option<&AnyObject>) { self.toggle_mini(); }
        #[unsafe(method(fullLyrics:))]
        fn action_full_lyrics(&self, _: Option<&AnyObject>) { self.full_lyrics(); }
        #[unsafe(method(toggleLyrics:))]
        fn action_lyrics(&self, _: Option<&AnyObject>) {
            let on = !self.ivars().lyrics.borrow().enabled;
            self.set_lyrics(on);
        }
        #[unsafe(method(toggleAds:))]
        fn action_ads(&self, _: Option<&AnyObject>) { self.toggle_ads(); }
        #[unsafe(method(toggleDiscord:))]
        fn action_discord(&self, _: Option<&AnyObject>) {
            turn(IN_DISCORD, !is_on(IN_DISCORD));
            self.show_in_discord();
        }
        #[unsafe(method(toggleTerminal:))]
        fn action_terminal(&self, _: Option<&AnyObject>) { self.toggle_terminal(); }
        #[unsafe(method(moveTerminal:))]
        fn action_move_terminal(&self, _: Option<&AnyObject>) { self.move_terminal(); }
        #[unsafe(method(editBackground:))]
        fn action_background(&self, _: Option<&AnyObject>) { self.edit_background(); }
        #[unsafe(method(pickTheme:))]
        fn action_pick_theme(&self, item: Option<&NSMenuItem>) {
            if let Some(theme) = item.and_then(|i| menu::THEMES.get(usize::try_from(i.tag()).ok()?)) { self.set_theme(theme.0) }
        }
        #[unsafe(method(importTheme:))]
        fn action_import_theme(&self, _: Option<&AnyObject>) { self.import_theme(); }
        #[unsafe(method(signOut:))]
        fn action_sign_out(&self, _: Option<&AnyObject>) { self.sign_out(); }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool { self.validate(item) }
    }
);

pub fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// A script with the default background's picture in front of it, where ui/tone.js looks for it.
fn with_mosaic(script: &str) -> String {
    format!("var MOSAIC = 'data:image/webp;base64,{}';\n{script}", core::base64(MOSAIC))
}

fn rect(width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height))
}

/// How long a split view is, across its divider.
fn length(split: &NSSplitView) -> f64 {
    let size = split.bounds().size;
    if split.isVertical() { size.width } else { size.height }
}

fn route(url: &NSURL, clicked: bool) -> Route {
    let string = |s: Option<Retained<NSString>>| s.map(|s| s.to_string()).unwrap_or_default();
    let port = url.port().map(|p| p.unsignedShortValue());
    core::route(&string(url.scheme()), &string(url.host()), port, url.user().is_some(), &string(url.path()), clicked)
}

fn setting(key: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults().stringForKey(&text(key)).map(|s| s.to_string())
}

fn save(key: &str, value: &str) {
    unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&text(value)), &text(key)) };
}

fn is_on(key: &str) -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&text(key))
}

fn turn(key: &str, on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, &text(key));
}

const BACKGROUND_FILE: &str = "background.json";
const PICTURE_FILE: &str = "background-picture.txt";
const TIMING_FILE: &str = "lyrics-timing.json";

/// The app's own folder, which the sandbox puts inside its container. A probe keeps nothing.
fn folder() -> Option<PathBuf> {
    (!cfg!(feature = "probe")).then(|| PathBuf::from(NSHomeDirectory().to_string()).join("Library/Application Support/YTM Player"))
}

fn store(name: &str, content: &str) {
    let Some(folder) = folder() else { return };
    if let Err(error) = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(name), content)) {
        eprintln!("couldn't save {name}: {error}");
    }
}

fn recall(name: &str) -> Option<String> {
    std::fs::read_to_string(folder()?.join(name)).ok()
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    let this = App::alloc(mtm).set_ivars(Ivars::default());
    let delegate: Retained<App> = unsafe { msg_send![super(this), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.run();
}

impl App {
    fn views(&self) -> &Views {
        self.ivars().views.get().expect("views are made at launch")
    }

    fn is_main(&self, web: &WKWebView) -> bool {
        std::ptr::eq(web, &*self.views().web)
    }

    fn start(&self) {
        let mtm = self.mtm();
        let target: &AnyObject = self;
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&menu::main(mtm, target)));

        let world = unsafe { WKContentWorld::worldWithName(&text("bridge"), mtm) };
        let web = self.music_view(&world);
        let terminal = self.ui_view("terminal");
        let titled = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
        let resizable = titled | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;

        let window = self.window(rect(1200.0, 800.0), resizable, "Myosaic", "main");
        window.setMinSize(NSSize::new(520.0, 400.0));
        let split = NSSplitView::initWithFrame(NSSplitView::alloc(mtm), rect(1200.0, 800.0));
        split.setDividerStyle(NSSplitViewDividerStyle::Thin);
        split.setVertical(is_on(TERMINAL_BESIDE));
        split.setDelegate(Some(ProtocolObject::from_ref(self)));
        // Only what's arranged gets a divider, and the terminal is arranged while it shows.
        split.setArrangesAllSubviews(false);
        split.addArrangedSubview(&web);
        split.addSubview(&terminal);
        terminal.setHidden(true);
        window.setContentView(Some(&split));

        let editor_web = self.ui_view("ui");
        let editor = self.window(rect(400.0, 400.0), titled, "Background", "background");
        editor.setContentView(Some(&editor_web));

        let mini_web = self.ui_view("ui");
        let mini = self.mini_panel(titled, &mini_web);

        let tray = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        if let Some(button) = tray.button(mtm) {
            let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(&text("music.note"), Some(&text("Myosaic")));
            button.setImage(icon.as_deref());
        }
        let tray_menu = NSMenu::new(mtm);
        let song = NSMenuItem::new(mtm);
        tray_menu.addItem(&song);
        menu::tray(mtm, target, &tray_menu);
        tray_menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        tray.setMenu(Some(&tray_menu));

        let views = Views { window, web, split, terminal, mini, mini_web, editor, editor_web, world, song, _tray: tray };
        assert!(self.ivars().views.set(views).is_ok(), "launched once");

        self.load_background();
        *self.ivars().timing.borrow_mut() = recall(TIMING_FILE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let views = self.views();
        let tone = with_mosaic(TONE);
        for (web, page) in [(&views.mini_web, MINI), (&views.editor_web, EDITOR), (&views.terminal, TERMINAL)] {
            let page = page.replace("/*tone.js*/", &tone).replace("/*backdrop.css*/", BACKDROP)
                .replace("/*xterm.css*/", XTERM_CSS).replace("/*xterm.js*/", XTERM).replace("/*addon-fit.js*/", XTERM_FIT);
            unsafe { web.loadHTMLString_baseURL(&text(&page), None) };
        }
        self.set_lyrics(is_on(LYRICS_ON));
        self.show_main();
        // Loads the first page once the rules are in place.
        self.set_ad_rules(|app| {
            #[cfg(not(feature = "probe"))]
            app.go_home();
            #[cfg(feature = "probe")]
            app.probe_start();
        });
    }

    fn window(&self, frame: NSRect, style: NSWindowStyleMask, title: &str, name: &str) -> Retained<NSWindow> {
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.mtm()), frame, style, NSBackingStoreType::Buffered, false)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&text(title));
        window.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window.center();
        window.setFrameAutosaveName(&text(name));
        window
    }

    fn mini_panel(&self, titled: NSWindowStyleMask, content: &WKWebView) -> Retained<NSPanel> {
        let style = titled | NSWindowStyleMask::FullSizeContentView | NSWindowStyleMask::NonactivatingPanel;
        let size = rect(400.0, 132.0);
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(self.mtm()), size, style, NSBackingStoreType::Buffered, false);
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setTitle(&text("Mini Player"));
        panel.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        panel.setTitlebarAppearsTransparent(true);
        for button in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            if let Some(button) = panel.standardWindowButton(button) {
                button.setHidden(true);
            }
        }
        panel.setLevel(NSFloatingWindowLevel);
        panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);
        panel.setHidesOnDeactivate(false);
        panel.setContentView(Some(content));
        panel.setContentSize(size.size);
        if let Some(screen) = NSScreen::mainScreen(self.mtm()) {
            let area = screen.visibleFrame();
            panel.setFrameOrigin(NSPoint::new(area.origin.x + area.size.width - size.size.width - 20.0, area.origin.y + 20.0));
        }
        panel.setFrameAutosaveName(&text("mini"));
        panel
    }

    fn music_view(&self, world: &WKContentWorld) -> Retained<WKWebView> {
        let mtm = self.mtm();
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            #[cfg(feature = "probe")]
            self.probe_configure(&config);
            config.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None);
            config.preferences().setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None);
            // Without Safari's version in the user agent, YouTube Music says the browser is unsupported.
            let safari = NSBundle::bundleWithPath(&text("/Applications/Safari.app"))
                .and_then(|b| b.objectForInfoDictionaryKey(&text("CFBundleShortVersionString")))
                .and_then(|v| v.downcast::<NSString>().ok())
                .map_or_else(|| "26.0".to_owned(), |v| v.to_string());
            config.setApplicationNameForUserAgent(Some(&text(&format!("Version/{safari} Safari/605.1.15"))));

            let controller = config.userContentController();
            self.add_scripts(&controller, world);
            controller.addScriptMessageHandler_contentWorld_name(ProtocolObject::from_ref(self), world, &text("player"));

            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect(1200.0, 800.0), &config);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            web.setAllowsBackForwardNavigationGestures(true);
            web.setUnderPageBackgroundColor(Some(&NSColor::blackColor()));
            web
        }
    }

    /// bridge.js in its own world, and adfree.js in the page's unless ads are allowed.
    fn add_scripts(&self, controller: &WKUserContentController, world: &WKContentWorld) {
        let mtm = self.mtm();
        let add = |source: &str, world: &WKContentWorld| unsafe {
            controller.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm), &text(source), WKUserScriptInjectionTime::AtDocumentStart, true, world));
        };
        add(&with_mosaic(BRIDGE), world);
        let page = unsafe { WKContentWorld::pageWorld(mtm) };
        if !is_on(ADS_ALLOWED) { add(AD_FREE, &page) }
    }

    /// Put the ad servers' block list on the music page, or take it off, then carry on.
    fn set_ad_rules(&self, then: impl Fn(&Self) + 'static) {
        let controller = unsafe { self.views().web.configuration().userContentController() };
        unsafe { controller.removeAllContentRuleLists() };
        if is_on(ADS_ALLOWED) || is_on("probeNoRules") { return then(self) }
        let store = unsafe { WKContentRuleListStore::defaultStore(self.mtm()) };
        let Some(store) = store else { return then(self) };
        let app = objc2::Message::retain(self);
        let done = RcBlock::new(move |rules: *mut WKContentRuleList, error: *mut NSError| {
            // SAFETY: each is null or valid for the length of this call.
            match unsafe { (rules.as_ref(), error.as_ref()) } {
                (Some(rules), _) => unsafe { controller.addContentRuleList(rules) },
                (None, error) => eprintln!("no ad rules: {error:?}"),
            }
            then(&app);
        });
        unsafe { store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&text("ads")), Some(&text(AD_RULES)), Some(&done)) };
    }

    fn toggle_ads(&self) {
        turn(ADS_ALLOWED, !is_on(ADS_ALLOWED));
        let views = self.views();
        let controller = unsafe { views.web.configuration().userContentController() };
        unsafe { controller.removeAllUserScripts() };
        self.add_scripts(&controller, &views.world);
        self.set_ad_rules(|app| { unsafe { app.views().web.reload() }; });
    }

    /// A view for one of the app's own pages, in ui/. It keeps nothing on disk. Its messages come in
    /// on `channel`; only the terminal's page has the one that reaches a shell.
    fn ui_view(&self, channel: &str) -> Retained<WKWebView> {
        let mtm = self.mtm();
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            config.userContentController().addScriptMessageHandler_name(ProtocolObject::from_ref(self), &text(channel));
            config.preferences().setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None);
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect(360.0, 112.0), &config);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            web.setUnderPageBackgroundColor(Some(&NSColor::blackColor()));
            web
        }
    }

    fn decide_navigation(&self, web: &WKWebView, action: &WKNavigationAction, reply: &DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
        let answer = |allow: bool| {
            reply.call((if allow { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        };
        let Some(url) = (unsafe { action.request().URL() }) else { return answer(false) };
        let blank = url.absoluteString().is_some_and(|s| s.to_string() == "about:blank");
        if !self.is_main(web) {
            return answer(blank);
        }
        if unsafe { action.shouldPerformDownload() } {
            return answer(false);
        }
        let frame = unsafe { action.targetFrame() };
        if blank || frame.as_ref().is_some_and(|f| unsafe { !f.isMainFrame() }) {
            return answer(true);
        }
        let clicked = frame.is_none() || unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
        match route(&url, clicked) {
            Route::Allow => answer(true),
            Route::Browser => {
                answer(false);
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
            Route::Block => {
                answer(false);
                let host = url.host().map_or_else(|| "an address that isn’t a website".to_owned(), |h| h.to_string());
                self.ask("Blocked a page outside YouTube Music",
                    &format!("The page tried to go to {host}. This window only opens YouTube Music and Google sign-in."), &["OK"]);
            }
        }
    }

    /// Whether the first button was pressed.
    fn ask(&self, title: &str, detail: &str, buttons: &[&str]) -> bool {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&text(title));
        alert.setInformativeText(&text(detail));
        for button in buttons {
            alert.addButtonWithTitle(&text(button));
        }
        alert.runModal() == NSAlertFirstButtonReturn
    }

    /// Run one of bridge.js's functions, in the world only the app and bridge.js share.
    pub fn command(&self, script: &str) {
        let views = self.views();
        unsafe {
            views.web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(&text(script), None, &views.world, None);
        }
    }

    fn receive(&self, message: &WKScriptMessage) {
        let Some(body) = (unsafe { message.body() }).downcast::<NSString>().ok().map(|b| b.to_string()) else { return };
        match unsafe { message.name() }.to_string().as_str() {
            "ui" => return self.receive_ui(&body),
            "terminal" => return self.receive_terminal(&body),
            _ => {}
        }
        let (frame, origin) = unsafe { (message.frameInfo(), message.frameInfo().securityOrigin()) };
        let from_music = unsafe { frame.isMainFrame() && origin.protocol().to_string() == "https" && origin.host().to_string() == HOME_HOST };
        if !from_music { return }
        if body == r#"{"cmd":"editBackground"}"# { return self.edit_background() }
        if body == r#"{"cmd":"terminal"}"# { return self.toggle_terminal() }
        #[cfg(feature = "probe")]
        if body == r#"{"cmd":"wrongBar"}"# { std::process::exit(3) }
        if body == r#"{"cmd":"lyricsCentered"}"# { return turn(LYRICS_CENTERED, true) }
        if body == r#"{"cmd":"lyricsBeside"}"# { return turn(LYRICS_CENTERED, false) }
        if body == r#"{"cmd":"fullscreenOn"}"# { return self.fill_screen(true) }
        if body == r#"{"cmd":"fullscreenOff"}"# { return self.fill_screen(false) }
        if body == r#"{"cmd":"lyricsEarlier"}"# { return self.nudge_lyrics(-0.5) }
        if body == r#"{"cmd":"lyricsLater"}"# { return self.nudge_lyrics(0.5) }
        if body == r#"{"cmd":"lyricsOn"}"# { return self.set_lyrics(true) }
        let Some(player) = Player::parse(&body) else { return };
        *self.ivars().player.borrow_mut() = player;
        self.push_player();
        self.look_for_lyrics();
        self.show_in_discord();
        #[cfg(feature = "probe")]
        self.probe_tick();
    }

    fn receive_ui(&self, body: &str) {
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        match message["cmd"].as_str().unwrap_or("") {
            name @ ("toggle" | "next" | "previous" | "like") => self.command(&format!("ytm.{name}()")),
            "seek" => {
                let time = message["time"].as_f64().unwrap_or(0.0).max(0.0);
                self.command(&format!("ytm.seek({time})"));
            }
            "open" => self.show_main(),
            "hide" => self.views().mini.orderOut(None),
            "background" => {
                #[cfg(feature = "probe")]
                println!("--- the editor changed the background: {}", message["settings"]);
                self.set_background(&message["settings"]);
                store(BACKGROUND_FILE, &self.ivars().background.borrow().to_string());
            }
            "picture" => {
                let data = message["data"].as_str().unwrap_or("");
                if self.set_picture(data) { store(PICTURE_FILE, data) }
            }
            "drag" => {
                if let Some(event) = NSApplication::sharedApplication(self.mtm()).currentEvent() {
                    self.views().mini.performWindowDragWithEvent(&event);
                }
            }
            _ => {}
        }
    }

    fn push(&self, function: &str, value: &Value) {
        let script = text(&format!("window.{function}?.({value})"));
        let views = self.views();
        for web in [&views.mini_web, &views.editor_web, &views.terminal] {
            unsafe { web.evaluateJavaScript_completionHandler(&script, None) };
        }
    }

    /// The background goes to the app's own windows and to the music page.
    fn push_background(&self) {
        let value = self.ivars().background.borrow().clone();
        self.push("background", &value);
        self.command(&format!("ytm.background({value})"));
    }

    /// Whether it was a picture.
    pub fn set_picture(&self, data: &str) -> bool {
        if core::picture(data).is_none() { return false }
        *self.ivars().picture.borrow_mut() = data.to_owned();
        self.push_picture();
        true
    }

    fn push_picture(&self) {
        let value = json!(*self.ivars().picture.borrow());
        self.push("picture", &value);
        self.command(&format!("ytm.picture({value})"));
    }

    fn load_background(&self) {
        let saved = recall(BACKGROUND_FILE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        *self.ivars().background.borrow_mut() = core::background(&saved);
        *self.ivars().picture.borrow_mut() = recall(PICTURE_FILE).filter(|p| core::picture(p).is_some()).unwrap_or_default();
    }

    pub fn set_background(&self, settings: &Value) {
        *self.ivars().background.borrow_mut() = core::background(settings);
        self.push_background();
    }

    fn edit_background(&self) {
        self.views().editor.makeKeyAndOrderFront(None);
    }

    fn push_player(&self) {
        let p = self.ivars().player.borrow().clone();
        self.push("player", &json!({
            "title": p.track.title, "artist": p.track.artist, "artwork": p.track.artwork, "duration": p.track.duration,
            "time": p.time, "playing": p.playing, "liked": p.liked, "ad": p.ad,
        }));
    }

    fn push_lyrics(&self) {
        let value = {
            let state = self.ivars().lyrics.borrow();
            let lines: Vec<Value> = state.found.synced.iter().map(|l| json!([(l.time + state.shift).max(0.0), l.text])).collect();
            json!({ "status": state.status, "lines": lines, "plain": state.found.plain, "shift": state.shift, "karaoke": state.karaoke })
        };
        self.push("lyrics", &value);
        self.command(&format!("ytm.lyrics({value})"));
    }

    pub fn set_lyrics(&self, on: bool) {
        turn(LYRICS_ON, on);
        *self.ivars().lyrics.borrow_mut() =
            LyricsState { enabled: on, status: if on { "waiting" } else { "off" }, ..Default::default() };
        self.push_lyrics();
    }

    #[cfg(feature = "probe")]
    pub fn probe_discord(&self) { turn(IN_DISCORD, true); }

    /// Called on every report from the page, and when it's turned on or off.
    fn show_in_discord(&self) {
        let (on, mut discord) = (is_on(IN_DISCORD), self.ivars().discord.borrow_mut());
        if !on && discord.is_none() { return }
        discord.get_or_insert_with(Discord::start).show(on.then(|| self.ivars().player.borrow()).as_deref());
    }

    /// Called on every report from the page, at least once a second.
    fn look_for_lyrics(&self) {
        let (track, ad) = {
            let player = self.ivars().player.borrow();
            (player.track.clone(), player.ad)
        };
        let karaoke = core::is_karaoke(&track);
        if !ad && karaoke != self.ivars().lyrics.borrow().karaoke {
            {
                let mut state = self.ivars().lyrics.borrow_mut();
                state.karaoke = karaoke;
                state.asked = None;
                state.found = Lyrics::default();
                if state.enabled { state.status = "waiting" }
            }
            self.push_lyrics();
        }
        if karaoke { return }
        {
            let mut state = self.ivars().lyrics.borrow_mut();
            if !state.enabled || ad || track.title.is_empty() || track.duration <= 0.0 { return }
            if !state.seen.as_ref().is_some_and(|(seen, _)| same_song(seen, &track)) {
                state.seen = Some((track, Instant::now()));
                return;
            }
            let settled = state.seen.as_ref().is_some_and(|(_, since)| since.elapsed() > Duration::from_millis(900));
            if !settled || state.asked.as_ref().is_some_and(|asked| same_song(asked, &track)) { return }
            state.asked = Some(track.clone());
            state.status = "loading";
            state.found = Lyrics::default();
            state.shift = 0.0;
        }
        self.push_lyrics();
        let mut addresses = core::lyrics_urls(&track);
        addresses.reverse();
        self.fetch_lyrics(track, addresses, None);
    }

    /// Tries the addresses from the last one back, and settles for the best answer.
    fn fetch_lyrics(&self, track: core::Track, mut addresses: Vec<String>, best: Option<core::Match>) {
        let session = self.ivars().session.get_or_init(|| {
            let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
            config.setTimeoutIntervalForRequest(15.0);
            let agent = NSDictionary::from_slices(&[&*text("User-Agent")], &[&*text("lyrics-client/1.0")]);
            // SAFETY: a dictionary of strings, as the property wants. The main queue brings answers back to this thread.
            unsafe {
                config.setHTTPAdditionalHeaders(Some(agent.cast_unchecked()));
                NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&config, None, Some(&NSOperationQueue::mainQueue()))
            }
        });
        let Some(address) = addresses.pop() else { return self.lyrics_found(&track, best) };
        let Some(url) = NSURL::URLWithString(&text(&address)) else { return };
        let app = objc2::Message::retain(self);
        let done = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, _: *mut NSError| {
            // SAFETY: each is null or valid for the length of this call.
            let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
            let ok = response.and_then(|r| r.downcast_ref::<NSHTTPURLResponse>()).is_some_and(|r| r.statusCode() == 200);
            let found = data.filter(|_| ok).and_then(|d| core::pick_lyrics(&d.to_vec(), &track));
            let best = match (best.clone(), found) {
                (Some(a), Some(b)) => Some(a.or_better(b)),
                (a, b) => a.or(b),
            };
            // One search at a time, and no more than it takes.
            let left = if best.as_ref().is_some_and(core::Match::sure) { vec![] } else { addresses.clone() };
            app.fetch_lyrics(track.clone(), left, best);
        });
        unsafe { session.dataTaskWithURL_completionHandler(&url, &done) }.resume();
    }

    fn lyrics_found(&self, track: &core::Track, best: Option<core::Match>) {
        {
            let mut state = self.ivars().lyrics.borrow_mut();
            if !state.asked.as_ref().is_some_and(|asked| same_song(asked, track)) { return }
            state.status = match &best {
                None => "failed",
                Some(found) if found.lyrics.is_empty() => "missing",
                Some(_) => "ready",
            };
            state.found = best.unwrap_or_default().lyrics;
            state.shift = self.ivars().timing.borrow()[song_key(track)].as_f64().unwrap_or(0.0);
        }
        self.push_lyrics();
    }

    /// Show this song's lyrics earlier or later, now and the next time it plays.
    fn nudge_lyrics(&self, by: f64) {
        {
            let mut state = self.ivars().lyrics.borrow_mut();
            let Some(track) = state.asked.clone().filter(|_| !state.found.synced.is_empty()) else { return };
            state.shift = (state.shift + by).clamp(-60.0, 60.0);
            let mut timing = self.ivars().timing.borrow_mut();
            if !timing.is_object() { *timing = json!({}) }
            timing[song_key(&track)] = json!(state.shift);
            store(TIMING_FILE, &timing.to_string());
        }
        self.push_lyrics();
    }

    fn go_home(&self) {
        self.load(HOME);
    }

    pub fn load(&self, address: &str) {
        let url = NSURL::URLWithString(&text(address)).expect("a valid address");
        unsafe { self.views().web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }

    /// The main window and the mini player take turns.
    pub fn show_main(&self) {
        self.ivars().hide_next.set(false);
        self.views().mini.orderOut(None);
        self.views().window.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(self.mtm()).activate();
    }

    pub fn toggle_mini(&self) {
        let mini = &self.views().mini;
        if mini.isVisible() { return self.show_main() }
        mini.orderFrontRegardless();
        self.hide_main();
    }

    /// The music goes on, and so does whatever runs in the terminal.
    fn hide_main(&self) {
        if self.fills_screen() {
            self.ivars().hide_next.set(true);
            self.fill_screen(false);
        } else {
            self.views().window.orderOut(None);
        }
    }

    /// Whether any of the main window can be seen, rather than being hidden, in the Dock or behind others.
    fn main_in_view(&self) -> bool {
        let window = &self.views().window;
        window.isVisible() && window.occlusionState().contains(NSWindowOcclusionState::Visible)
    }

    fn fills_screen(&self) -> bool {
        self.views().window.styleMask().contains(NSWindowStyleMask::FullScreen)
    }

    pub fn fill_screen(&self, on: bool) {
        if on != self.fills_screen() { self.views().window.toggleFullScreen(None) }
    }

    /// Switches the lyrics over the whole window, or brings the window forward with them open.
    fn full_lyrics(&self) {
        let in_front = self.views().window.isKeyWindow();
        self.show_main();
        self.command(if in_front { "ytm.fullLyrics()" } else { "ytm.fullLyrics(true)" });
    }

    /// Call one of ui/terminal.html's functions.
    pub fn terminal(&self, function: &str, value: &Value) {
        unsafe { self.views().terminal.evaluateJavaScript_completionHandler(&text(&format!("{function}({value})")), None) };
    }

    fn toggle_terminal(&self) {
        let views = self.views();
        self.show_terminal(views.terminal.isHidden() || !views.window.isVisible());
    }

    /// Hiding it leaves its shells running.
    pub fn show_terminal(&self, show: bool) {
        let Views { window, web, split, terminal, .. } = self.views();
        let was_hidden = terminal.isHidden();
        terminal.setHidden(!show);
        if show && was_hidden { split.addArrangedSubview(terminal) }
        if !show { split.removeArrangedSubview(terminal) }
        split.adjustSubviews();
        if !show {
            window.makeFirstResponder(Some(web));
            return;
        }
        if was_hidden { split.setPosition_ofDividerAtIndex(length(split) * 0.55, 0); }
        self.show_main();
        window.makeFirstResponder(Some(terminal));
        self.terminal("shown", &json!([]));
    }

    /// Between the bottom of the window and its right side.
    pub fn move_terminal(&self) {
        let split = &self.views().split;
        split.setVertical(!split.isVertical());
        turn(TERMINAL_BESIDE, split.isVertical());
        split.adjustSubviews();
        if self.views().terminal.isHidden() { return self.show_terminal(true) }
        split.setPosition_ofDividerAtIndex(length(split) * 0.55, 0);
    }

    pub fn set_theme(&self, name: &str) {
        save(THEME, name);
        self.apply_theme();
    }

    fn apply_theme(&self) {
        let glass = |more: &str| format!("{GLASS}{more}");
        let css = match setting(THEME).as_deref() {
            Some("default") => String::new(),
            Some("black") => BLACK.to_owned(),
            Some("custom") => setting(CUSTOM_CSS).unwrap_or_default(),
            Some("vinyl") => glass(include_str!("../ui/themes/vinyl.css")),
            Some("ember") => glass(include_str!("../ui/themes/ember.css")),
            Some("float") => glass(include_str!("../ui/themes/float.css")),
            Some("mono") => glass(include_str!("../ui/themes/mono.css")),
            Some("vivid") => glass(include_str!("../ui/themes/vivid.css")),
            Some("soft") => glass(include_str!("../ui/themes/soft.css")),
            _ => GLASS.to_owned(),
        };
        self.command(&format!("ytm.style('app-lyrics-style', {})", json!(LYRICS)));
        self.command(&format!("ytm.style('app-theme', {})", json!(css)));
    }

    fn import_theme(&self) {
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setMessage(Some(&text("Choose a CSS file. It can restyle the page and load images, so only use one you trust.")));
        if panel.runModal() != NSModalResponseOK { return }
        let Some(path) = panel.URL().and_then(|u| u.path()).map(|p| p.to_string()) else { return };
        let css = std::fs::read_to_string(&path).ok().filter(|_| path.to_lowercase().ends_with(".css"));
        let Some(css) = css else {
            self.ask("That isn’t a CSS file", "Pick a text file whose name ends in .css.", &["OK"]);
            return;
        };
        save(CUSTOM_CSS, &css);
        self.set_theme("custom");
    }

    fn sign_out(&self) {
        let detail = "This deletes the Google sign-in, cookies and cache kept by this app. Your playlists and account aren’t affected.";
        if !self.ask("Sign out and erase all data?", detail, &["Sign Out and Erase", "Cancel"]) { return }
        let app = objc2::Message::retain(self);
        let done = RcBlock::new(move || app.go_home());
        unsafe {
            let store = self.views().web.configuration().websiteDataStore();
            store.removeDataOfTypes_modifiedSince_completionHandler(
                &WKWebsiteDataStore::allWebsiteDataTypes(self.mtm()), &NSDate::distantPast(), &done);
        }
    }

    fn validate(&self, item: &NSMenuItem) -> bool {
        let views = self.views();
        let player = self.ivars().player.borrow();
        let Some(action) = item.action() else { return true };
        let is = |s: Sel| action == s;
        let tick = |on: bool| item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        let theme = setting(THEME).unwrap_or_else(|| "glass".into());
        let has_track = !player.track.title.is_empty();
        if is(sel!(toggle:)) || is(sel!(next:)) || is(sel!(previous:)) { return has_track }
        if is(sel!(like:)) { tick(player.liked); return has_track }
        if is(sel!(back:)) { return unsafe { views.web.canGoBack() } }
        if is(sel!(forward:)) { return unsafe { views.web.canGoForward() } }
        if is(sel!(toggleMini:)) { tick(views.mini.isVisible()) }
        if is(sel!(toggleMain:)) { item.setTitle(&text(if self.main_in_view() { "Hide YouTube Music" } else { "Show YouTube Music" })) }
        if is(sel!(toggleAds:)) { tick(!is_on(ADS_ALLOWED)) }
        if is(sel!(toggleDiscord:)) { tick(is_on(IN_DISCORD)) }
        if is(sel!(toggleTerminal:)) { tick(!views.terminal.isHidden()) }
        if is(sel!(toggleLyrics:)) { tick(self.ivars().lyrics.borrow().enabled) }
        if is(sel!(pickTheme:)) && let Some((name, _)) = usize::try_from(item.tag()).ok().and_then(|i| menu::THEMES.get(i)) {
            tick(theme == *name);
            return *name != "custom" || setting(CUSTOM_CSS).is_some();
        }
        true
    }
}

fn song_key(track: &core::Track) -> String {
    format!("{} – {}", track.artist, track.title)
}

/// Artwork loads late and lengths wobble by fractions, so neither makes it a different song.
fn same_song(a: &core::Track, b: &core::Track) -> bool {
    a.title == b.title && a.artist == b.artist && (a.duration - b.duration).abs() < 2.0
}

#[cfg(feature = "probe")]
impl App {
    pub fn probe_views(&self) -> [(&'static str, &WKWebView); 4] {
        let v = self.views();
        [("main", &v.web), ("mini", &v.mini_web), ("terminal", &v.terminal), ("background", &v.editor_web)]
    }

    pub fn probe_show_windows(&self) {
        let views = self.views();
        // YouTube Music leaves icons and the player bar undrawn in a covered window, so stay in front,
        // and apart from another probe running beside this one.
        let apart = f64::from(std::process::id() % 4) * 80.0;
        views.window.setLevel(NSFloatingWindowLevel);
        views.window.setFrameOrigin(NSPoint::new(40.0 + apart, 40.0 + apart));
        views.mini.orderFront(None);
        views.editor.setLevel(NSFloatingWindowLevel);
        views.editor.orderFront(None);
    }

    /// A window on top of the others can't go full screen.
    pub fn probe_unpin(&self) {
        self.views().mini.orderOut(None);
        self.views().window.setLevel(NSNormalWindowLevel);
    }

    pub fn probe_swap(&self, when: &str) {
        let views = self.views();
        let menu = NSApplication::sharedApplication(self.mtm()).mainMenu().expect("it has a menu");
        let window_menu = menu.itemAtIndex(4).and_then(|i| i.submenu()).expect("Window is the fifth menu");
        window_menu.update();
        println!("--- {when}: main {} (full screen {}), mini {}, menu says {:?}",
            views.window.isVisible(), self.fills_screen(), views.mini.isVisible(), window_menu.itemAtIndex(0).map(|i| i.title().to_string()));
    }

    pub fn probe_hide(&self, hide: bool) {
        if hide { self.views().window.orderOut(None) } else { self.show_main() }
    }

    pub fn probe_state(&self) -> (Player, &'static str, usize) {
        let lyrics = self.ivars().lyrics.borrow();
        (self.ivars().player.borrow().clone(), lyrics.status, lyrics.found.synced.len())
    }
}
