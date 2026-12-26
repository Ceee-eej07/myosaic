// The same cases as the lyrics tests in src/core.rs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const context = vm.createContext({});
vm.runInContext(readFileSync(new URL('match.js', import.meta.url), 'utf8'), context);
const { parseLrc, undecorated, firstArtist, isKaraoke, lyricsUrls, pickLyrics, better, sure, isEmpty } = context.match;
const plain = (value) => JSON.parse(JSON.stringify(value));
const track = (title, artist, duration = 0) => ({ title, artist, duration });

assert.deepEqual(plain(parseLrc('[ar:Someone]\n[00:12.50]One\r\n[01:02.03][00:20]Two\n\n[00:15.1]\nno stamp\n[00:21] [x] y')),
  [[12.5, 'One'], [15.1, ''], [20, 'Two'], [21, '[x] y'], [62.03, 'Two']]);
assert.deepEqual(plain(parseLrc('')), []);

const entries = [
  { trackName: 'Song', duration: 300, syncedLyrics: '[00:01]live' }, { trackName: 'Song', duration: 201, plainLyrics: 'plain' },
  { trackName: 'Song', duration: 207, syncedLyrics: '[00:01]longer' }, { trackName: 'Other', duration: 200, syncedLyrics: '[00:01]wrong' },
  { trackName: 'SONG (Remastered)', duration: 199.5, syncedLyrics: '[00:01]right', plainLyrics: 'right' }];
const pick = (duration) => pickLyrics(entries, track('Song (Official Video)', 'A', duration));
assert.equal(pick(200).synced[0][1], 'right');
assert.ok(sure(pick(200)));
assert.equal(pick(212).synced[0][1], 'longer');
assert.ok(!sure(pick(212)));
assert.ok(isEmpty(pick(100)));
assert.ok(isEmpty(pickLyrics(entries, track('Song (slowed + reverb)', 'A', 212))));
assert.equal(pickLyrics(null, track('Song', 'A', 200)), null);
assert.equal(better(better(pick(212), pick(200)), pick(100)).synced[0][1], 'right');

assert.deepEqual(plain(lyricsUrls(track('A & B+', 'Beyoncé'))),
  ['https://lrclib.net/api/search?track_name=A%20%26%20B%2B&artist_name=Beyonc%C3%A9', 'https://lrclib.net/api/search?q=A%20%26%20B%2B%20Beyonc%C3%A9']);
assert.equal(lyricsUrls(track("Silent Sanctuary - Sa'yo (Official Lyric Video)", 'Ivory Music'))[1],
  'https://lrclib.net/api/search?track_name=Sa%27yo&artist_name=Silent%20Sanctuary');
assert.equal(undecorated('Sining feat. Jay R [Lyrics] | Tarsier'), 'Sining');
assert.equal(undecorated("(What's the Story)"), "(What's the Story)");
assert.deepEqual([firstArtist('Juan Caoile & Kyleswish'), firstArtist('Ben&Ben')], ['Juan Caoile', 'Ben&Ben']);

for (const [title, artist] of [
  ['TADHANA - Up Dharma Down (KARAOKE VERSION)', 'CoversPH'], ['TIBOK - EARL AGUSTIN | KARAOKE | MINUS ONE', 'PINOY TV'],
  ['Pasilyo by Sunkissed Lola (Minus-one with back up vocals)', 'AbbyCDEFG'], ['Destiny karaoke', 'SingTunado'], ['Karaoke - Angels', 'Someone'],
  ['My Way in the Style of Frank Sinatra', 'Sunfly Karaoke'], ['【カラオケ】Lemon', 'Someone'], ['Hawak Kamay (Minus One)', 'Yeng Constantino'],
]) assert.ok(isKaraoke(track(title, artist)), title);
for (const [title, artist] of [['Tadhana', 'Up Dharma Down'], ['Karaoke', 'Drake'], ['Karaoke Queen', 'Someone'], ['Minus One', 'Someone'], ['Perfect (Instrumental)', 'Ed Sheeran']]) {
  assert.ok(!isKaraoke(track(title, artist)), title);
}
console.log('extension lyrics rules ok');
