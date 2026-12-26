// Finding a song's lyrics on lrclib.net: what src/core.rs does in the Mac app, with the same rules.
// match.test.mjs has the same cases as the tests there. Change both together.
var match = (() => {
  /** Lines of an .lrc file as [seconds, words], in order. A line may carry several times. */
  const parseLrc = (source) => {
    const lines = [];
    for (const raw of (source || '').split('\n')) {
      let rest = raw.trim(), stamp;
      const times = [];
      while ((stamp = rest.match(/^\[(\d+):([\d.]+)\]\s*/)) && Number.isFinite(+stamp[2])) {
        times.push(+stamp[1] * 60 + +stamp[2]);
        rest = rest.slice(stamp[0].length);
      }
      for (const time of times) lines.push([time, rest]);
    }
    return lines.sort((a, b) => a[0] - b[0]);
  };

  /** Letters and digits only, in lower case, to compare titles by. */
  const plainWords = (text) => text.replace(/[^\p{Alphabetic}\p{N}]/gu, '').toLowerCase();
  const beforeGuest = (text) => text.split(/ (?:feat|ft)\.? /i)[0];
  const firstArtist = (artist) => beforeGuest(artist).split(/, | & | x | and /)[0].trim();
  /** The text outside the brackets, and all the text inside them. */
  const unbracket = (title) => {
    let depth = 0, outside = '', inside = '';
    for (const c of title) {
      if ('([【'.includes(c)) depth++;
      else if (')]】'.includes(c)) depth = Math.max(0, depth - 1);
      else if (depth) inside += c;
      else outside += c;
    }
    return [outside, inside];
  };
  /** A title without its brackets, "| ..." and "feat. ...". The title itself if nothing else is left. */
  const undecorated = (title) => {
    // What follows a "|" outside brackets goes too, whatever brackets come after it.
    const kept = beforeGuest(unbracket(title)[0].split('|')[0]).split(/\s+/).filter(Boolean).join(' ');
    return kept || title.trim();
  };

  const NO_VOCALS = /karaoke|videoke|minus[ -]one|minusone|backing track|without vocal|no vocals|カラオケ/i;
  /** Whether an upload is a karaoke or minus-one version. A song that's only called Karaoke isn't one. */
  const isKaraoke = ({ title, artist }) => {
    const [outside, inside] = unbracket(title);
    const at = outside.trim().search(NO_VOCALS);
    return NO_VOCALS.test(artist) || NO_VOCALS.test(inside) || at > 0 || at === 0 && /[:|]| - /.test(outside);
  };

  const encode = (text) => encodeURIComponent(text).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  /** The searches to make for a song, best first. They hold the title and artist, nothing else. */
  const lyricsUrls = (track) => {
    const named = (title, artist) => `https://lrclib.net/api/search?track_name=${encode(title)}&artist_name=${encode(artist)}`;
    const words = (text) => `https://lrclib.net/api/search?q=${encode(text)}`;
    let title = undecorated(track.title), artist = firstArtist(track.artist);
    // A label's upload: "Artist - Title (Official Lyric Video)", from the label's channel.
    const dash = title.indexOf(' - ');
    if (dash >= 0) [artist, title] = [firstArtist(title.slice(0, dash)), title.slice(dash + 3).trim()];
    return [...new Set([named(track.title, track.artist), named(title, artist), words(`${title} ${artist}`)])];
  };

  const none = () => ({ synced: [], plain: '', off: 0 });
  const isEmpty = (found) => !found.synced.length && !found.plain;
  /** Synced lyrics of the right length: no need to look further. */
  const sure = (found) => found.synced.length > 0 && found.off <= 3;
  /** Sure ones first, then synced ones, then the closest in length. */
  const better = (a, b) => {
    const rank = (m) => (isEmpty(m) ? 4 : 0) + (sure(m) ? 0 : 2) + (m.synced.length ? 0 : 1);
    return rank(b) < rank(a) || rank(b) === rank(a) && b.off < a.off ? b : a;
  };
  /** One of lrclib.net's answers. A video can run a little longer than the song, so up to ten seconds
      apart still counts, unless it was slowed down or sped up. Null if it isn't an answer at all. */
  const pickLyrics = (entries, track) => {
    if (!Array.isArray(entries)) return null;
    const title = plainWords(track.title);
    const most = /slowed|spedup|nightcore/.test(title) ? 3 : 10;
    return entries.reduce((best, entry) => {
      if (typeof entry?.duration !== 'number' || typeof entry.trackName !== 'string') return best;
      const off = Math.abs(entry.duration - track.duration), name = plainWords(undecorated(entry.trackName));
      // A search by words finds other songs too.
      if (off > most || !name || !title.includes(name)) return best;
      return better(best, { synced: parseLrc(entry.syncedLyrics), plain: entry.plainLyrics || '', off });
    }, none());
  };

  return { parseLrc, undecorated, firstArtist, isKaraoke, lyricsUrls, pickLyrics, better, sure, isEmpty };
})();
