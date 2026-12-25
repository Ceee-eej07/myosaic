// Runs in its own isolated world: the page can't see it, call it or post to the app.
// It reads the player's state, presses the player's own buttons and restyles the page.
// It never touches cookies or storage. The one thing it loads is the cover, so tone.js can
// measure its colours.
var ytm = (() => {
  const $ = (s) => document.querySelector(s);
  const onMusic = () => location.hostname === 'music.youtube.com';
  const video = () => $('ytmusic-player video') || $('video');
  const text = (s) => ($(s)?.textContent || '').trim();
  const ART = /^https:\/\/([\w-]+\.)+(googleusercontent|ytimg|ggpht)\.com\//;
  const press = (...selectors) => {
    for (const s of selectors) {
      const el = $(s);
      if (el) return el.click(), true;
    }
    return false;
  };
  const inAd = () => !!$('.ad-showing');
  // YouTube has two player bars: ytmusic-player-bar, and ytmusic-miniplayer, which some sessions get instead.
  const control = (name) => `ytmusic-miniplayer .ytmusicPlayerControls${name}Button button`;
  const LIKE = 'ytmusic-miniplayer like-button-view-model button';
  const liked = () => $('ytmusic-player-bar ytmusic-like-button-renderer')?.getAttribute('like-status') === 'LIKE' || $(LIKE)?.getAttribute('aria-pressed') === 'true';

  // Back, forward, reload and the background editor, beside the search box. Hidden unless a theme shows them.
  const addButtons = () => {
    const bar = $('ytmusic-nav-bar .center-content');
    if (!bar || $('#app-nav')) return;
    const nav = document.createElement('div');
    nav.id = 'app-nav';
    nav.style.display = 'none';
    const add = (label, path, run) => {
      const button = document.createElement('button');
      button.title = label;
      button.setAttribute('aria-label', label);
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      svg.setAttribute('viewBox', '0 0 24 24');
      const line = document.createElementNS('http://www.w3.org/2000/svg', 'path');
      line.setAttribute('d', path);
      svg.append(line);
      button.append(svg);
      button.addEventListener('click', run);
      nav.append(button);
    };
    add('Back', 'M15 5l-7 7 7 7', () => history.back());
    add('Forward', 'M9 5l7 7-7 7', () => history.forward());
    add('Reload', 'M20 12a8 8 0 1 1-2.500-5.800M20 3v5h-5', () => location.reload());
    add('Change background', 'M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9h.01', () => send({ cmd: 'editBackground' }));
    add('Terminal', 'M4 5h16v14H4zM7 9l3 3-3 3M12 15h4', () => send({ cmd: 'terminal' }));
    bar.prepend(nav);
  };

  const send = (message) => window.webkit.messageHandlers.player.postMessage(JSON.stringify(message));
  const report = () => {
    if (!onMusic()) return;
    addButtons();
    lyrics.place({ seek: api.seek, enable: () => send({ cmd: 'lyricsOn' }), nudge: (cmd) => send({ cmd }), arrange: (centered) => send({ cmd: centered ? 'lyricsCentered' : 'lyricsBeside' }), fullscreen: (on) => send({ cmd: on ? 'fullscreenOn' : 'fullscreenOff' }) });
    const v = video();
    const m = navigator.mediaSession?.metadata;
    const art = m?.artwork?.length ? m.artwork[m.artwork.length - 1].src : $('ytmusic-player-bar img, ytmusic-miniplayer img')?.src;
    const state = {
      title: m?.title || text('ytmusic-player-bar .title, .ytmusicTrackInfoTitle'),
      artist: m?.artist || text('ytmusic-player-bar .byline a, .ytmusicTrackInfoByline a'),
      artwork: art || '',
      time: v?.currentTime || 0,
      duration: Number.isFinite(v?.duration) ? v.duration : 0,
      playing: !!v && !v.paused && !v.ended,
      liked: liked(),
      ad: inAd(),
    };
    if (state.title && !state.ad && ART.test(state.artwork)) tone.cover(state.artwork);
    if (!state.ad) lyrics.player({ ...state, cover: ART.test(state.artwork) ? state.artwork : '' });
    send(state);
  };

  for (const e of ['play', 'pause', 'timeupdate', 'loadedmetadata', 'seeked', 'ended']) {
    document.addEventListener(e, report, true);
  }
  setInterval(report, 1000);

  const api = {
    toggle() {
      if (press('ytmusic-player-bar #play-pause-button', control('PlayPause'))) return;
      const v = video();
      if (v) v.paused ? v.play() : v.pause();
    },
    next: () => press('ytmusic-player-bar .next-button', control('Next')),
    previous: () => press('ytmusic-player-bar .previous-button', control('Previous')),
    like: () => press('ytmusic-player-bar #button-shape-like button', 'ytmusic-player-bar .like', LIKE),
    seek(t) {
      const v = video();
      if (v && !inAd()) v.currentTime = t;
      report();
    },
    background: (settings) => onMusic() && tone.set(settings),
    picture: (data) => onMusic() && tone.picture(data),
    lyrics: (next) => onMusic() && lyrics.show(next),
    /** Over the whole window: true opens, false closes, nothing switches. */
    fullLyrics: (open) => onMusic() && lyrics.toggle(open),
    arrange: (centered) => onMusic() && lyrics.arrange(centered),
    filling: (on) => onMusic() && lyrics.filling(on),
    style(id, css) {
      if (!onMusic()) return;
      let style = document.getElementById(id);
      if (!style) {
        style = document.createElement('style');
        style.id = id;
        document.documentElement.append(style);
      }
      style.textContent = css;
    },
  };
  return api;
})();
