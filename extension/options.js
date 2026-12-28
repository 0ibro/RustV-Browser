const DEFAULTS = { enabled: true, inactiveMinutes: 10 };
const enabled = document.getElementById("enabled");
const inactiveMinutes = document.getElementById("inactiveMinutes");
const status = document.getElementById("status");

async function loadSettings() {
  const values = await chrome.storage.local.get(DEFAULTS);
  enabled.checked = Boolean(values.enabled);
  inactiveMinutes.value = String(values.inactiveMinutes);
}

async function saveSettings() {
  await chrome.storage.local.set({
    enabled: enabled.checked,
    inactiveMinutes: Number(inactiveMinutes.value)
  });
  status.textContent = "Настройки сохранены.";
}

enabled.addEventListener("change", () => { void saveSettings(); });
inactiveMinutes.addEventListener("change", () => { void saveSettings(); });
void loadSettings();
