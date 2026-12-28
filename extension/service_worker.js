const DEFAULTS = { enabled: true, inactiveMinutes: 10 };
const ALARM_NAME = "rustv-memory-saver-scan";
let scanRunning = false;
let rustPolicyPromise = null;

async function loadRustPolicy() {
  if (!rustPolicyPromise) {
    rustPolicyPromise = fetch(chrome.runtime.getURL("memory_policy.wasm"))
      .then((response) => {
        if (!response.ok) throw new Error("Не удалось загрузить Rust Memory Policy.");
        return response.arrayBuffer();
      })
      .then((bytes) => WebAssembly.instantiate(bytes, {}))
      .then(({ instance }) => instance.exports)
      .catch((error) => {
        rustPolicyPromise = null;
        throw error;
      });
  }
  return rustPolicyPromise;
}

async function ensureDefaults() {
  const current = await chrome.storage.local.get(Object.keys(DEFAULTS));
  const missing = {};
  for (const [key, value] of Object.entries(DEFAULTS)) {
    if (current[key] === undefined) missing[key] = value;
  }
  if (Object.keys(missing).length) await chrome.storage.local.set(missing);
}

function protectedUrl(url) {
  return /^(chrome:|chrome-extension:|devtools:|file:|view-source:)/i.test(url || "");
}

function tabFlags(tab) {
  let flags = 0;
  if (tab.active) flags |= 1;
  if (tab.pinned) flags |= 2;
  if (tab.audible) flags |= 4;
  if (tab.discarded) flags |= 8;
  if (protectedUrl(tab.url)) flags |= 16;
  return flags;
}

async function scanTabs() {
  if (scanRunning) return;
  scanRunning = true;
  try {
    const settings = await chrome.storage.local.get(DEFAULTS);
    if (!settings.enabled) return;
    const policy = await loadRustPolicy();
    if (typeof policy.should_discard !== "function") {
      throw new Error("В WASM-модуле отсутствует should_discard.");
    }

    const minutes = Math.min(60, Math.max(5, Number(settings.inactiveMinutes) || 10));
    const now = Math.floor(Date.now() / 1000);
    const threshold = minutes * 60;
    const tabs = await chrome.tabs.query({});
    for (const tab of tabs) {
      if (!Number.isInteger(tab.id) || typeof tab.lastAccessed !== "number") continue;
      const lastAccessed = Math.floor(tab.lastAccessed / 1000);
      const shouldDiscard = policy.should_discard(now, lastAccessed, threshold, tabFlags(tab));
      if (shouldDiscard !== 1) continue;
      try {
        await chrome.tabs.discard(tab.id);
      } catch (_) {
        // The tab can become active or close between query() and discard().
      }
    }
  } catch (error) {
    console.warn("RustV Memory Saver:", error);
  } finally {
    scanRunning = false;
  }
}

async function install() {
  await ensureDefaults();
  await chrome.alarms.create(ALARM_NAME, { periodInMinutes: 1 });
}
chrome.runtime.onInstalled.addListener(() => { void install(); });
chrome.runtime.onStartup.addListener(() => { void install(); });
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === ALARM_NAME) void scanTabs();
});
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && (changes.enabled || changes.inactiveMinutes)) void scanTabs();
});
