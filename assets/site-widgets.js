(() => {
  "use strict";

  const cfg = window.__RUSTV_SITE_WIDGET_SETTINGS__ || {};
  const enabled = cfg.widgets || {};
  const widgetSizes = cfg.widgetSizes && typeof cfg.widgetSizes === "object" ? cfg.widgetSizes : {};
  const siteWidgetPosition = ["toolbar", "right-middle", "top-right"].includes(cfg.siteWidgetPosition)
    ? cfg.siteWidgetPosition : "toolbar";
  const widgetIds = ["clock", "weather", "photo", "todo", "timer", "links"];
  const activeWidgets = widgetIds.filter(id => !!enabled[id]);
  const hostId = "rustv-site-widgets-host";
  if (typeof window.__RUSTV_SITE_WIDGETS_CLEANUP__ === "function") {
    try { window.__RUSTV_SITE_WIDGETS_CLEANUP__(); } catch (_) {}
  }
  const previous = document.getElementById(hostId);
  if (previous) previous.remove();

  if (!cfg.siteWidgetsEnabled || !activeWidgets.length || !/^https?:$/.test(location.protocol)) return;

  const cleanupCallbacks = [];
  const cleanup = () => {
    for (const callback of cleanupCallbacks.splice(0)) {
      try { callback(); } catch (_) {}
    }
    if (window.__RUSTV_SITE_WIDGETS_CLEANUP__ === cleanup) {
      window.__RUSTV_SITE_WIDGETS_CLEANUP__ = null;
    }
    window.__rustvToggleSiteWidgets = null;
  };
  window.__RUSTV_SITE_WIDGETS_CLEANUP__ = cleanup;

  const mount = () => {
    if (!document.documentElement || document.getElementById(hostId)) return;

    const host = document.createElement("div");
    host.id = hostId;
    host.style.cssText = "position:fixed;inset:0 0 0 auto;width:0;height:0;z-index:2147483647;pointer-events:none";
    const shadow = host.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    style.textContent = `
      *{box-sizing:border-box}
      #handle{position:fixed;right:12px;top:12px;width:40px;height:40px;padding:0;border:1px solid #4b5567;border-radius:12px;background:#272d38;color:#edf2fb;display:grid;place-items:center;cursor:pointer;pointer-events:auto;box-shadow:0 5px 18px #0006;opacity:.96;transition:background .16s,border-color .16s,transform .16s,opacity .16s}
      #handle[data-position="right-middle"]{top:50%;transform:translateY(-50%)}
      #handle[data-position="top-right"]{top:12px;transform:none}
      #handle:hover,#handle:focus-visible{background:#39465a;border-color:#8ca7cf;opacity:1;outline:none}
      #handle[hidden]{display:none!important}
      #handle .launcher-grid{width:14px;height:14px;display:grid;grid-template-columns:repeat(2,5px);grid-template-rows:repeat(2,5px);gap:4px;place-content:center}
      #handle .launcher-grid i{display:block;width:5px;height:5px;border-radius:1px;background:currentColor}
      #panel{position:fixed;top:0;right:0;width:var(--rustv-panel-width,310px);max-width:88vw;height:100vh;max-height:100vh;overflow:auto;padding:12px;background:#1d2028;color:#edf0f6;border-left:1px solid #4a5060;box-shadow:-12px 0 34px #0006;pointer-events:auto;transform:translateX(0);transition:transform .22s cubic-bezier(.2,.75,.25,1);font:13px "Segoe UI",Arial,sans-serif;scrollbar-width:thin;scrollbar-color:rgba(155,169,193,.38) transparent;user-select:none;-webkit-user-select:none}
      #panel input,#panel textarea{user-select:text;-webkit-user-select:text}
      #panel::-webkit-scrollbar{width:3px}
      #panel::-webkit-scrollbar-track{background:transparent}
      #panel::-webkit-scrollbar-thumb{background:rgba(155,169,193,.38);border-radius:4px}
      #panel.closed{transform:translateX(100%)}
      #head{display:flex;align-items:center;justify-content:space-between;padding:4px 2px 12px;margin-bottom:10px;border-bottom:1px solid #343946;font-size:15px;font-weight:700}
      .close{display:grid;place-items:center;box-sizing:border-box;border:0;border-radius:8px;background:#303642;color:#cbd2e0;width:30px;height:30px;min-width:30px;padding:0;margin:0;line-height:1;font-family:"Segoe UI Symbol","Segoe UI",sans-serif;font-size:17px;text-align:center;cursor:pointer;}
      #cards{display:flex;flex-direction:column;gap:10px}
      .card{padding:11px;margin:0;border:1px solid #3a414f;border-radius:13px;background:#272c36;min-width:0;max-width:100%;overflow:auto}
      .saved-links{display:flex;flex-wrap:wrap;gap:6px}
      .saved-link{max-width:100%;padding:7px 9px;border:1px solid #434b5a;border-radius:8px;color:#dce5f4;background:#303744;text-decoration:none;font-size:11px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
      .saved-link:hover{background:#3a4556;border-color:#6b85ad}
      .card.dragging{opacity:.48;border-style:dashed}
      .card.drop-target{border-color:#8ca8d3;background:#2b3442}
      .card-head{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:8px}
      .title{font-size:11px;font-weight:700;letter-spacing:.045em;color:#b9c7df;min-width:0}
      .drag{width:27px;height:24px;padding:0;border:0;border-radius:7px;background:transparent;color:#7f8ba1;cursor:grab;font-size:18px;line-height:1;touch-action:none}
      .drag:hover{background:#343c49;color:#e2e8f2}
      .time{font-size:30px;line-height:1.1;font-variant-numeric:tabular-nums;font-weight:650;letter-spacing:-1px}
      .muted{font-size:11px;color:#9ba4b4;margin-top:4px}
      .weather{display:flex;align-items:center;gap:12px}
      .temp{font-size:28px;font-weight:650}
      .photo{width:100%;height:100%;max-height:100%;object-fit:cover;border-radius:9px;display:block}
      .tasks{display:flex;flex-direction:column;gap:6px;max-height:210px;overflow:auto}
      .task{display:flex;align-items:center;gap:7px;padding:7px 8px;border-radius:8px;background:#303641}
      .task span{flex:1;min-width:0;overflow-wrap:anywhere}
      .task.done span{text-decoration:line-through;color:#8791a1}
      .add{display:flex;gap:6px;margin-top:8px}
      .add input,.minutes{min-width:0;flex:1;border:1px solid #454f60;border-radius:8px;background:#191c23;color:#f1f3f7;padding:8px}
      .add button,.action{border:0;border-radius:8px;background:#667fae;color:white;padding:8px 10px;font-weight:600;cursor:pointer}
      .timer-face{font-size:34px;font-variant-numeric:tabular-nums;margin:6px 0 10px;font-weight:650}
      .actions{display:flex;gap:7px;align-items:center;flex-wrap:wrap}
      .action.secondary{background:#414958}
      @media(prefers-reduced-motion:reduce){#panel,#handle{transition:none}}
    `;
    shadow.append(style);

    const handle = document.createElement("button");
    handle.id = "handle";
    handle.type = "button";
    handle.innerHTML = '<span class="launcher-grid" aria-hidden="true"><i></i><i></i><i></i><i></i></span>';
    handle.title = "Открыть виджеты RustV";
    handle.setAttribute("aria-label", "Открыть виджеты");
    handle.dataset.position = siteWidgetPosition;

    const requestedWidths = activeWidgets.map(id => {
      const size = widgetSizes[id] || {};
      const scale = Math.max(0.5, Math.min(5, Number(size.width) || 1));
      return Math.round(280 * scale) + 24;
    });
    const panelWidth = Math.min(Math.round(window.innerWidth * 0.88), Math.max(310, ...requestedWidths));
    const panel = document.createElement("aside");
    panel.id = "panel";
    panel.style.setProperty("--rustv-panel-width", panelWidth + "px");
    panel.classList.add("closed");

    const head = document.createElement("div");
    head.id = "head";
    const heading = document.createElement("span");
    heading.textContent = "Виджеты";
    const close = document.createElement("button");
    close.className = "close";
    close.type = "button";
    close.textContent = "×";
    close.title = "Свернуть панель";
    close.setAttribute("aria-label", "Свернуть панель");
    head.append(heading, close);
    panel.append(head);

    const cards = document.createElement("div");
    cards.id = "cards";
    panel.append(cards);
    const cardContents = new Map();

    const saveOrder = () => {
      const order = Array.from(cards.children)
        .map(card => card.dataset.widgetId)
        .filter(Boolean);
      try {
        localStorage.setItem("rustv-widget-order", JSON.stringify(order));
      } catch (_) {}
      try {
        if (window.chrome && window.chrome.webview) {
          window.chrome.webview.postMessage({
            type: "rustv-site-widget-order",
            payload: { order }
          });
        }
      } catch (_) {}
    };

    const addCard = (id, titleText) => {
      const card = document.createElement("section");
      card.className = "card";
      card.dataset.widgetId = id;
      const size = widgetSizes[id] || {};
      const widthScale = Math.max(0.5, Math.min(5, Number(size.width) || 1));
      const heightScale = Math.max(0.5, Math.min(5, Number(size.height) || 1));
      const baseHeight = ({ clock: 110, weather: 125, photo: 190, todo: 210, timer: 145, links: 160 })[id] || 150;
      const maxCardWidth = Math.max(120, panelWidth - 26);
      card.style.width = Math.min(maxCardWidth, Math.round(280 * widthScale)) + "px";
      card.style.height = Math.max(64, Math.round(baseHeight * heightScale)) + "px";

      const cardHead = document.createElement("header");
      cardHead.className = "card-head";
      const title = document.createElement("div");
      title.className = "title";
      title.textContent = titleText;

      const drag = document.createElement("button");
      drag.className = "drag";
      drag.type = "button";
      drag.textContent = "⠿";
      drag.title = "Перетащить виджет";
      drag.setAttribute("aria-label", "Перетащить виджет");
      drag.draggable = true;
      drag.addEventListener("dragstart", event => {
        card.classList.add("dragging");
        if (event.dataTransfer) {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", id);
        }
      });
      drag.addEventListener("dragend", () => {
        card.classList.remove("dragging");
        shadow.querySelectorAll(".drop-target").forEach(node => node.classList.remove("drop-target"));
        saveOrder();
      });
      card.addEventListener("dragover", event => {
        event.preventDefault();
        if (!card.classList.contains("dragging")) card.classList.add("drop-target");
      });
      card.addEventListener("dragleave", () => card.classList.remove("drop-target"));
      card.addEventListener("drop", event => {
        event.preventDefault();
        card.classList.remove("drop-target");
        const draggedId = event.dataTransfer && event.dataTransfer.getData("text/plain");
        const dragged = Array.from(cards.children).find(node => node.dataset.widgetId === draggedId);
        if (!dragged || dragged === card) return;
        const bounds = card.getBoundingClientRect();
        const insertAfter = event.clientY > bounds.top + bounds.height / 2;
        cards.insertBefore(dragged, insertAfter ? card.nextSibling : card);
        saveOrder();
      });

      cardHead.append(title, drag);
      card.append(cardHead);
      cards.append(card);
      cardContents.set(id, card);
      return card;
    };

    const addText = (parent, className, value) => {
      const element = document.createElement("div");
      element.className = className;
      element.textContent = value;
      parent.append(element);
      return element;
    };

    if (enabled.clock) {
      const card = addCard("clock", "СЕЙЧАС");
      const time = addText(card, "time", "--:--");
      const date = addText(card, "muted", "");
      const timeFormatter = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });
      const dateFormatter = new Intl.DateTimeFormat("ru-RU", { weekday: "long", day: "numeric", month: "long" });
      const update = () => {
        const now = new Date();
        time.textContent = timeFormatter.format(now);
        date.textContent = dateFormatter.format(now);
      };
      update();
      const clockInterval = window.setInterval(update, 15_000);
      cleanupCallbacks.push(() => window.clearInterval(clockInterval));
    }

    if (enabled.weather) {
      const card = addCard("weather", "ПОГОДА · БАКУ");
      const line = document.createElement("div");
      line.className = "weather";
      const temp = addText(line, "temp", "—°");
      const desc = addText(line, "muted", "Загрузка…");
      card.append(line);
      const controller = typeof AbortController === "function" ? new AbortController() : null;
      if (controller) cleanupCallbacks.push(() => controller.abort());
      const timeout = window.setTimeout(() => controller && controller.abort(), 9000);
      cleanupCallbacks.push(() => window.clearTimeout(timeout));
      fetch("https://api.open-meteo.com/v1/forecast?latitude=40.4093&longitude=49.8671&current=temperature_2m,weather_code&timezone=auto", {
        signal: controller ? controller.signal : undefined,
        credentials: "omit"
      })
        .then(response => {
          if (!response.ok) throw new Error("weather");
          return response.json();
        })
        .then(data => {
          const current = data.current || {};
          if (Number.isFinite(current.temperature_2m)) temp.textContent = Math.round(current.temperature_2m) + "°";
          const names = {
            0: "Ясно", 1: "Преимущественно ясно", 2: "Переменная облачность", 3: "Пасмурно",
            45: "Туман", 48: "Туман", 51: "Морось", 61: "Дождь", 63: "Дождь",
            65: "Сильный дождь", 71: "Снег", 73: "Снег", 75: "Снег", 80: "Ливень", 95: "Гроза"
          };
          desc.textContent = names[current.weather_code] || "Погодные условия";
        })
        .catch(() => { desc.textContent = "Погода временно недоступна"; })
        .finally(() => window.clearTimeout(timeout));
    }

    if (enabled.photo && typeof cfg.photoImage === "string" && cfg.photoImage.startsWith("data:image/")) {
      const card = addCard("photo", "ФОТО");
      const image = document.createElement("img");
      image.className = "photo";
      image.alt = "Фото";
      image.src = cfg.photoImage;
      card.append(image);
    }

    if (enabled.todo) {
      const card = addCard("todo", "СПИСОК ДЕЛ");
      const list = document.createElement("div");
      list.className = "tasks";
      card.append(list);
      const tasks = Array.isArray(cfg.tasks)
        ? cfg.tasks.map(item => ({ text: String(item.text || "").slice(0, 140), done: !!item.done })).slice(0, 40)
        : [];

      const saveTasks = () => {
        try {
          if (window.chrome && window.chrome.webview) {
            window.chrome.webview.postMessage({
              type: "rustv-site-widget-tasks",
              payload: { tasks }
            });
          }
        } catch (_) {}
      };

      const renderTasks = () => {
        list.replaceChildren();
        if (!tasks.length) addText(list, "muted", "Пока нет задач");
        tasks.forEach((task, index) => {
          const row = document.createElement("label");
          row.className = "task" + (task.done ? " done" : "");
          const check = document.createElement("input");
          check.type = "checkbox";
          check.checked = task.done;
          check.addEventListener("change", () => {
            task.done = check.checked;
            row.classList.toggle("done", task.done);
            saveTasks();
          });
          const label = document.createElement("span");
          label.textContent = task.text;
          const remove = document.createElement("button");
          remove.type = "button";
          remove.className = "close";
          remove.textContent = "×";
          remove.title = "Удалить";
          remove.addEventListener("click", event => {
            event.preventDefault();
            event.stopPropagation();
            tasks.splice(index, 1);
            renderTasks();
            saveTasks();
          });
          row.append(check, label, remove);
          list.append(row);
        });
      };

      const form = document.createElement("form");
      form.className = "add";
      const input = document.createElement("input");
      input.maxLength = 140;
      input.placeholder = "Новая задача";
      const add = document.createElement("button");
      add.type = "submit";
      add.textContent = "+";
      form.append(input, add);
      form.addEventListener("submit", event => {
        event.preventDefault();
        const text = input.value.trim();
        if (!text || tasks.length >= 40) return;
        tasks.push({ text, done: false });
        input.value = "";
        renderTasks();
        saveTasks();
      });
      card.append(form);
      renderTasks();
    }

    if (enabled.links && Array.isArray(cfg.links) && cfg.links.length) {
      const card = addCard("links", "МОИ ССЫЛКИ");
      const list = document.createElement("div");
      list.className = "saved-links";
      cfg.links.slice(0, 24).forEach(entry => {
        if (!entry || typeof entry.url !== "string" || !/^https?:\/\//i.test(entry.url)) return;
        const link = document.createElement("a");
        link.className = "saved-link";
        link.href = entry.url;
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        link.textContent = String(entry.title || entry.url).slice(0, 60);
        list.append(link);
      });
      card.append(list);
    }

    if (enabled.timer) {
      const card = addCard("timer", "ТАЙМЕР");
      const face = addText(card, "timer-face", "05:00");
      const controls = document.createElement("div");
      controls.className = "actions";
      const minutes = document.createElement("input");
      minutes.className = "minutes";
      minutes.type = "number";
      minutes.min = "1";
      minutes.max = "180";
      minutes.value = "5";
      minutes.setAttribute("aria-label", "Минуты");
      const start = document.createElement("button");
      start.className = "action";
      start.type = "button";
      start.textContent = "Старт";
      const reset = document.createElement("button");
      reset.className = "action secondary";
      reset.type = "button";
      reset.textContent = "Сброс";
      controls.append(minutes, start, reset);
      card.append(controls);

      let seconds = 300;
      let interval = null;
      cleanupCallbacks.push(() => {
        if (interval) window.clearInterval(interval);
        interval = null;
      });
      const paint = () => {
        face.textContent = Math.floor(seconds / 60).toString().padStart(2, "0") + ":" + String(seconds % 60).padStart(2, "0");
      };
      start.addEventListener("click", () => {
        if (interval) {
          clearInterval(interval);
          interval = null;
          start.textContent = "Продолжить";
          return;
        }
        if (seconds <= 0) seconds = Math.max(1, Math.min(180, Number(minutes.value) || 5)) * 60;
        start.textContent = "Пауза";
        interval = window.setInterval(() => {
          seconds = Math.max(0, seconds - 1);
          paint();
          if (!seconds) {
            clearInterval(interval);
            interval = null;
            start.textContent = "Старт";
            face.textContent = "Время!";
          }
        }, 1000);
      });
      minutes.addEventListener("change", () => {
        if (interval) return;
        seconds = Math.max(1, Math.min(180, Number(minutes.value) || 5)) * 60;
        paint();
      });
      reset.addEventListener("click", () => {
        if (interval) clearInterval(interval);
        interval = null;
        seconds = Math.max(1, Math.min(180, Number(minutes.value) || 5)) * 60;
        start.textContent = "Старт";
        paint();
      });
    }

    const storedOrder = (() => {
      if (Array.isArray(cfg.widgetOrder)) return cfg.widgetOrder;
      try {
        const value = JSON.parse(localStorage.getItem("rustv-widget-order") || "[]");
        return Array.isArray(value) ? value : [];
      } catch (_) {
        return [];
      }
    })();
    const order = [...storedOrder, ...activeWidgets].filter((id, index, list) =>
      activeWidgets.includes(id) && list.indexOf(id) === index
    );
    order.forEach(id => {
      const card = cardContents.get(id);
      if (card) cards.append(card);
    });

    const openPanel = () => {
      panel.classList.remove("closed");
      handle.hidden = true;
    };
    const closePanel = () => {
      panel.classList.add("closed");
      handle.hidden = siteWidgetPosition === "toolbar";
      close.blur();
    };
    close.addEventListener("click", closePanel);
    handle.addEventListener("click", openPanel);
    handle.hidden = siteWidgetPosition === "toolbar";

    window.__rustvToggleSiteWidgets = () => {
      if (panel.classList.contains("closed")) openPanel();
      else closePanel();
    };

    shadow.append(handle, panel);
    document.documentElement.append(host);
  };

  if (document.documentElement) mount();
  else {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
    cleanupCallbacks.push(() => document.removeEventListener("DOMContentLoaded", mount));
  }
})();
