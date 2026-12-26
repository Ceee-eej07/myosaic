// The Mac app's part of the work, done in the browser: it keeps the settings, finds the lyrics and answers
// what ui/bridge.js sends. Like bridge.js it runs in the extension's own world, which the page can't reach.
(() => {
  const DEFAULTS = { theme: 'glass', background: {}, picture: '', lyrics: false, centered: false, ads: true, timing: {} };
  let settings = { ...DEFAULTS }, player = null, pip = null;
  // Fails when the extension was updated under an open page. The page works again after a reload.
  const tell = async (message) => { try { return await chrome.runtime.sendMessage(message); } catch { return null; } };
  const save = (changes) => { Object.assign(settings, changes); chrome.storage.local.set(changes).catch(() => {}); };

  // Lyrics: the same steps as look_for_lyrics and fetch_lyrics in src/app.rs.
  const blank = () => ({ seen: null, since: 0, asked: null, status: settings.lyrics ? 'waiting' : 'off', found: { synced: [], plain: '' }, shift: 0, karaoke: false });
  let lyricsNow = blank();
  const sameSong = (a, b) => !!a && !!b && a.title === b.title && a.artist === b.artist && Math.abs(a.duration - b.duration) < 2;
  const songKey = (track) => `${track.artist} – ${track.title}`;
  const lyricsValue = () => ({
    status: lyricsNow.status, plain: lyricsNow.found.plain, shift: lyricsNow.shift, karaoke: lyricsNow.karaoke,
    lines: lyricsNow.found.synced.map(([at, words]) => [Math.max(0, at + lyricsNow.shift), words]),
  });
  const pushLyrics = () => { ytm.lyrics(lyricsValue()); tell({ call: 'lyrics', value: lyricsValue() }); };
  const lookForLyrics = async () => {
    const { title, artist, duration, ad } = player, track = { title, artist, duration };
    if (ad) return;
    const karaoke = match.isKaraoke(track);
    if (karaoke !== lyricsNow.karaoke) {
      lyricsNow = { ...blank(), karaoke };
      pushLyrics();
    }
    if (karaoke || !settings.lyrics || !title || !(duration > 0)) return;
    if (!sameSong(lyricsNow.seen, track)) { lyricsNow.seen = track; lyricsNow.since = Date.now(); return; }
    if (Date.now() - lyricsNow.since < 900 || sameSong(lyricsNow.asked, track)) return;
    Object.assign(lyricsNow, { asked: track, status: 'loading', found: { synced: [], plain: '' }, shift: 0 });
    pushLyrics();
    let best = null;
    // One search at a time, and no more than it takes.
    for (const url of match.lyricsUrls(track)) {
      const found = match.pickLyrics(await tell({ cmd: 'findLyrics', url }), track);
      if (found) best = best ? match.better(best, found) : found;
      if (lyricsNow.asked !== track) return;
      if (best && match.sure(best)) break;
    }
    lyricsNow.status = !best ? 'failed' : match.isEmpty(best) ? 'missing' : 'ready';
    lyricsNow.found = best || { synced: [], plain: '' };
    lyricsNow.shift = settings.timing[songKey(track)] || 0;
    pushLyrics();
  };
  const nudge = (by) => {
    if (!lyricsNow.found.synced.length) return;
    lyricsNow.shift = Math.min(60, Math.max(-60, lyricsNow.shift + by));
    save({ timing: { ...settings.timing, [songKey(lyricsNow.asked)]: lyricsNow.shift } });
    pushLyrics();
  };
  const turnLyrics = () => { lyricsNow = blank(); pushLyrics(); };

  // The mini player: a small window that stays on top of the others.
  const openMini = async () => {
    if (pip) return pip.close();
    pip = await documentPictureInPicture.requestWindow({ width: 400, height: 132 });
    pip.addEventListener('pagehide', () => { pip = null; });
    pip.document.body.style.cssText = 'margin: 0; overflow: hidden; background: #0c0a0e';
    const frame = pip.document.createElement('iframe');
    frame.src = chrome.runtime.getURL('mini.html');
    frame.style.cssText = 'display: block; width: 100vw; height: 100vh; border: 0';
    pip.document.body.append(frame);
  };
  const addMiniButton = () => {
    const nav = document.getElementById('app-nav');
    if (!nav || document.getElementById('app-mini') || !('documentPictureInPicture' in window)) return;
    const button = nav.lastElementChild.cloneNode(true);
    button.id = 'app-mini';
    button.title = 'Mini player';
    button.setAttribute('aria-label', 'Mini player');
    button.querySelector('path').setAttribute('d', 'M4 5h16v14H4zM12 12h5v4h-5z');
    button.addEventListener('click', () => openMini().catch((error) => console.warn('Myosaic: no mini player:', error.message)));
    nav.append(button);
  };

  // What bridge.js sends goes to the app on a Mac. Here it comes to this script.
  const COMMANDS = {
    editBackground: () => tell({ cmd: 'editBackground' }),
    lyricsOn: () => { save({ lyrics: true }); turnLyrics(); },
    lyricsCentered: () => save({ centered: true }),
    lyricsBeside: () => save({ centered: false }),
    lyricsEarlier: () => nudge(-0.5),
    lyricsLater: () => nudge(0.5),
    // If the browser refuses, the lyrics still fill the page, and F or Escape still closes them.
    fullscreenOn: () => document.documentElement.requestFullscreen().catch(() => ytm.filling(true)),
    fullscreenOff: () => (document.fullscreenElement ? document.exitFullscreen() : ytm.filling(false)),
  };
  const receive = (body) => {
    const message = JSON.parse(body);
    if (message.cmd) return COMMANDS[message.cmd]?.();
    player = message;
    addMiniButton();
    tell({ call: 'player', value: player });
    lookForLyrics();
  };
  window.webkit = { messageHandlers: { player: { postMessage: receive } } };
  document.addEventListener('fullscreenchange', () => ytm.filling(!!document.fullscreenElement));

  // From the mini player, which is one of the extension's own pages.
  chrome.runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== chrome.runtime.id) return;
    if (message.cmd === 'hello') reply({ player, lyrics: lyricsValue() });
    else if (['toggle', 'next', 'previous', 'like'].includes(message.cmd)) ytm[message.cmd]();
    else if (message.cmd === 'seek') ytm.seek(Math.max(0, +message.time || 0));
    else if (message.cmd === 'hide' || message.cmd === 'open') pip?.close();
  });

  const applyTheme = () => {
    ytm.style('app-lyrics-style', STYLES.lyrics);
    ytm.style('app-theme', STYLES.themes[settings.theme] ?? STYLES.themes.glass);
    ytm.style('app-extension', STYLES.extension + (settings.ads ? STYLES.ads : ''));
  };
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local') return;
    const before = settings.lyrics;
    for (const [key, { newValue }] of Object.entries(changes)) settings[key] = newValue ?? DEFAULTS[key];
    if ('theme' in changes || 'ads' in changes) applyTheme();
    if ('background' in changes) ytm.background(settings.background);
    if ('picture' in changes) ytm.picture(settings.picture);
    if (settings.lyrics !== before) turnLyrics();
  });
  chrome.storage.local.get(DEFAULTS).then((saved) => {
    settings = saved;
    lyricsNow = blank();
    applyTheme();
    ytm.background(settings.background);
    ytm.picture(settings.picture);
    ytm.lyrics(lyricsValue());
    ytm.arrange(settings.centered);
  });
})();
