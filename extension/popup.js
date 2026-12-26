const THEMES = { glass: 'Glass', vinyl: 'Vinyl', ember: 'Ember', float: 'Float', mono: 'Mono', vivid: 'Vivid', soft: 'Soft', black: 'Black', default: 'YouTube’s own look' };
const $ = (id) => document.getElementById(id);
$('theme').append(...Object.entries(THEMES).map(([value, name]) => new Option(name, value)));
chrome.storage.local.get({ theme: 'glass', lyrics: false, ads: true }).then(({ theme, lyrics, ads }) => {
  $('theme').value = theme;
  $('lyrics').checked = lyrics;
  $('ads').checked = ads;
});
$('theme').onchange = () => chrome.storage.local.set({ theme: $('theme').value });
for (const id of ['lyrics', 'ads']) $(id).onchange = () => chrome.storage.local.set({ [id]: $(id).checked });
$('background').onclick = async () => { await chrome.runtime.sendMessage({ cmd: 'editBackground' }).catch(() => {}); window.close(); };
$('open').onclick = async () => {
  const [tab] = await chrome.tabs.query({ url: 'https://music.youtube.com/*' });
  if (tab) await chrome.runtime.sendMessage({ cmd: 'showTab', tab: tab.id }).catch(() => {});
  else await chrome.tabs.create({ url: 'https://music.youtube.com/' });
  window.close();
};
