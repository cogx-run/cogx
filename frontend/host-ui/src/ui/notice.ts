// 提示条组件：各页面共用的错误与状态提示，隐藏时清空文案。

/// 提示条实例：元素由调用方插入目标容器，文案变化统一走 setNotice。
export interface NoticeBar {
  readonly element: HTMLElement;
  setNotice(message: string | null): void;
}

/// 创建提示条：visibleClass 是显示时的完整类名，隐藏时统一使用 hidden 类。
export function createNoticeBar(visibleClass: string): NoticeBar {
  const element = document.createElement("div");
  element.className = "hidden";

  function setNotice(message: string | null): void {
    if (message === null || message.length === 0) {
      element.className = "hidden";
      element.textContent = "";
      return;
    }
    element.className = visibleClass;
    element.textContent = message;
  }

  return { element, setNotice };
}
