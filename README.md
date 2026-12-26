<p align="center"><img src="docs/logo.png" width="128" alt="Myosaic's logo: a music note made of coloured tiles"></p>
<h1 align="center">Myosaic</h1>
<p align="center">YouTube Music with synced lyrics, themes and a background you can change.<br>A small macOS app written in Rust, and an extension for Edge and Chrome on Windows, Mac or Linux.</p>

![Myosaic playing a song over its default background, The Starry Night as a mosaic](docs/mosaic.jpg)

Google's own web player does the sign-in and the audio. Myosaic adds its look, the lyrics, a mini player and ad blocking. The Mac app also has a menu bar item and a terminal.

Myosaic is unofficial and has no connection to Google or YouTube. It blocks ads by default, which YouTube's terms don't allow, so use it at your own risk. You can turn that off in **Playback > Block Ads**, or in the extension's menu.

| | Mac app | Extension |
| --- | --- | --- |
| Themes and backgrounds | Yes | Yes, except your own CSS file |
| Synced lyrics, full screen, karaoke view | Yes | Yes |
| Mini player that stays on top | Yes | Yes |
| Ad blocking | Yes | Yes |
| Song shown in Discord | Yes | No, a browser extension can't reach Discord's app |
| Terminal, menu bar item, ⌘ shortcuts | Yes | No |

## Install

### Mac app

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

### Windows, or any computer with Edge or Chrome

<img src="docs/extension.png" width="280" align="right" alt="The extension's menu: theme, synced lyrics, block ads, change background">

The Mac app doesn't run on Windows, but the browser extension does nearly everything it does. It isn't in the Edge or Chrome store, so you load it from a folder. It has been tested in Edge on a Mac, not yet on Windows or in Chrome.

