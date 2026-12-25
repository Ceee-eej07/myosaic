// Whatever the background, all text must be readable on its worst spot.
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const context = vm.createContext({});
vm.runInContext(readFileSync(new URL('./tone.js', import.meta.url), 'utf8'), context);
const { solve, contrast } = context.tone;
const random = () => [0, 0, 0].map(() => Math.random() * 255);
let failed = 0;
const check = (samples, settings, want) => {
  const { palette, worst, accent } = solve(samples, settings);
  const lowest = Math.min(...[palette.ink, palette.dim, accent].map((c) => contrast(c, worst)));
  if (lowest >= 4.49 && (!want || palette.name === want)) return;
  failed++;
  console.log('FAIL', JSON.stringify({ samples, settings, tone: palette.name, want, lowest }));
};
for (const tone of ['auto', 'dark', 'light']) {
  for (let i = 0; i < 10000; i++) check(Array.from({ length: 1 + (i % 6) }, random), { fade: i % 91, tone });
}
check([[0, 0, 0]], { fade: 0, tone: 'auto' }, 'dark');
check([[255, 255, 255]], { fade: 0, tone: 'auto' }, 'light');
check([[255, 220, 0]], { fade: 0, tone: 'auto' }, 'light');
check([[20, 40, 200]], { fade: 0, tone: 'auto' }, 'dark');
// Pictures: after toning, noise of every brightness must need next to no veil, and dark parts must stay put.
for (const tone of ['dark', 'light']) {
  const noise = Uint8ClampedArray.from({ length: 4 * 20000 }, () => Math.random() * 256);
  context.tone.compress(noise, tone);
  const pixels = Array.from({ length: 20000 }, (_, i) => [noise[i * 4], noise[i * 4 + 1], noise[i * 4 + 2]]);
  const { veil } = solve(pixels, { fade: 0, tone });
  check(pixels, { fade: 0, tone });
  if (veil > 0.12) { failed++; console.log('FAIL', tone, 'picture still needs a veil of', veil); }
}
const shadow = context.tone.compress(Uint8ClampedArray.from([40, 40, 40, 255]), 'dark')[0];
if (shadow < 24) { failed++; console.log('FAIL dark parts of a picture went too dark:', shadow); }
console.log(failed ? `${failed} backgrounds failed` : 'contrast ok on 30004 backgrounds and on toned pictures');
process.exit(failed ? 1 : 0);
