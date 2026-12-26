// The background and the colours that go on it. It measures how bright the background is,
// picks light or dark text, and makes sure the text stays readable: at least 4.5:1, the usual
// minimum for body text. In a picture it tones down only what's too bright (or too dark) for the
// text, so the rest still shows. What that can't fix, an even veil over the background does.
// Used by the music page and the app's own windows.
var tone = (() => {
  const TARGET = 4.5;
  const TINT = 0.12; // rows and buttons are the ink at this strength over the background
  const LIGHT_INK = { name: 'dark', ink: [255, 255, 255], dim: [220, 216, 226], veil: [12, 10, 14], surface: [34, 31, 41] };
  const DARK_INK = { name: 'light', ink: [22, 18, 26], dim: [70, 64, 76], veil: [255, 255, 255], surface: [250, 248, 252] };

  // The app puts ui/mosaic.webp in front of this file: The Starry Night, redrawn in tiles.
  const mosaic = typeof MOSAIC === 'string' ? MOSAIC : '';

  let settings = { kind: 'mosaic', color: '#2b2440', color2: '', blur: 80, fade: 15, mosaicBlur: 0, mosaicFade: 15, pictureBlur: 0, pictureFade: 0, tone: 'auto' };
  let cover = '', picture = '', run = 0, toned = { key: '' };

  const linear = (c) => ((c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const luminance = ([r, g, b]) => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  const contrast = (a, b) => {
    const [x, y] = [luminance(a), luminance(b)];
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  };
  const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
  const css = (c) => `rgb(${c.map(Math.round).join(' ')})`;
  const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

  const load = (url) => new Promise((done) => {
    const image = new Image();
    image.crossOrigin = 'anonymous';
    image.onload = () => done(image);
    image.onerror = () => done(null);
    image.src = url;
  });

  const LINEAR = Float32Array.from({ length: 256 }, (_, i) => linear(i));
  const ENCODED = Uint8ClampedArray.from({ length: 4097 }, (_, i) => {
    const v = i / 4096;
    return Math.round(255 * (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055));
  });
  /** The brightest grey light text can sit on, or the darkest one dark text can, as a luminance. */
  const limit = (palette) => {
    const greys = Array.from({ length: 256 }, (_, i) => (palette === LIGHT_INK ? 255 - i : i));
    const grey = greys.find((g) => contrast(palette.dim, mix([g, g, g], palette.ink, TINT)) >= TARGET);
    return linear(grey);
  };
  /** Fit a picture's brightness (RGBA bytes, changed in place) to one side of that limit, keeping its colours. */
  const compress = (data, palette) => {
    const edge = limit(palette), knee = 0.1;
    for (let i = 0; i < data.length; i += 4) {
      let r = LINEAR[data[i]], g = LINEAR[data[i + 1]], b = LINEAR[data[i + 2]];
      const l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
      if (palette === LIGHT_INK) {
        const k = Math.min(1, edge * (1 + knee) / (l + knee));
        r *= k; g *= k; b *= k;
      } else if (l < 1) {
        const t = Math.max(0, (edge + (1 - edge) * l ** 0.7 - l) / (1 - l));
        r += (1 - r) * t; g += (1 - g) * t; b += (1 - b) * t;
      }
      data[i] = ENCODED[r * 4096 | 0]; data[i + 1] = ENCODED[g * 4096 | 0]; data[i + 2] = ENCODED[b * 4096 | 0];
    }
    return data;
  };

  const draw = (image, width, height) => {
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.imageSmoothingQuality = 'high';
    context.drawImage(image, 0, 0, width, height);
    return [canvas, context];
  };
  /** A picture's colours, averaged into cells about as large as the blur's own spread on a normal window. */
  const sample = (image, blur) => {
    const size = Math.round(Math.min(64, Math.max(8, 640 / Math.max(blur, 1))));
    const data = draw(image, size, size)[1].getImageData(0, 0, size, size).data;
    return Array.from({ length: size * size }, (_, i) => [data[i * 4], data[i * 4 + 1], data[i * 4 + 2]]);
  };
  /** Mostly bright pictures get dark text, the rest light text. */
  const side = (samples) => {
    const brightness = samples.reduce((sum, c) => sum + luminance(c) ** (1 / 2.2), 0) / samples.length;
    return brightness > 0.62 ? 'light' : 'dark';
  };
  /** The picture, toned for its text. Kept until the picture or the text changes, so the sliders stay quick. */
  const prepare = async (url, tone) => {
    const key = `${tone} ${url}`;
    if (toned.key === key) return toned;
    const image = await load(url);
    if (!image) return null;
    try {
      const name = tone === 'auto' ? side(sample(image, 80)) : tone;
      const [canvas, context] = draw(image, image.naturalWidth, image.naturalHeight);
      const pixels = context.getImageData(0, 0, canvas.width, canvas.height);
      compress(pixels.data, name === 'dark' ? LIGHT_INK : DARK_INK);
      context.putImageData(pixels, 0, 0);
      return { key, tone: name, canvas, url: canvas.toDataURL('image/jpeg', 0.88) };
    } catch {
      return null;
    }
  };

  /** How much veil a palette needs before its dimmest text is readable on the worst spot. */
  const need = (palette, worst) => {
    for (let a = 0; a < 0.97; a += 0.02) {
      if (contrast(palette.dim, mix(mix(worst, palette.veil, a), palette.ink, TINT)) >= TARGET) return a;
    }
    return 0.97;
  };

  /** Everything that depends on the background, from its colours alone. */
  const solve = (samples, { fade, tone }) => {
    const sorted = samples.map((c) => [luminance(c), c]).sort((a, b) => a[0] - b[0]);
    const darkest = sorted[0][1], brightest = sorted[sorted.length - 1][1];
    const light = need(LIGHT_INK, brightest), dark = need(DARK_INK, darkest);
    // Dark is the resting look, so a cover has to be clearly bright to turn the app light.
    const useLightInk = tone === 'auto' ? light <= dark + 0.15 : tone === 'dark';
    const palette = useLightInk ? LIGHT_INK : DARK_INK;
    const veil = Math.max(useLightInk ? light : dark, fade / 100);
    const base = mix(useLightInk ? brightest : darkest, palette.veil, veil);
    const worst = mix(base, palette.ink, TINT);
    return { palette, veil, base, worst, accent: accent(samples, palette, worst) };
  };

  /** The strongest hue, at a lightness that can be read on the background. The ink itself if it's all grey. */
  const accent = (samples, palette, worst) => {
    const bins = Array.from({ length: 12 }, () => [0, 0, 0, 0]);
    for (const c of samples) {
      const strength = Math.max(...c) - Math.min(...c);
      if (strength < 30) continue;
      const [r, g, b] = c, max = Math.max(...c);
      const hue = (max === r ? (g - b) / strength + 6 : max === g ? (b - r) / strength + 2 : (r - g) / strength + 4) % 6;
      const bin = bins[Math.floor(hue * 2) % 12];
      bin[0] += strength;
      c.forEach((v, i) => { bin[i + 1] += v * strength; });
    }
    const [weight, ...sum] = bins.sort((a, b) => b[0] - a[0])[0];
    if (weight < samples.length) return palette.ink;
    let color = sum.map((v) => v / weight);
    const top = Math.max(...color);
    if (palette === LIGHT_INK) color = color.map((v) => v * 255 / top);
    for (let t = 0; t <= 1; t += 0.05) {
      const tried = mix(color, palette.ink, t);
      if (contrast(tried, worst) >= TARGET) return tried;
    }
    return palette.ink;
  };

  const update = async () => {
    const mine = ++run;
    const { kind, color, color2 } = settings;
    const own = kind === 'picture' ? { blur: settings.pictureBlur, fade: settings.pictureFade }
      : kind === 'mosaic' ? { blur: settings.mosaicBlur, fade: settings.mosaicFade } : { blur: settings.blur, fade: settings.fade };
    let samples, background, blurred = own.blur, rules = { ...own, tone: settings.tone };
    const url = { mosaic, picture, cover }[kind] || '';
    if (url) {
      const ready = await prepare(url, settings.tone);
      if (mine !== run) return;
      if (ready) {
        toned = ready;
        samples = sample(ready.canvas, own.blur);
        rules.tone = ready.tone;
      } else {
        // A picture that can't be read could be anything, so plan for black and white both.
        samples = [[0, 0, 0], [255, 255, 255]];
      }
      background = `url(${JSON.stringify(ready ? ready.url : url)}) center / cover`;
    } else {
      const from = hex(kind === 'color' ? color : '#2b2733');
      const to = kind === 'color' && color2 ? hex(color2) : kind === 'color' ? from : hex('#15131a');
      samples = Array.from({ length: 17 }, (_, i) => mix(from, to, i / 16));
      background = `linear-gradient(160deg, ${css(from)}, ${css(to)})`;
      blurred = 0;
      rules.fade = 0; // a colour is shown as picked, with only the veil it needs
    }
    const { palette, veil, base, accent } = solve(samples, rules);
    const root = document.documentElement;
    root.dataset.appTone = palette.name;
    for (const [name, value] of Object.entries({
      '--app-bg': background,
      '--app-blur': `${blurred}px`,
      '--app-bleed': `${-1.5 * blurred}px`,
      '--app-veil': `rgb(${palette.veil.join(' ')} / ${veil.toFixed(2)})`,
      '--app-shade': css(palette.veil),
      '--app-ink': css(palette.ink),
      '--app-dim': css(palette.dim),
      '--app-surface': css(palette.surface),
      '--app-accent': css(accent),
      '--app-base': css(base),
    })) root.style.setProperty(name, value);
  };

  return {
    solve,
    compress: (data, name) => compress(data, name === 'dark' ? LIGHT_INK : DARK_INK),
    contrast,
    /** A cover as a background for white text: no spot is too bright for it. Null if it can't be read. */
    async art(url) {
      const ready = await prepare(url, 'dark');
      // The strongest colour in it, at a lightness that can be read on its brightest spot or a video's.
      return ready && { url: ready.url, width: ready.canvas.width, accent: css(accent(sample(ready.canvas, 80), LIGHT_INK, [96, 96, 96])) };
    },
    set(next) { settings = { ...settings, ...next }; return update(); },
    picture(data) { picture = data; if (settings.kind === 'picture') return update(); },
    cover(url) { if (url !== cover) { cover = url; if (settings.kind === 'cover') return update(); } },
  };
})();
