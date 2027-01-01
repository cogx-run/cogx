// 跨端组合键辅助：规范文本解析、归一化与 DOM 键盘事件匹配。
// 规范格式与 Rust `crates/core/src/shortcut.rs` 保持一致：Mod / Ctrl / Alt / Shift + 主键。

export interface ParsedAccelerator {
  mod: boolean;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

const KEY_BY_CODE: Record<string, string> = {
  Tab: "Tab",
  Enter: "Enter",
  NumpadEnter: "Enter",
  Space: "Space",
  Escape: "Escape",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Comma: "Comma",
  Period: "Period",
  Slash: "Slash",
  Semicolon: "Semicolon",
  Quote: "Quote",
  BracketLeft: "BracketLeft",
  BracketRight: "BracketRight",
  Backslash: "Backslash",
  Minus: "Minus",
  Equal: "Equal",
  Backquote: "Backquote",
};

const MODIFIER_CODES = new Set([
  "MetaLeft",
  "MetaRight",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
]);

// 键名别名表须与 Rust `crates/core/src/shortcut.rs::normalize_key` 保持一致，漂移由单测兜底。
const NAMED_KEYS: Record<string, string> = {
  tab: "Tab",
  enter: "Enter",
  return: "Enter",
  space: "Space",
  spacebar: "Space",
  escape: "Escape",
  esc: "Escape",
  backspace: "Backspace",
  delete: "Delete",
  del: "Delete",
  insert: "Insert",
  ins: "Insert",
  home: "Home",
  end: "End",
  pageup: "PageUp",
  pgup: "PageUp",
  pagedown: "PageDown",
  pgdn: "PageDown",
  up: "Up",
  arrowup: "Up",
  down: "Down",
  arrowdown: "Down",
  left: "Left",
  arrowleft: "Left",
  right: "Right",
  arrowright: "Right",
  comma: "Comma",
  period: "Period",
  dot: "Period",
  slash: "Slash",
  semicolon: "Semicolon",
  quote: "Quote",
  bracketleft: "BracketLeft",
  bracketright: "BracketRight",
  backslash: "Backslash",
  minus: "Minus",
  equal: "Equal",
  backquote: "Backquote",
};

// 归一化主键名；无法识别返回 null。
export function normalizeKey(raw: string): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return null;
  }
  const upper = trimmed.toUpperCase();
  if (upper.length === 1 && /[A-Z0-9]/.test(upper)) {
    return upper;
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(upper)) {
    return upper;
  }
  const named = NAMED_KEYS[trimmed.toLowerCase()];
  return named ?? null;
}

// 解析组合键文本；非法文本返回 null。
export function parseAccelerator(raw: string): ParsedAccelerator | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0 || trimmed.length > 48) {
    return null;
  }
  const parts = trimmed.split("+").map((part) => part.trim());
  if (parts.some((part) => part.length === 0)) {
    return null;
  }
  const keyRaw = parts.pop() ?? "";
  const key = normalizeKey(keyRaw);
  if (key === null) {
    return null;
  }
  let mod = false;
  let ctrl = false;
  let alt = false;
  let shift = false;
  for (const rawModifier of parts) {
    const lowered = rawModifier.toLowerCase();
    if (
      ["mod", "cmdorctrl", "commandorcontrol", "cmd", "command", "meta", "super"].includes(lowered)
    ) {
      if (mod) {
        return null;
      }
      mod = true;
    } else if (lowered === "ctrl" || lowered === "control") {
      if (ctrl) {
        return null;
      }
      ctrl = true;
    } else if (lowered === "alt" || lowered === "option") {
      if (alt) {
        return null;
      }
      alt = true;
    } else if (lowered === "shift") {
      if (shift) {
        return null;
      }
      shift = true;
    } else {
      return null;
    }
  }
  return { mod, ctrl, alt, shift, key };
}

// 归一化组合键文本；无法解析返回 null。
export function normalizeAccelerator(raw: string): string | null {
  const parsed = parseAccelerator(raw);
  if (parsed === null) {
    return null;
  }
  const tokens: string[] = [];
  if (parsed.mod) {
    tokens.push("Mod");
  }
  if (parsed.ctrl) {
    tokens.push("Ctrl");
  }
  if (parsed.alt) {
    tokens.push("Alt");
  }
  if (parsed.shift) {
    tokens.push("Shift");
  }
  tokens.push(parsed.key);
  return tokens.join("+");
}

// 当前是否 macOS 平台：Mod 映射为 Command，其它平台映射为 Control。
export function isMacPlatform(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  return /Mac|iPhone|iPad/i.test(navigator.platform);
}

// 从键盘事件的主键取规范键名。
function keyFromEvent(event: KeyboardEvent): string | null {
  const code = event.code ?? "";
  if (code.startsWith("Key") && code.length === 4) {
    return code.slice(3).toUpperCase();
  }
  if (code.startsWith("Digit") && code.length === 6) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    return code;
  }
  const mapped = KEY_BY_CODE[code];
  if (mapped !== undefined) {
    return mapped;
  }
  if (typeof event.key === "string") {
    return normalizeKey(event.key);
  }
  return null;
}

// 由键盘事件生成规范组合键；仅按修饰键或取不到主键时返回 null。
export function acceleratorFromEvent(event: KeyboardEvent, mac = isMacPlatform()): string | null {
  if (MODIFIER_CODES.has(event.code) || event.isComposing) {
    return null;
  }
  const key = keyFromEvent(event);
  if (key === null) {
    return null;
  }
  const tokens: string[] = [];
  if (mac) {
    if (event.metaKey) {
      tokens.push("Mod");
    }
    if (event.ctrlKey) {
      tokens.push("Ctrl");
    }
  } else if (event.ctrlKey) {
    tokens.push("Mod");
  }
  if (event.altKey) {
    tokens.push("Alt");
  }
  if (event.shiftKey) {
    tokens.push("Shift");
  }
  tokens.push(key);
  return tokens.join("+");
}

// 判断键盘事件是否命中规范组合键：修饰键精确匹配，主键一致。
export function acceleratorMatchesEvent(
  accelerator: string,
  event: KeyboardEvent,
  mac = isMacPlatform(),
): boolean {
  const parsed = parseAccelerator(accelerator);
  if (parsed === null) {
    return false;
  }
  const key = keyFromEvent(event);
  if (key === null || key !== parsed.key) {
    return false;
  }
  const wantMeta = mac && parsed.mod;
  const wantCtrl = mac ? parsed.ctrl : parsed.mod || parsed.ctrl;
  const hasMeta = mac ? event.metaKey : false;
  const hasCtrl = event.ctrlKey;
  return (
    hasMeta === wantMeta &&
    hasCtrl === wantCtrl &&
    event.altKey === parsed.alt &&
    event.shiftKey === parsed.shift
  );
}

// 面向界面的显示文本：macOS 把 Mod 显示为 Cmd，其它平台显示为 Ctrl。
export function formatAccelerator(accelerator: string, mac = isMacPlatform()): string {
  return accelerator
    .split("+")
    .map((token) => {
      if (token === "Mod") {
        return mac ? "Cmd" : "Ctrl";
      }
      if (token === "Ctrl") {
        return "Ctrl";
      }
      return token;
    })
    .join("+");
}
