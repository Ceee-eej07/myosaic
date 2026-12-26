// The extension's background part: asks lrclib.net for lyrics, turns ad blocking on and off, opens the background editor.
const MUSIC = 'https://music.youtube.com/*';

const setAds = async () => {
  const { ads } = await chrome.storage.local.get({ ads: true });
  await chrome.declarativeNetRequest.updateEnabledRulesets(ads ? { enableRulesetIds: ['ads'] } : { disableRulesetIds: ['ads'] });
  const there = (await chrome.scripting.getRegisteredContentScripts({ ids: ['adfree'] })).length > 0;
  if (ads && !there) {
    // In the page's own world, before the page's scripts: that's where the player reads its data.
    await chrome.scripting.registerContentScripts([{ id: 'adfree', matches: [MUSIC], js: ['adfree.js'], runAt: 'document_start', world: 'MAIN' }]);
  } else if (!ads && there) {
    await chrome.scripting.unregisterContentScripts({ ids: ['adfree'] });
  }
};
// One at a time, so two starts at once can't register it twice.
let queue = Promise.resolve();
const applyAds = () => (queue = queue.then(setAds).catch((error) => console.warn('ad blocking:', error.message)));
chrome.runtime.onInstalled.addListener(applyAds);
chrome.runtime.onStartup.addListener(applyAds);
chrome.storage.onChanged.addListener(async (changes, area) => {
  if (area !== 'local' || !changes.ads) return;
  await applyAds();
  for (const tab of await chrome.tabs.query({ url: MUSIC })) chrome.tabs.reload(tab.id);
});

const findLyrics = async (url) => {
  if (!url.startsWith('https://lrclib.net/api/search?')) return null;
  try {
    const answer = await fetch(url, { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(15000) });
    return answer.ok ? await answer.json() : null;
  } catch {
    return null;
  }
};
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id) return;
  if (message.cmd === 'findLyrics') { findLyrics(String(message.url)).then(reply); return true; }
  if (message.cmd === 'editBackground') chrome.windows.create({ url: 'background.html', type: 'popup', width: 440, height: 520 });
  if (message.cmd === 'showTab') chrome.tabs.update(message.tab, { active: true }).then((tab) => chrome.windows.update(tab.windowId, { focused: true }));
});
