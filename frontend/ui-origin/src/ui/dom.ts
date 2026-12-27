// 宿主页面的最小 DOM 工具：创建元素、清空容器与获取挂载根节点。

// 创建带类名和文本的元素，文本一律走 textContent 避免注入。
export function createElement<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (className !== undefined) {
    element.className = className;
  }
  if (text !== undefined) {
    element.textContent = text;
  }
  return element;
}

// 清空容器的全部子节点。
export function clearElement(element: HTMLElement): void {
  while (element.firstChild !== null) {
    element.removeChild(element.firstChild);
  }
}

// 取页面挂载根节点；缺失直接抛错，由入口显示错误详情。
export function requireRoot(): HTMLElement {
  const root = document.getElementById("app");
  if (root === null) {
    throw new Error("missing #app root element");
  }
  return root;
}

// 宿主视口同样屏蔽浏览器默认右键菜单；页面自己的 contextmenu 监听仍能收到事件。
// 自定义右键菜单触发器需要保留未取消状态，否则 reka-ui 等组件会跳过打开。
export function installContextMenuGuard(): void {
  document.addEventListener(
    "contextmenu",
    (event) => {
      const target = event.target;
      if (
        target instanceof Element &&
        target.closest('[data-slot="context-menu-trigger"], [data-allow-context-menu]') !== null
      ) {
        return;
      }
      event.preventDefault();
    },
    true,
  );
}
