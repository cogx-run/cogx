// 剪贴板 HTML 标题读取与组合：UI 负责读取/改写标题，Rust 只负责落盘与规则校验。

// 规范化 JSONC：去掉注释与尾逗号，并给无引号键名补引号，便于解析 #cogx-meta。
function normalizeJsonc(input: string): string {
  let output = "";
  let expectKey = false;
  let index = 0;
  while (index < input.length) {
    const current = input[index];
    if (current === '"') {
      output += current;
      index += 1;
      while (index < input.length) {
        const ch = input[index];
        output += ch;
        index += 1;
        if (ch === "\\" && index < input.length) {
          output += input[index];
          index += 1;
          continue;
        }
        if (ch === '"') {
          break;
        }
      }
      expectKey = false;
      continue;
    }
    if (current === "/" && input[index + 1] === "/") {
      index += 2;
      while (index < input.length && input[index] !== "\n") {
        index += 1;
      }
      continue;
    }
    if (current === "/" && input[index + 1] === "*") {
      index += 2;
      while (index + 1 < input.length && !(input[index] === "*" && input[index + 1] === "/")) {
        index += 1;
      }
      index = Math.min(index + 2, input.length);
      continue;
    }
    if (/\s/.test(current)) {
      output += current;
      index += 1;
      continue;
    }
    if (current === "{" || current === "[" || current === "}" || current === "]") {
      expectKey = current === "{";
      output += current;
      index += 1;
      continue;
    }
    if (current === ":") {
      expectKey = false;
      output += current;
      index += 1;
      continue;
    }
    if (current === ",") {
      let next = index + 1;
      while (next < input.length && /\s/.test(input[next])) {
        next += 1;
      }
      if (input[next] === "}" || input[next] === "]") {
        index += 1;
        continue;
      }
      output += ",";
      expectKey = true;
      index += 1;
      continue;
    }
    if (expectKey && /[A-Za-z_$]/.test(current)) {
      let end = index + 1;
      while (end < input.length && /[A-Za-z0-9_$]/.test(input[end])) {
        end += 1;
      }
      output += `"${input.slice(index, end)}"`;
      expectKey = false;
      index = end;
      continue;
    }
    output += current;
    index += 1;
  }
  return output;
}

// 转义 HTML 文本，避免用户编辑标题里的特殊字符破坏文档结构。
function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

// 定位 #cogx-meta 脚本块，返回内容起止下标。
function findMetaScript(
  html: string,
): { start: number; end: number; contentStart: number; contentEnd: number } | null {
  const pattern = /<script\b[^>]*\sid\s*=\s*["']?cogx-meta["']?[^>]*>([\s\S]*?)<\/script>/i;
  const match = pattern.exec(html);
  if (match === null) {
    return null;
  }
  const contentEnd = match.index + match[0].length - "</script>".length;
  return {
    start: match.index,
    end: match.index + match[0].length,
    contentStart: match.index + match[0].indexOf(match[1]),
    contentEnd,
  };
}

// 解析 #cogx-meta 的 JSONC 对象；缺失或解析失败返回 null。
function parseMetaObject(html: string): Record<string, unknown> | null {
  const block = findMetaScript(html);
  if (block === null) {
    return null;
  }
  const raw = html.slice(block.contentStart, block.contentEnd).replace(/^\uFEFF/, "");
  try {
    const parsed: unknown = JSON.parse(normalizeJsonc(raw));
    if (typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)) {
      return parsed as Record<string, unknown>;
    }
  } catch {
    return null;
  }
  return null;
}

// 从粘贴的 HTML 读取标题：优先 #cogx-meta.title，其次 <title>，都没有返回空串。
export function readClipboardTitle(html: string): string {
  const meta = parseMetaObject(html);
  if (meta !== null && typeof meta["title"] === "string" && meta["title"].trim().length > 0) {
    return meta["title"].trim();
  }
  const match = /<title\b[^>]*>([\s\S]*?)<\/title>/i.exec(html);
  if (match === null) {
    return "";
  }
  return match[1].replace(/<[^>]*>/g, "").trim();
}

// 把用户编辑后的标题写回 HTML：更新 #cogx-meta.title 与 <title>，使插件元数据使用该标题。
export function composeClipboardHtml(html: string, title: string): string {
  const trimmed = title.trim();
  if (trimmed.length === 0) {
    return html;
  }
  let result = html;
  const meta = parseMetaObject(result);
  if (meta !== null) {
    meta["title"] = trimmed;
    const block = findMetaScript(result);
    if (block !== null) {
      const serialized = JSON.stringify(meta).replace(/</g, "\\u003c");
      result = `${result.slice(0, block.contentStart)}\n${serialized}\n${result.slice(block.contentEnd)}`;
    }
  }
  const titleTag = /<title\b[^>]*>[\s\S]*?<\/title>/i.exec(result);
  if (titleTag !== null) {
    result = `${result.slice(0, titleTag.index)}<title>${escapeHtml(trimmed)}</title>${result.slice(titleTag.index + titleTag[0].length)}`;
    return result;
  }
  const headTag = /<head\b[^>]*>/i.exec(result);
  if (headTag !== null) {
    const insertAt = headTag.index + headTag[0].length;
    result = `${result.slice(0, insertAt)}<title>${escapeHtml(trimmed)}</title>${result.slice(insertAt)}`;
    return result;
  }
  return `<title>${escapeHtml(trimmed)}</title>${result}`;
}

// 清理文件名基名：去掉空白、路径分隔符与控制字符，空结果返回空串由调用方兜底。
export function sanitizeClipboardFileBase(value: string): string {
  const replaced = value.trim().replace(/[\\/]/g, "-");
  let output = "";
  for (const ch of replaced) {
    const code = ch.charCodeAt(0);
    if (code < 0x20 || code === 0x7f) {
      continue;
    }
    output += ch;
  }
  return output;
}
