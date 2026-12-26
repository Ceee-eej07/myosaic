use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

const CMD: NSEventModifierFlags = NSEventModifierFlags::Command;
const RIGHT: &str = "\u{F703}";
const LEFT: &str = "\u{F702}";

/// The themes: what the setting says, and what the menu does. A menu item's tag is its place here.
pub const THEMES: &[(&str, &str)] = &[
    ("glass", "Glass"), ("vinyl", "Vinyl"), ("ember", "Ember"), ("float", "Float"), ("mono", "Mono"), ("vivid", "Vivid"), ("soft", "Soft"),
    ("black", "Black"), ("default", "YouTube’s Own Look"), ("custom", "Custom"),
];

fn item(mtm: MainThreadMarker, target: Option<&AnyObject>, title: &str, action: Sel, key: &str, keys: NSEventModifierFlags) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm), &NSString::from_str(title), Some(action), &NSString::from_str(key))
    };
    item.setKeyEquivalentModifierMask(keys);
    unsafe { item.setTarget(target) };
    item
}

/// The tray menu's items, after the line that names the song.
pub fn tray(mtm: MainThreadMarker, app: &AnyObject, menu: &NSMenu) {
    let add = |title: &str, action: Sel| menu.addItem(&item(mtm, Some(app), title, action, "", CMD));
    let line = || menu.addItem(&NSMenuItem::separatorItem(mtm));
    line();
    add("Play/Pause", sel!(toggle:));
    add("Next", sel!(next:));
    add("Previous", sel!(previous:));
    add("Like", sel!(like:));
    line();
    add("Show YouTube Music", sel!(toggleMain:));
    add("Mini Player", sel!(toggleMini:));
    add("Full-Screen Lyrics", sel!(fullLyrics:));
    line();
    menu.addItem(&item(mtm, None, "Quit Myosaic", sel!(terminate:), "", CMD));
}

pub fn main(mtm: MainThreadMarker, app: &AnyObject) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let section = |title: &str| {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&menu));
        bar.addItem(&holder);
        menu
    };
    // `ours` go to the app; `system` ones to whatever has the focus, such as a text field.
    let ours = |menu: &NSMenu, title: &str, action: Sel, key: &str, keys| menu.addItem(&item(mtm, Some(app), title, action, key, keys));
    let system = |menu: &NSMenu, title: &str, action: Sel, key: &str| menu.addItem(&item(mtm, None, title, action, key, CMD));
    let line = |menu: &NSMenu| menu.addItem(&NSMenuItem::separatorItem(mtm));
    let alt = CMD | NSEventModifierFlags::Option;
    let shift = CMD | NSEventModifierFlags::Shift;

    let m = section("Myosaic");
    system(&m, "About Myosaic", sel!(orderFrontStandardAboutPanel:), "");
    line(&m);
    ours(&m, "Sign Out and Erase Data…", sel!(signOut:), "", CMD);
    line(&m);
    system(&m, "Hide Myosaic", sel!(hide:), "h");
    system(&m, "Quit Myosaic", sel!(terminate:), "q");

    let m = section("Edit");
    system(&m, "Undo", sel!(undo:), "z");
    m.addItem(&item(mtm, None, "Redo", sel!(redo:), "z", shift));
    line(&m);
    system(&m, "Cut", sel!(cut:), "x");
    system(&m, "Copy", sel!(copy:), "c");
    system(&m, "Paste", sel!(paste:), "v");
    system(&m, "Select All", sel!(selectAll:), "a");

    let m = section("Playback");
    ours(&m, "Play/Pause", sel!(toggle:), "p", alt);
    ours(&m, "Next", sel!(next:), RIGHT, alt);
    ours(&m, "Previous", sel!(previous:), LEFT, alt);
    ours(&m, "Like", sel!(like:), "l", alt);
    line(&m);
    ours(&m, "Block Ads", sel!(toggleAds:), "", CMD);
    ours(&m, "Show Song in Discord", sel!(toggleDiscord:), "", CMD);

    let m = section("View");
    ours(&m, "Home", sel!(goHome:), "h", shift);
    ours(&m, "Back", sel!(back:), "[", CMD);
    ours(&m, "Forward", sel!(forward:), "]", CMD);
    ours(&m, "Reload", sel!(reload:), "r", CMD);
    line(&m);
    ours(&m, "Mini Player", sel!(toggleMini:), "m", shift);
    ours(&m, "Full-Screen Lyrics", sel!(fullLyrics:), "l", CMD);
    ours(&m, "Synced Lyrics from lrclib.net", sel!(toggleLyrics:), "", CMD);
    line(&m);
    ours(&m, "Terminal", sel!(toggleTerminal:), "t", CMD);
    ours(&m, "Move Terminal to Side or Bottom", sel!(moveTerminal:), "t", shift);
    line(&m);
    ours(&m, "Background…", sel!(editBackground:), "b", CMD);
    line(&m);
    let themes = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Theme"));
    for (tag, (name, title)) in (0..).zip(THEMES) {
        if *name == "black" || *name == "custom" { line(&themes) }
        let pick = item(mtm, Some(app), title, sel!(pickTheme:), "", CMD);
        pick.setTag(tag);
        themes.addItem(&pick);
    }
    ours(&themes, "Import Custom Theme…", sel!(importTheme:), "", CMD);
    let holder = item(mtm, None, "Theme", sel!(submenuAction:), "", CMD);
    holder.setSubmenu(Some(&themes));
    m.addItem(&holder);

    let m = section("Window");
    ours(&m, "Show YouTube Music", sel!(toggleMain:), "0", CMD);
    system(&m, "Minimize", sel!(performMiniaturize:), "m");
    system(&m, "Close", sel!(performClose:), "w");
    bar
}
