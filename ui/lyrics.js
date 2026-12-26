// Synced lyrics on the music page: in the player's own Lyrics tab, and over the whole window
// from the Lyrics button in the player bar. Goes between tone.js and bridge.js; styled by lyrics.css.
const lyrics = (() => {
  const TAB = 'ytmusic-player-page #side-panel > ytmusic-tab-renderer[page-type=MUSIC_PAGE_TYPE_TRACK_LYRICS]';
  const NOTES = {
    off: 'Synced lyrics are off. They come from lrclib.net, which gets the title and artist of each song you play and nothing about your account.',
    waiting: 'Play a song to see its lyrics.',
    loading: 'Looking for lyrics…',
    missing: 'No lyrics found for this song.',
    failed: 'lrclib.net didn’t answer. The next song will try again.',
  };
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  let state = { status: 'waiting', lines: [], plain: '' }, song = { title: '', artist: '', artwork: '', time: 0 };
  let actions = null, openedOn = null;

  const make = (tag, className, words = '') => {
    const el = document.createElement(tag);
    el.className = className;
    el.textContent = words;
    return el;
  };

  /** One scrolling list of lyrics. */
  const view = () => {
    const root = make('div', 'app-lines');
    let current = -2, shown = false, restUntil = 0, resting = 0;
    // Scrolling by hand holds the list still for a moment.
    root.addEventListener('wheel', () => {
      restUntil = Date.now() + 4000;
      root.classList.add('browsing');
      clearTimeout(resting);
      resting = setTimeout(() => { root.classList.remove('browsing'); current = -2; follow(); }, 4000);
    }, { passive: true });
    const follow = () => {
      const visible = root.clientHeight > 0, appeared = visible && !shown;
      shown = visible;
      if (!state.lines.length || !visible) return;
      const index = state.lines.findLastIndex((l) => l[0] <= song.time + 0.2);
      if (index === current && !appeared) return;
      [...root.children].forEach((line, i) => { line.classList.toggle('on', i === index); line.classList.toggle('next', i > index); });
      current = index;
      if (Date.now() < restUntil && !appeared) return;
      const line = root.children[Math.max(index, 0)];
      root.scrollTo({ top: line.offsetTop - (root.clientHeight - line.offsetHeight) / 2, behavior: appeared || calm.matches ? 'auto' : 'smooth' });
    };
    const fill = (words) => {
      current = -2;
      shown = false;
      restUntil = 0;
      if (state.lines.length) {
        root.replaceChildren(...state.lines.map(([at, line]) => {
          const el = make('button', 'app-line', line || '♪');
          el.addEventListener('click', () => { restUntil = 0; actions.seek(at); });
          return el;
        }));
      } else if (words) {
        root.replaceChildren(make('div', 'app-plain', words));
      } else {
        const note = make('div', 'app-note');
        note.append(make('p', '', NOTES[state.status] || NOTES.missing));
        if (state.status === 'off') {
          const enable = make('button', 'app-enable', 'Turn On Synced Lyrics');
          enable.addEventListener('click', (e) => e.isTrusted && actions.enable());
          note.append(enable);
        }
        root.replaceChildren(note);
      }
      root.scrollTop = 0;
      follow();
    };
    const recenter = () => { shown = false; follow(); };
    return { root, follow, fill, recenter };
  };

  const tab = view(), full = view();
  tab.root.id = 'app-lyrics-tab';
  const overlay = make('section', '');
  overlay.id = 'app-lyrics-full';
  overlay.setAttribute('aria-label', 'Lyrics');
  const film = make('canvas', 'app-film');
  const close = make('button', 'app-close', '✕');
  close.setAttribute('aria-label', 'Close lyrics');
  const timing = make('div', 'app-timing'), shift = make('span', '');
  for (const [cmd, label] of [['lyricsEarlier', '− Earlier'], ['lyricsLater', 'Later +']]) {
    const nudge = make('button', '', label);
    nudge.title = 'Move the lyrics by half a second. Remembered for this song.';
    nudge.addEventListener('click', () => actions.nudge(cmd));
    timing.append(nudge);
  }
  timing.insertBefore(shift, timing.lastChild);
  const cover = make('img', 'app-cover'), title = make('h2', ''), artist = make('p', '');
  cover.alt = '';
  const about = make('div', 'app-about');
  about.append(cover, title, artist);

  // Two layouts: the album photo with the lyrics beside it, or the lyrics alone in the middle.
  const swap = make('button', 'app-swap');
  const arrange = (centered) => {
    overlay.toggleAttribute('data-centered', centered);
    swap.textContent = centered ? 'Album photo' : 'Center lyrics';
    full.recenter();
  };
  swap.addEventListener('click', () => {
    const centered = !overlay.hasAttribute('data-centered');
    arrange(centered);
    actions.arrange(centered);
  });
  const tools = make('div', 'app-tools');
  tools.append(swap, timing);
  overlay.append(film, about, full.root, tools, close);
  arrange(false);
  window.addEventListener('resize', () => { if (openedOn !== null) full.recenter(); });
  const button = make('button', '', 'Lyrics');
  button.id = 'app-lyrics-button';
  button.title = 'Full-screen lyrics (⌘L)';

  // The background is the music video while one plays, and the cover otherwise.
  let behind = '';
  const larger = (url) => url.replace(/=w\d+-h\d+/, '=w1200-h1200').replace(/^(https:\/\/i\.ytimg\.com\/vi\/[\w-]+\/).*/, '$1maxresdefault.jpg');
  const backdrop = async (url) => {
    if (url === behind) return;
    behind = url;
    let art = await tone.art(larger(url));
    if (!art || art.width < 200) art = await tone.art(url); // YouTube has no larger one
    if (url !== behind) return;
    overlay.style.setProperty('--art', art ? `url(${JSON.stringify(art.url)})` : 'none');
    overlay.style.setProperty('--art-accent', art ? art.accent : '#fff');
    overlay.style.setProperty('--art-blur', art && art.width < 900 ? '6px' : '0px');
  };
  const pen = film.getContext('2d'), mask = make('canvas', '').getContext('2d');
  /** One frame, its bright parts turned down most: each colour v becomes 0.745v × (1 − 0.5v), so none
      passes 0.373 and white text has at least 4.5:1 anywhere on it. */
  const expose = (video) => {
    const { width, height } = film;
    if (state.karaoke) { pen.globalCompositeOperation = 'copy'; return pen.drawImage(video, 0, 0, width, height); }
    mask.globalCompositeOperation = 'copy';
    mask.drawImage(video, 0, 0, width, height);
    mask.globalCompositeOperation = 'difference';
    mask.fillStyle = '#fff';
    mask.fillRect(0, 0, width, height);
    mask.globalCompositeOperation = 'source-over';
    mask.fillStyle = 'rgba(255, 255, 255, .5)';
    mask.fillRect(0, 0, width, height);
    mask.globalCompositeOperation = 'multiply';
    mask.fillStyle = 'rgb(190, 190, 190)';
    mask.fillRect(0, 0, width, height);
    pen.globalCompositeOperation = 'copy';
    pen.drawImage(video, 0, 0, width, height);
    pen.globalCompositeOperation = 'multiply';
    pen.drawImage(mask.canvas, 0, 0);
  };
  let last = 0;
  const roll = (now) => {
    if (openedOn === null) return;
    requestAnimationFrame(roll);
    if (now - last < 30) return;
    last = now;
    const video = document.querySelector('ytmusic-player[video-mode]:not([is-advertisement-playing]) video');
    const moving = !!video?.videoWidth && video.readyState > 1;
    overlay.toggleAttribute('data-film', moving);
    if (!moving) return;
    if (film.width !== video.videoWidth || film.height !== video.videoHeight) {
      film.width = mask.canvas.width = video.videoWidth;
      film.height = mask.canvas.height = video.videoHeight;
    }
    expose(video);
  };

  /** YouTube's own lyrics, once its tab has loaded them. */
  const theirs = () => document.querySelector(`${TAB} ytmusic-description-shelf-renderer .description`)?.textContent.trim() || '';
  let filled = '';
  const refill = () => {
    const words = state.plain || (state.status === 'missing' || state.status === 'failed' ? theirs() : '');
    if (words !== filled) full.fill(filled = words);
  };

  const toggle = (open = openedOn === null) => {
    if (open === (openedOn !== null)) return;
    openedOn = open ? location.pathname : null;
    document.documentElement.toggleAttribute('data-app-lyrics-open', open);
    button.setAttribute('aria-pressed', open);
    if (open) {
      refill();
      full.follow();
      if (song.cover) backdrop(song.cover);
      requestAnimationFrame(roll);
      stir();
    }
  };
  button.setAttribute('aria-pressed', false);
  button.addEventListener('click', () => toggle());
  close.addEventListener('click', () => toggle(false));
  // The buttons and the pointer go away while the mouse rests.
  let stirring = 0;
  const stir = () => {
    overlay.classList.remove('resting');
    clearTimeout(stirring);
    stirring = setTimeout(() => overlay.classList.add('resting'), 2500);
  };
  overlay.addEventListener('mousemove', stir);

  // F, and YouTube's own full screen button, fill the screen with the lyrics open. F or Escape leaves both.
  let filling = false;
  const fill = (on) => {
    toggle(on);
    if (on !== filling) actions.fullscreen(on);
  };
  const typing = (e) => { const el = e.composedPath()[0]; return el?.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el?.tagName); };
  const stop = (e) => { e.preventDefault(); e.stopImmediatePropagation(); };
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && openedOn !== null) { stop(e); return fill(false); }
    if (e.key.toLowerCase() !== 'f' || e.metaKey || e.ctrlKey || e.altKey || typing(e) || !actions) return;
    stop(e);
    if (!e.repeat) fill(!(filling && openedOn !== null));
  }, true);
  window.addEventListener('click', (e) => {
    if (e.target.closest?.('ytmusic-player .fullscreen-button')) { stop(e); fill(true); }
  }, true);
  document.addEventListener('click', (e) => {
    if (e.target.closest?.('ytmusic-player-bar .toggle-player-page-button, .ytmusicTrackInfoThumbnailWrapper')) toggle(false);
  }, true);

  return {
    toggle,
    arrange,
    /** The app says when the window starts or stops filling the screen. */
    filling(on) {
      if (filling && !on) toggle(false);
      filling = on;
      document.documentElement.toggleAttribute('data-app-fullscreen', on);
    },
    /** Put the pieces back if YouTube has redrawn the page around them. */
    place(does) {
      actions = does;
      const panel = document.querySelector('ytmusic-player-page #side-panel');
      if (panel && tab.root.parentNode !== panel) panel.append(tab.root);
      const bar = document.querySelector('ytmusic-player-bar .right-controls-buttons, ytmusic-miniplayer .ytMusicMiniPlayerRightSection');
      if (bar && button.parentNode !== bar) bar.append(button);
      if (!overlay.isConnected) document.body?.append(overlay);
    },
    show(next) {
      state = next;
      const has = next.lines.length ? 'synced' : next.status;
      document.documentElement.dataset.appLyrics = has;
      timing.hidden = !next.lines.length;
      overlay.toggleAttribute('data-karaoke', !!next.karaoke);
      shift.textContent = next.shift ? `${next.shift > 0 ? '+' : '−'}${Math.abs(next.shift)} s` : 'Timing';
      tab.fill('');
      full.fill(filled = next.plain);
      refill();
    },
    player(next) {
      song = next;
      overlay.toggleAttribute('data-playing', next.playing);
      if (title.textContent !== next.title) title.textContent = next.title;
      if (artist.textContent !== next.artist) artist.textContent = next.artist;
      if (next.cover && cover.getAttribute('src') !== next.cover) cover.src = next.cover;
      // Following a link, such as Go to artist in the song's menu, leaves the lyrics.
      if (openedOn !== null && location.pathname !== openedOn) toggle(false);
      if (openedOn !== null) { refill(); if (next.cover) backdrop(next.cover); }
      tab.follow();
      full.follow();
    },
  };
})();
