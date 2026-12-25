// Takes the ads out of what YouTube tells its player, before the player reads it: the way Brave and
// uBlock Origin do it. The one script here that runs in the page's own world, because that's where
// the player is. It has no way to reach the app.
(() => {
  if (location.hostname !== 'music.youtube.com') return;
  const ADS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const clean = (data) => {
    if (!data || typeof data !== 'object') return data;
    for (const part of [data, data.playerResponse, data.response]) {
      if (part && typeof part === 'object') for (const ad of ADS) if (ad in part) delete part[ad];
    }
    return data;
  };
  const parse = JSON.parse, json = Response.prototype.json;
  JSON.parse = new Proxy(parse, { apply: (f, self, args) => clean(Reflect.apply(f, self, args)) });
  Response.prototype.json = new Proxy(json, { apply: (f, self, args) => Reflect.apply(f, self, args).then(clean) });
  // The first song's data comes inside the page itself.
  let first;
  Object.defineProperty(window, 'ytInitialPlayerResponse', { configurable: true, get: () => first, set: (data) => { first = clean(data); } });
})();
