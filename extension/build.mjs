// ./build.sh extension: puts the extension together in target/extension, from this folder and ui/.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';

const root = new URL('../', import.meta.url), out = new URL('target/extension/', root);
const read = (path) => readFileSync(new URL(path, root), 'utf8');
const write = (path, content) => writeFileSync(new URL(path, out), content);
/** Swap in a piece that must be there, so a change in ui/ can't silently break this. */
const swap = (text, from, to) => {
  if (!text.includes(from)) throw new Error(`"${from.slice(0, 60)}" isn't there any more`);
  return text.replace(from, () => to);
};

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const version = read('Cargo.toml').match(/^version = "(.+)"$/m)[1];
write('manifest.json', JSON.stringify({ ...JSON.parse(read('extension/manifest.json')), version }, null, 2));
for (const file of ['match.js', 'host.js', 'worker.js', 'popup.html', 'popup.js']) write(file, read(`extension/${file}`));
for (const file of ['tone.js', 'bridge.js', 'adfree.js']) write(file, read(`ui/${file}`));
write('lyrics.js', swap(read('ui/lyrics.js'), 'Full-screen lyrics (⌘L)', 'Full-screen lyrics')); // the Mac app's shortcut
cpSync(new URL('extension/icons', root), new URL('icons', out), { recursive: true });
write('LICENSE', read('LICENSE'));
write('mosaic.js', `var MOSAIC = 'data:image/webp;base64,${readFileSync(new URL('ui/mosaic.webp', root)).toString('base64')}';\n`);

const backdrop = read('ui/backdrop.css'), brand = read('ui/brand.css'), glass = backdrop + read('ui/glass.css') + brand;
const themes = { glass, black: read('ui/black.css') + brand, default: '' };
for (const file of readdirSync(new URL('ui/themes', root))) themes[file.replace('.css', '')] = glass + read(`ui/themes/${file}`);

// WebKit's block list as the browser's own kind of rules, for requests from YouTube Music only.
const list = JSON.parse(read('src/adblock.json'));
const blocked = list.filter((rule) => rule.action.type === 'block');
const hidden = list.filter((rule) => rule.action.type === 'css-display-none').map((rule) => rule.action.selector);
if (blocked.length + hidden.length !== list.length) throw new Error('src/adblock.json has a kind of rule this can’t convert');
write('ads.json', JSON.stringify(blocked.map((rule, i) => ({
  id: i + 1, action: { type: 'block' }, condition: { regexFilter: rule.trigger['url-filter'], initiatorDomains: ['music.youtube.com'] },
})), null, 2));
write('styles.js', `var STYLES = ${JSON.stringify({
  themes,
  lyrics: read('ui/lyrics.css'),
  extension: '#app-nav button[aria-label=Terminal] { display: none; }\n', // a browser can't run a shell
  ads: `${hidden.join(', ')} { display: none !important; }\n`,
})};\n`);

// An extension's pages can't have scripts in the page itself, so those move to files.
for (const name of ['mini', 'background']) {
  let page = swap(read(`ui/${name}.html`), '/*backdrop.css*/', backdrop);
  page = swap(page, "script-src 'unsafe-inline'", "script-src 'self'");
  const [whole, script] = page.match(/<script>\n([\s\S]*?)<\/script>/);
  write(`${name}.js`, `${read('extension/pages.js')}\n${swap(script, '/*tone.js*/', read('ui/tone.js'))}`);
  write(`${name}.html`, swap(page, whole, `<script src="mosaic.js"></script><script src="${name}.js"></script>`));
}
console.log(`Built target/extension, version ${version}`);