1. Download `Myosaic-extension-<version>.zip` from the [latest release](https://github.com/Ceee-eej07/myosaic/releases/latest) and extract it to a folder you'll keep. The browser loads it from there every time.
2. Open `edge://extensions` in Edge, or `chrome://extensions` in Chrome, and turn on **Developer mode**.
3. Choose **Load unpacked** and pick the folder.
4. Open [music.youtube.com](https://music.youtube.com). Myosaic's button in the toolbar has the theme, lyrics, ads and background.

**For its own window,** install YouTube Music as an app. In Edge, choose **⋯ › More tools › Apps › Install this site as an app**. In Chrome, choose **⋮ › Cast, save, and share › Install page as app**. The extension works in there too.

**To update,** replace the folder's files with the new version's, press the reload button on Myosaic's card on the extensions page, and reload YouTube Music.

**From the code,** run `./build.sh extension` on a Mac, or `node extension/build.mjs` anywhere with [Node](https://nodejs.org), and load `target/extension`.

## Shortcuts

Of these, only F and Esc work in the extension. The rest are the Mac app's.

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

<img src="docs/mini.jpg" width="400" alt="The mini player with the current lyric line">

## Lyrics

Press F, or the **Lyrics** button in the player bar. The music video is the background, or the cover when there is none. **Center lyrics** and **Album photo** switch between the two layouts, and the player bar turns solid under the pointer.

| Album photo | Center lyrics |
| --- | --- |
| ![Synced lyrics beside the album cover](docs/lyrics.jpg) | ![Centered lyrics over the album cover](docs/lyrics-centered.jpg) |

## Look and background

Pick a theme in **View › Theme**, or in the extension's menu:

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

| Vinyl | Ember | Float |
| --- | --- | --- |
| ![Vinyl](docs/theme-vinyl.jpg) | ![Ember](docs/theme-ember.jpg) | ![Float](docs/theme-float.jpg) |
| **Mono** | **Vivid** | **Soft** |
| ![Mono](docs/theme-mono.jpg) | ![Vivid](docs/theme-vivid.jpg) | ![Soft](docs/theme-soft.jpg) |

The Glass theme restyles YouTube Music's own pages. Its background is a mosaic of Van Gogh's *The Starry Night*, the song's album cover, a colour or gradient, or a picture of yours (**View › Background…**, ⌘B, or the picture button beside the search box). Pictures stay on your computer.

Text, icons and buttons follow the background. `ui/tone.js` measures how bright it is, picks light or dark text, and tones down the parts of a picture that are too bright or dark for it, so all text has at least 4.5:1 contrast.

<img src="docs/background.jpg" width="330" alt="The background editor: mosaic, album cover, colour or picture, and the text's colour">

| Album cover | Light gradient |
| --- | --- |
| ![The player on a dark background from the cover](docs/player.jpg) | ![The same page with dark text on a light gradient](docs/light.jpg) |

## Terminal

The Mac app has a terminal beside or below the music, for a shell, Claude or Codex. Open it with ⌘T.

![The terminal below the player](docs/terminal.jpg)

## Discord

The Mac app can show your friends what you're playing, as **Listening to Myosaic** with the song, artist, cover and progress.

1. Turn on **Playback › Show Song in Discord**. It's off at first.
2. In Discord, activity sharing has to be on, under **User Settings › Activity Privacy**.

It needs Discord's desktop app on the same Mac. The song goes away when you pause, quit or turn it off. If you added Myosaic to Discord's games yourself, remove it there, or Discord may show it twice.

## What it can and can't do

This is about the Mac app. The extension's differences are at the end.

- **Your sign-in:** you type your password on Google's page. The app's code never reads cookies. WebKit keeps them in this app's own container, as Safari does, not in the Keychain. **Myosaic › Sign Out and Erase Data** deletes them.
- **Your files:** the App Sandbox (`macos/app.entitlements`) allows outgoing network connections, files you pick in a dialog, the terminal helper's socket, and Discord's. Nothing else.
- **The terminal:** a shell can't work in the sandbox, so a small helper (`src/bin/myosaic-shell.rs`) runs it outside, with your full access, like any terminal. It opens no network port and quits when no tab is open. Only the app's own terminal page can type into it. YouTube's page can ask to show the panel, not type.
- **Sites:** the main window opens only YouTube Music and Google sign-in (`route` in `src/core.rs`). Links go to your browser. On any other page than YouTube Music, the window's title shows the site.
- **Ads:** blocked, unless you turn off **Playback > Block Ads**. `ui/adfree.js` takes them out of the data YouTube gives its player, and `src/adblock.json` blocks the ad servers. YouTube's terms don't allow this, and it may stop working when YouTube changes its player.
- **Karaoke:** when the title or channel says it's a karaoke or minus-one version, F and ⌘L show its video as it is, without synced lyrics, because the words are already in it. The app can't take the vocals out of a normal song.
- **Other servers:** only lrclib.net, and only if you turn on synced lyrics. It gets the title and artist of each song. If the timing is off, the full-screen lyrics have **Earlier** and **Later** buttons, remembered per song.
- **Discord:** only if you turn it on. Discord's app gets the title, artist, times and the cover's address of the song that's playing, and shows them to whoever can see your activity.
- **No** updater or analytics. It changes only when you install a new version.
- **Dependencies:** bindings to Apple's frameworks (`objc2`) and to system calls (`libc`), and a JSON parser (`serde_json`), pinned in `Cargo.lock`.
- **The extension:** it runs only on music.youtube.com. Your browser asks for access to YouTube, lrclib.net and the ad servers it blocks. Its settings stay in the browser. It has no dependencies.

## Work on it

```sh
./build.sh           # build target/Myosaic.app
./build.sh test      # unit tests, clippy and the text contrast check (which needs Node)
./build.sh probe     # play a song muted and signed out, to see if YouTube changed its page
./build.sh extension # the browser extension, in target/extension and as a zip; needs Node
./build.sh dmg       # one disk image for both kinds of Mac; needs both of Rust's macOS targets
```

- `src/core.rs`: site rules, lyrics parsing, and their tests
- `src/app.rs`: windows, the web view and its rules, lyrics download
- `src/menu.rs`: menus and shortcuts
- `src/terminal.rs`, `src/link.rs`, `src/bin/myosaic-shell.rs`: the terminal's two halves and what they share
- `src/discord.rs`: shows the song in Discord
- `ui/bridge.js`: the only code that runs in YouTube's page. It reads the player's state and presses its buttons
- `ui/tone.js`, `ui/backdrop.css`: the background and the colours that go on it
- `ui/glass.css`, `ui/black.css`, `ui/themes/`: the themes
- `ui/mosaic.webp`: the default background
- `ui/brand.css`: Myosaic's logo and name in place of YouTube Music's, in every theme but YouTube's own look and your own CSS
- `ui/lyrics.js`, `ui/lyrics.css`: synced lyrics in the player's Lyrics tab and over the whole window
- `ui/terminal.html`: the terminal's page. The terminal itself is xterm.js, unchanged, in `ui/vendor/`
- `ui/mini.html`, `ui/background.html`: the other windows
- `extension/`: what the extension adds around `ui/`. `host.js` does the Mac app's part, `match.js` finds lyrics by the same rules as `src/core.rs`, and `build.mjs` puts it together
- `macos/logo.png`: the logo. `docs/`: the pictures on this page, taken signed out

## License

[MIT](LICENSE). The terminal uses xterm.js, which has its own MIT license in `ui/vendor/LICENSE`. The default background is made from a [public-domain scan](https://commons.wikimedia.org/wiki/File:Van_Gogh_-_Starry_Night_-_Google_Art_Project.jpg) of *The Starry Night* (1889) by Vincent van Gogh.
