# Myosaic

A small YouTube Music app for macOS, written in Rust. Google's own web player does the sign-in and the audio, inside a sandboxed window. The app adds its own look, a background you can change, a mini player, a menu bar item, synced lyrics and a terminal.

Myosaic is unofficial and has no connection to Google or YouTube. It blocks ads by default, which YouTube's terms don't allow, so use it at your own risk. You can turn that off in **Playback > Block Ads**.

## Install

### macOS

It needs macOS 14 or later, on an Apple silicon or Intel Mac. It has only been tested on Apple silicon.

**With the disk image**

1. Download `Myosaic-<version>.dmg` from the [latest release](https://github.com/Ceee-eej07/myosaic/releases/latest), open it, and drag Myosaic to Applications.
2. The app isn't notarized, which means Apple hasn't checked it, so macOS blocks it at first. If you trust this repository, allow it by running this in Terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Myosaic.app
   ```

3. Open Myosaic.

GitHub builds the disk image from the code here, with [this workflow](.github/workflows/release.yml).

**From the code**

Nothing is blocked this way, because your own Mac builds it. It takes a few minutes the first time.

1. Install Apple's Command Line Tools with `xcode-select --install`, if you don't have them, and [Rust](https://rustup.rs) 1.88 or later.
2. Get the code, build it and open it:

   ```sh
   git clone https://github.com/Ceee-eej07/myosaic.git
   cd myosaic
   ./build.sh install
   open /Applications/Myosaic.app
   ```

**After that**

- **Sign in** with your Google account, or play without one.
- **Synced lyrics** are off at first. Open the **Lyrics** tab while a song plays to turn them on.
- **To update,** quit the app, then install the new disk image the same way, or run `git pull && ./build.sh install`.
- **To remove it,** choose **Myosaic › Sign Out and Erase Data**, quit, and move the app to the Trash.

### Windows

Myosaic doesn't run on Windows. Its windows, web view and sandbox are macOS's own, so the build stops with an error there, and WSL doesn't help.

What works on Windows today is YouTube Music's own web app, without Myosaic's lyrics, themes, terminal or ad blocking:

1. Open [music.youtube.com](https://music.youtube.com) in Edge or Chrome.
2. In Edge, choose **⋯ › More tools › Apps › Install this site as an app**. In Chrome, choose **⋮ › Cast, save, and share › Install page as app**.

## Shortcuts

| Shortcut | Does |
| --- | --- |
| ⌥⌘P, ⌥⌘→, ⌥⌘←, ⌥⌘L | Play/pause, next, previous, like |
| ⇧⌘M | Mini player with the current lyric line instead of the main window |
| F | Full screen with lyrics (F or Esc leaves) |
| ⌘L | Lyrics over the whole window |
| ⌘T | Terminal (⇧⌘T moves it to the side or the bottom) |
| ⌘B | Change the background |
| ⌘0 | Show or hide the main window |

Closing the window keeps the music playing. Quit with ⌘Q.

## Look and background

Pick a theme in **View › Theme**:

| Theme | Looks like |
| --- | --- |
| Glass | The background shows through everything. The other themes down to Soft build on it. |
| Vinyl | In full-screen lyrics, the cover is a record that turns while the song plays |
| Ember | A sharp picture behind compact lyrics, with the current line in the cover's colour |
| Float | A floating player bar and very large lyrics |
| Mono | Greys only, apart from the covers in the page |
| Vivid | Stronger colours from the cover |
| Soft | Large rounded shapes, with buttons in the cover's colour |
| Black, YouTube's Own Look, Custom | A plain black page, no changes, or your own CSS file |

The Glass theme restyles YouTube Music's own pages. Its background is the album cover, a colour or gradient, or a picture of yours (**View › Background…**, ⌘B, or the picture button beside the search box). Pictures stay on this Mac.

Text, icons and buttons follow the background. `ui/tone.js` measures how bright it is, picks light or dark text, and tones down the parts of a picture that are too bright or dark for it, so all text has at least 4.5:1 contrast.

## What it can and can't do

- **Your sign-in:** you type your password on Google's page. The app's code never reads cookies. WebKit keeps them in this app's own container, as Safari does, not in the Keychain. **Myosaic › Sign Out and Erase Data** deletes them.
- **Your files:** the App Sandbox (`macos/app.entitlements`) allows outgoing network connections, files you pick in a dialog, and the terminal helper's socket. Nothing else.
- **The terminal:** a shell can't work in the sandbox, so a small helper (`src/bin/myosaic-shell.rs`) runs it outside, with your full access, like any terminal. It opens no network port and quits when no tab is open. Only the app's own terminal page can type into it. YouTube's page can ask to show the panel, not type.
- **Sites:** the main window opens only YouTube Music and Google sign-in (`route` in `src/core.rs`). Links go to your browser. On any other page than YouTube Music, the window's title shows the site.
- **Ads:** blocked, unless you turn off **Playback > Block Ads**. `ui/adfree.js` takes them out of the data YouTube gives its player, and `src/adblock.json` blocks the ad servers. YouTube's terms don't allow this, and it may stop working when YouTube changes its player.
- **Lyrics over the window:** the music video, or the cover when there is none, is the background. **Center lyrics** and **Album photo** switch between the two layouts. The player bar turns solid under the pointer.
- **Karaoke:** when the title or channel says it's a karaoke or minus-one version, F and ⌘L show its video as it is, without synced lyrics, because the words are already in it. The app can't take the vocals out of a normal song.
- **Other servers:** only lrclib.net, and only if you turn on synced lyrics. It gets the title and artist of each song. If the timing is off, the full-screen lyrics have **Earlier** and **Later** buttons, remembered per song.
- **No** updater or analytics. It changes only when you rebuild it.
- **Dependencies:** bindings to Apple's frameworks (`objc2`) and to system calls (`libc`), and a JSON parser (`serde_json`), pinned in `Cargo.lock`.

## Work on it

```sh
./build.sh           # build target/Myosaic.app
./build.sh test      # unit tests, clippy and the text contrast check (which needs Node)
./build.sh probe     # play a song muted and signed out, to see if YouTube changed its page
./build.sh dmg       # one disk image for both kinds of Mac; needs both of Rust's macOS targets
```


- `src/core.rs`: site rules, lyrics parsing, and their tests
- `src/app.rs`: windows, the web view and its rules, lyrics download
- `src/menu.rs`: menus and shortcuts
- `src/terminal.rs`, `src/link.rs`, `src/bin/myosaic-shell.rs`: the terminal's two halves and what they share
- `ui/bridge.js`: the only code that runs in YouTube's page. It reads the player's state and presses its buttons
- `ui/tone.js`, `ui/backdrop.css`: the background and the colours that go on it
- `ui/glass.css`, `ui/black.css`, `ui/themes/`: the themes
- `ui/lyrics.js`, `ui/lyrics.css`: synced lyrics in the player's Lyrics tab and over the whole window
- `ui/terminal.html`: the terminal's page. The terminal itself is xterm.js, unchanged, in `ui/vendor/`
- `ui/mini.html`, `ui/background.html`: the other windows

## License

[MIT](LICENSE). The terminal uses xterm.js, which has its own MIT license in `ui/vendor/LICENSE`.
