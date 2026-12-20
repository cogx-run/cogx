// 内置导航栏脚本：由注入管理器包装执行，通过 ctx 获取宿主节点并注册清理。
// 一般插件只显示按钮胶囊；Weblet 额外显示完整地址栏与复制按钮。

(function () {
  const ADDRESS_MAX_LENGTH = 48;
  const COPY_FEEDBACK_MS = 1500;
  const MAX_HISTORY_ENTRIES = 50;

  const searchRoot = ctx.root || ctx.host;
  if (!searchRoot) {
    return;
  }
  const root = searchRoot.querySelector("[data-cogx-navbar]");
  if (!root) {
    return;
  }

  const cogx = window.cogx;
  const pluginId = (cogx && cogx.instance && cogx.instance.pluginId) || "unknown";
  const weblet = cogx && cogx.meta && cogx.meta.weblet ? cogx.meta.weblet : null;
  const isWeblet = weblet !== null;
  const homeUrl = isWeblet && weblet.url ? weblet.url : `${window.location.origin}/`;

  const capsule = root.querySelector("[data-cogx-navbar-capsule]");
  const backButton = root.querySelector('[data-cogx-navbar-action="back"]');
  const forwardButton = root.querySelector('[data-cogx-navbar-action="forward"]');
  const reloadButton = root.querySelector('[data-cogx-navbar-action="reload"]');
  const homeButton = root.querySelector('[data-cogx-navbar-action="home"]');
  const collapseButton = root.querySelector('[data-cogx-navbar-action="collapse"]');
  const addressRow = root.querySelector("[data-cogx-navbar-address-row]");
  const addressText = root.querySelector("[data-cogx-navbar-address]");
  const copyButton = root.querySelector('[data-cogx-navbar-action="copy"]');
  const ball = root.querySelector('[data-cogx-navbar-action="expand"]');
  if (
    !capsule ||
    !backButton ||
    !forwardButton ||
    !reloadButton ||
    !homeButton ||
    !collapseButton
  ) {
    return;
  }

  let destroyed = false;
  let copyResetTimer = null;
  let addressVisible = window.location.href;

  function truncateMiddle(text, maxLength) {
    const characters = Array.from(text);
    if (maxLength <= 0) {
      return "";
    }
    if (characters.length <= maxLength) {
      return text;
    }
    if (maxLength === 1) {
      return "…";
    }
    const keep = maxLength - 1;
    const headLength = Math.ceil(keep / 2);
    const tailLength = keep - headLength;
    const head = characters.slice(0, headLength).join("");
    const tail = tailLength > 0 ? characters.slice(characters.length - tailLength).join("") : "";
    return `${head}…${tail}`;
  }

  function parseStoredHistory(raw) {
    try {
      const parsed = JSON.parse(raw);
      if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
        return null;
      }
      if (!Array.isArray(parsed.entries) || typeof parsed.index !== "number") {
        return null;
      }
      const parsedEntries = [];
      for (let i = 0; i < parsed.entries.length; i += 1) {
        if (typeof parsed.entries[i] === "string") {
          parsedEntries.push(parsed.entries[i]);
        }
      }
      if (parsedEntries.length === 0) {
        return null;
      }
      const parsedIndex = Math.max(0, Math.min(Math.trunc(parsed.index), parsedEntries.length - 1));
      return { entries: parsedEntries, index: parsedIndex };
    } catch {
      return null;
    }
  }

  let storage = null;
  try {
    storage = window.sessionStorage || null;
  } catch {
    storage = null;
  }
  const historyKey = `cogx.navbar.history:${pluginId}`;
  const collapsedKey = `cogx.navbar.collapsed:${pluginId}`;

  let entries = [window.location.href];
  let index = 0;

  function saveHistory() {
    if (storage === null) {
      return;
    }
    try {
      storage.setItem(historyKey, JSON.stringify({ entries, index }));
    } catch {
      // 存储被禁用时只保留当前文档会话内的跟踪。
    }
  }

  if (storage !== null) {
    try {
      const rawHistory = storage.getItem(historyKey);
      const stored = rawHistory === null ? null : parseStoredHistory(rawHistory);
      if (stored !== null) {
        entries = stored.entries;
        index = stored.index;
      }
    } catch {
      entries = [window.location.href];
      index = 0;
    }
  }

  function readNavigationType() {
    try {
      const records = window.performance.getEntriesByType("navigation");
      const first = records && records[0];
      if (first && typeof first.type === "string") {
        return first.type;
      }
    } catch {
      // 不支持导航计时 API 时按普通导航处理。
    }
    return "navigate";
  }

  function trimHistory() {
    if (entries.length <= MAX_HISTORY_ENTRIES) {
      return;
    }
    const drop = entries.length - MAX_HISTORY_ENTRIES;
    entries = entries.slice(drop);
    index = Math.max(0, index - drop);
  }

  function resetHistory(url) {
    entries = [url];
    index = 0;
    saveHistory();
  }

  const initialUrl = window.location.href;
  const navigationType = readNavigationType();
  if (navigationType === "reload") {
    if (entries[index] !== initialUrl) {
      entries = entries.slice(0, index);
      entries.push(initialUrl);
    }
  } else if (navigationType === "back_forward") {
    const backCandidate = index > 0 ? entries[index - 1] : undefined;
    const forwardCandidate = index + 1 < entries.length ? entries[index + 1] : undefined;
    if (backCandidate === initialUrl) {
      index -= 1;
    } else if (forwardCandidate === initialUrl) {
      index += 1;
    } else {
      resetHistory(initialUrl);
    }
  } else {
    const isInitialOnly = entries.length === 1 && entries[0] === initialUrl;
    if (!isInitialOnly) {
      if (entries[index] === initialUrl) {
        // 同地址重复导航时不扩展栈。
      } else if (entries[index] === undefined && entries.length === 0) {
        resetHistory(initialUrl);
      } else {
        entries = entries.slice(0, index + 1);
        entries.push(initialUrl);
        index = entries.length - 1;
      }
    }
  }
  trimHistory();
  saveHistory();

  function canGoBack() {
    return index > 0;
  }

  function canGoForward() {
    return index + 1 < entries.length;
  }

  function onHistoryPush(url) {
    entries = entries.slice(0, index + 1);
    entries.push(url);
    index = entries.length - 1;
    trimHistory();
    saveHistory();
  }

  function onHistoryReplace(url) {
    entries[index] = url;
    saveHistory();
  }

  function onHistoryPop(url) {
    const backCandidate = index > 0 ? entries[index - 1] : undefined;
    const forwardCandidate = index + 1 < entries.length ? entries[index + 1] : undefined;
    if (backCandidate === url) {
      index -= 1;
    } else if (forwardCandidate === url) {
      index += 1;
    } else if (entries[index] !== url) {
      entries = entries.slice(0, index + 1);
      entries.push(url);
      index = entries.length - 1;
    }
    trimHistory();
    saveHistory();
  }

  function refreshControls() {
    backButton.disabled = !canGoBack();
    forwardButton.disabled = !canGoForward();
    if (isWeblet && addressRow && addressText) {
      addressRow.hidden = false;
      addressVisible = window.location.href;
      addressText.textContent = truncateMiddle(addressVisible, ADDRESS_MAX_LENGTH);
      addressText.title = addressVisible;
    }
  }

  function applyCollapsed(collapsed) {
    capsule.hidden = collapsed;
    if (ball) {
      ball.hidden = !collapsed;
    }
    if (storage !== null) {
      try {
        storage.setItem(collapsedKey, collapsed ? "1" : "0");
      } catch {
        // 存储不可用时只影响会话恢复。
      }
    }
  }

  let initiallyCollapsed = false;
  if (storage !== null) {
    try {
      initiallyCollapsed = storage.getItem(collapsedKey) === "1";
    } catch {
      initiallyCollapsed = false;
    }
  }
  applyCollapsed(initiallyCollapsed);
  refreshControls();

  function copyToClipboard(text) {
    try {
      const clipboard = window.navigator.clipboard;
      if (!clipboard || typeof clipboard.writeText !== "function") {
        return Promise.resolve(false);
      }
      return clipboard.writeText(text).then(
        () => true,
        () => false,
      );
    } catch {
      return Promise.resolve(false);
    }
  }

  backButton.addEventListener("click", () => {
    if (canGoBack()) {
      window.history.back();
    }
  });
  forwardButton.addEventListener("click", () => {
    if (canGoForward()) {
      window.history.forward();
    }
  });
  reloadButton.addEventListener("click", () => {
    window.location.reload();
  });
  homeButton.addEventListener("click", () => {
    window.location.assign(homeUrl);
  });
  collapseButton.addEventListener("click", () => {
    applyCollapsed(true);
  });
  if (ball) {
    ball.addEventListener("click", () => {
      applyCollapsed(false);
    });
  }
  if (copyButton) {
    copyButton.addEventListener("click", () => {
      if (!isWeblet || copyButton.disabled) {
        return;
      }
      copyToClipboard(addressVisible).then((copied) => {
        if (!copied || destroyed) {
          return;
        }
        copyButton.textContent = "✓";
        copyButton.classList.add("copied");
        copyButton.disabled = true;
        if (copyResetTimer !== null) {
          window.clearTimeout(copyResetTimer);
        }
        copyResetTimer = window.setTimeout(() => {
          copyResetTimer = null;
          if (destroyed) {
            return;
          }
          copyButton.textContent = "复制";
          copyButton.classList.remove("copied");
          copyButton.disabled = false;
        }, COPY_FEEDBACK_MS);
      });
    });
  }

  const originalPushState = window.history.pushState;
  const originalReplaceState = window.history.replaceState;
  window.history.pushState = function (data, unused, url) {
    originalPushState.call(window.history, data, unused, url);
    onHistoryPush(window.location.href);
    refreshControls();
  };
  window.history.replaceState = function (data, unused, url) {
    originalReplaceState.call(window.history, data, unused, url);
    onHistoryReplace(window.location.href);
    refreshControls();
  };
  function onPopState() {
    onHistoryPop(window.location.href);
    refreshControls();
  }
  window.addEventListener("popstate", onPopState);

  function cleanup() {
    destroyed = true;
    if (copyResetTimer !== null) {
      window.clearTimeout(copyResetTimer);
      copyResetTimer = null;
    }
    window.removeEventListener("popstate", onPopState);
    window.history.pushState = originalPushState;
    window.history.replaceState = originalReplaceState;
  }
  if (typeof ctx.onCleanup === "function") {
    ctx.onCleanup(cleanup);
  }
})();
