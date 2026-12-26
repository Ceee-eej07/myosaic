// For ui/mini.html and ui/background.html as pages of the extension: stands in for the Mac app they talk to.
(() => {
  let tab = null;
  const call = (name, value) => { if (value !== null && value !== undefined) globalThis[name]?.(value); };
  const music = async () => tab ?? (await chrome.tabs.query({ url: 'https://music.youtube.com/*' })).sort((a, b) => b.audible - a.audible || b.lastAccessed - a.lastAccessed)[0]?.id;
  const receive = async (body) => {
    const message = JSON.parse(body);
    if (message.cmd === 'background') return chrome.storage.local.set({ background: message.settings });
    if (message.cmd === 'picture') return chrome.storage.local.set({ picture: message.data });
    const to = await music();
    if (to === undefined) return;
    if (message.cmd === 'open') chrome.runtime.sendMessage({ cmd: 'showTab', tab: to });
    chrome.tabs.sendMessage(to, message).catch(() => {});
  };
  window.webkit = { messageHandlers: { ui: { postMessage: receive } } };
  chrome.runtime.onMessage.addListener((message, sender) => {
    if (sender.id !== chrome.runtime.id || !sender.tab || !message.call) return;
    // With two YouTube Music tabs open, stay with the first one heard from.
    tab ??= sender.tab.id;
    if (sender.tab.id === tab) call(message.call, message.value);
  });
  chrome.storage.onChanged.addListener((changes) => {
    // The editor's own sliders are ahead of what's saved, so it only takes the look.
    if (changes.background) (document.title === 'Background' ? tone.set : background)(changes.background.newValue);
    if (changes.picture) call('picture', changes.picture.newValue);
  });
  addEventListener('load', async () => {
    const saved = await chrome.storage.local.get({ background: {}, picture: '' });
    call('background', saved.background);
    call('picture', saved.picture);
    const to = await music();
    const now = to === undefined ? null : await chrome.tabs.sendMessage(to, { cmd: 'hello' }).catch(() => null);
    call('player', now?.player);
    call('lyrics', now?.lyrics);
  });
})();
