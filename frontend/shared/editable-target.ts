// 快捷键目标判断：区分当前焦点是否落在输入或可编辑区域。

const EDITABLE_TAGS = new Set(["INPUT", "TEXTAREA", "SELECT"]);

/// 判断事件目标是否位于输入或可编辑区域；非元素或无 DOM 环境返回 false。
export function isEditableTarget(target: EventTarget | null): boolean {
  if (typeof HTMLElement === "undefined" || !(target instanceof HTMLElement)) {
    return false;
  }
  if (target.isContentEditable) {
    return true;
  }
  if (EDITABLE_TAGS.has(target.tagName)) {
    return true;
  }
  return target.closest('[contenteditable="true"]') !== null;
}
