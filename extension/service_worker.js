const DEFAULTS = { enabled: true, inactiveMinutes: 10 };
const ALARM_NAME = "rustv-memory-saver-scan";
let scanRunning = false;

async function ensureDefaults() {
  const current = await chrome.storage.local.get(Object.keys(DEFAULTS));
  const missing = {};
  for (const [key, value] of Object.entries(DEFAULTS)) {
    if (current[key] === undefined) missing[key] = value;
  }
  if (Object.keys(missing).length) await chrome.storage.local.set(missing);
}

async function scheduleScan() {
  await chrome.alarms.create(ALARM_NAME, { periodInMinutes: 1 });
}

function isProtectedUrl(url) {
  return /^(chrome:|chrome-extension:|devtools:|file:|view-source:)/i.test(url || "");
}

async function scanTabs() {
  if (scanRunning) return;
  scanRunning = true;
  try {
    const settings = await chrome.storage.local.get(DEFAULTS);
    if (!settings.enabled) return;

    const threshold = Math.max(5, Number(settings.inactiveMinutes) || DEFAULTS.inactiveMinutes);
    const cutoff = Date.now() - threshold * 60 * 1000;
    const tabs = await chrome.tabs.query({});

    for (const tab of tabs) {
      if (!Number.isInteger(tab.id)) continue;
      if (tab.active || tab.pinned || tab.audible || tab.discarded) continue;
      if (isProtectedUrl(tab.url)) continue;
      if (typeof tab.lastAccessed !== "number" || tab.lastAccessed > cutoff) continue;

      try {
        await chrome.tabs.discard(tab.id);
      } catch (_) {
        // The tab may become active or close between query() and discard().
      }
    }
  } finally {
    scanRunning = false;
  }
}

chrome.runtime.onInstalled.addListener(async () => {
  await ensureDefaults();
  await scheduleScan();
});
chrome.runtime.onStartup.addListener(async () => {
  await ensureDefaults();
  await scheduleScan();
});
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === ALARM_NAME) void scanTabs();
});
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && (changes.enabled || changes.inactiveMinutes)) void scanTabs();
});
