// RustV Firefox: content-only transparency control. Keep the browser toolbar opaque.
(function () {
  "use strict";

  try {
    var Services = ChromeUtils.importESModule("resource://gre/modules/Services.sys.mjs").Services;
    Services.prefs.setBoolPref("browser.tabs.allow_transparent_browser", true);
    var PREF_NAME = "rustv.content.opacity";
    var MIN_OPACITY = 30;
    var MAX_OPACITY = 100;

    function clampOpacity(value) {
      var number = Math.round(Number(value));
      if (!Number.isFinite(number)) number = MAX_OPACITY;
      return Math.max(MIN_OPACITY, Math.min(MAX_OPACITY, number));
    }

    function readOpacity() {
      try {
        return clampOpacity(Services.prefs.getIntPref(PREF_NAME, MAX_OPACITY));
      } catch (_) {
        return MAX_OPACITY;
      }
    }

    function applyToWindow(win, opacity) {
      if (!win || win.closed || !win.gBrowser) return;
      var browsers = win.gBrowser.browsers;
      for (var i = 0; i < browsers.length; i++) {
        var browser = browsers[i];
        if (!browser) continue;
        try {
          browser.setAttribute("transparent", "true");
          browser.style.setProperty("opacity", String(opacity / 100), "important");
        } catch (_) {}
      }
    }

    function applyToAllWindows(opacity) {
      var windows = Services.wm.getEnumerator("navigator:browser");
      while (windows.hasMoreElements()) {
        applyToWindow(windows.getNext(), opacity);
      }
    }

    function addContentTransparencyStyle(doc) {
      if (doc.getElementById("rustv-content-transparency-style")) return;

      var style = doc.createElementNS("http://www.w3.org/1999/xhtml", "style");
      style.id = "rustv-content-transparency-style";
      style.textContent = [
        ":root {",
        "  --tabpanel-background-color: transparent !important;",
        "  --content-backstop: transparent !important;",
        "}",
        "body, #browser, #appcontent, #tabbrowser-tabbox, #tabbrowser-tabpanels, .browserContainer, browser {",
        "  background: transparent !important;",
        "  background-color: transparent !important;",
        "  background-image: none !important;",
        "}",
        "#tabbrowser-tabpanels { background: transparent !important; }",
        "#navigator-toolbox, #titlebar, #TabsToolbar, #nav-bar, #PersonalToolbar, #toolbar-menubar {",
        "  background-color: var(--toolbar-bgcolor, -moz-Dialog) !important;",
        "  background-image: var(--toolbar-bgimage, none) !important;",
        "  opacity: 1 !important;",
        "}"
      ].join("\n");
      doc.documentElement.appendChild(style);
    }

    function installInWindow(win) {
      if (!win || win.closed || !win.gBrowser || !win.document) return;
      var doc = win.document;
      if (doc.getElementById("rustv-opacity-button")) {
        applyToWindow(win, readOpacity());
        return;
      }

      var nav = doc.getElementById("nav-bar-customization-target");
      if (!nav) return;

      addContentTransparencyStyle(doc);

      var button = doc.createXULElement("toolbarbutton");
      button.id = "rustv-opacity-button";
      button.setAttribute("class", "toolbarbutton-1 chromeclass-toolbar-additional");
      button.setAttribute("label", "Прозрачность");
      button.setAttribute("tooltiptext", "Прозрачность содержимого страниц — верхняя панель не меняется");
      button.setAttribute("removable", "true");
      button.setAttribute("type", "button");
      button.style.minWidth = "96px";

      var panel = doc.createXULElement("panel");
      panel.id = "rustv-opacity-panel";
      panel.setAttribute("type", "arrow");
      panel.setAttribute("noautofocus", "true");
      panel.setAttribute("orient", "vertical");
      panel.style.padding = "12px";
      panel.style.minWidth = "260px";
      panel.style.color = "var(--arrowpanel-color)";
      panel.style.backgroundColor = "var(--arrowpanel-background)";

      var title = doc.createXULElement("label");
      title.setAttribute("value", "Прозрачность содержимого");
      title.style.fontWeight = "600";

      var valueLabel = doc.createXULElement("label");
      valueLabel.style.marginTop = "4px";

      var slider = doc.createXULElement("scale");
      slider.setAttribute("orient", "horizontal");
      slider.setAttribute("min", String(MIN_OPACITY));
      slider.setAttribute("max", String(MAX_OPACITY));
      slider.setAttribute("flex", "1");
      slider.style.width = "230px";

      var hint = doc.createXULElement("label");
      hint.setAttribute("value", "30% — сильнее видно фон · 100% — обычный вид");
      hint.style.marginTop = "5px";
      hint.style.opacity = "0.75";

      panel.appendChild(title);
      panel.appendChild(valueLabel);
      panel.appendChild(slider);
      panel.appendChild(hint);

      var popupSet = doc.getElementById("mainPopupSet") || doc.documentElement;
      popupSet.appendChild(panel);

      function update(value) {
        var opacity = clampOpacity(value);
        slider.value = String(opacity);
        valueLabel.setAttribute("value", opacity + "%");
        Services.prefs.setIntPref(PREF_NAME, opacity);
        applyToAllWindows(opacity);
      }

      slider.addEventListener("input", function () { update(slider.value); });
      slider.addEventListener("change", function () { update(slider.value); });
      button.addEventListener("command", function () {
        var opacity = readOpacity();
        slider.value = String(opacity);
        valueLabel.setAttribute("value", opacity + "%");
        panel.openPopup(button, "after_start");
      });

      var urlbar = doc.getElementById("urlbar-container");
      if (urlbar && urlbar.parentNode === nav) {
        nav.insertBefore(button, urlbar.nextSibling);
      } else {
        nav.appendChild(button);
      }

      win.gBrowser.tabContainer.addEventListener("TabOpen", function () {
        win.setTimeout(function () { applyToWindow(win, readOpacity()); }, 0);
      });
      win.gBrowser.tabContainer.addEventListener("TabSelect", function () {
        applyToWindow(win, readOpacity());
      });

      update(readOpacity());
    }

    var startupObserver = {
      observe: function (subject, topic) {
        if (topic === "browser-delayed-startup-finished") {
          installInWindow(subject);
        }
      }
    };
    Services.obs.addObserver(startupObserver, "browser-delayed-startup-finished");

    var windows = Services.wm.getEnumerator("navigator:browser");
    while (windows.hasMoreElements()) {
      var win = windows.getNext();
      if (win.gBrowser) installInWindow(win);
    }
  } catch (error) {
    try {
      var consoleService = Cc["@mozilla.org/consoleservice;1"].getService(Ci.nsIConsoleService);
      consoleService.logStringMessage("[RustV] Transparency UI failed: " + error);
    } catch (_) {}
  }
})();
