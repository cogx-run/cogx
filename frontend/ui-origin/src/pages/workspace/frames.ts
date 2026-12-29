// 工作区主窗的视口容器管理：插件 iframe 池负责懒创建、保活回收与移除。

import type { PluginViewModel } from "@src/ui/plugin-model";
import { DockKeepalive } from "@src/pages/workspace/keepalive";

/// 视口容器集合：一个 viewport 对应一组插件 iframe。
export class WorkspaceFrames {
  private readonly frames = new Map<string, HTMLIFrameElement>();
  private readonly keepalive = new DockKeepalive();

  constructor(private readonly viewport: HTMLElement) {}

  /// 取指定插件的 iframe；尚未创建返回 undefined。
  frame(pluginId: string): HTMLIFrameElement | undefined {
    return this.frames.get(pluginId);
  }

  /// 当前已创建的插件 iframe 标识列表。
  pluginIds(): string[] {
    return Array.from(this.frames.keys());
  }

  /// 移除指定插件的 iframe 并清掉保活记录。
  removeFrame(pluginId: string): void {
    const frame = this.frames.get(pluginId);
    if (frame !== undefined) {
      frame.remove();
      this.frames.delete(pluginId);
    }
    this.keepalive.remove(pluginId);
  }

  /// 懒创建或复用普通插件视图 iframe；启动代次变化时重建页面，超出保活上限回收最久未用的非当前页。
  mountPluginFrame(plugin: PluginViewModel, activePluginId: string | null): void {
    const existing = this.frames.get(plugin.plugin_id);
    if (existing !== undefined) {
      if (existing.dataset["launchId"] === String(plugin.launch_id)) {
        existing.title = plugin.title;
        this.keepalive.touch(plugin.plugin_id);
        return;
      }
      // 重启或形态切换后令牌保留、代次变化：重建 iframe 让新页面重新完成 ready 握手。
      this.removeFrame(plugin.plugin_id);
    }
    this.createFrame(plugin);
    this.keepalive.touch(plugin.plugin_id);
    const evicted = this.keepalive.pickEviction(activePluginId);
    if (evicted !== null) {
      this.removeFrame(evicted);
    }
  }

  // 创建新的插件 iframe 并挂到视口，默认隐藏等待激活。
  private createFrame(plugin: PluginViewModel): HTMLIFrameElement {
    const frame = document.createElement("iframe");
    frame.className = "absolute inset-0 h-full w-full border-0 bg-card";
    frame.title = plugin.title;
    frame.dataset["pluginId"] = plugin.plugin_id;
    frame.dataset["launchId"] = String(plugin.launch_id);
    frame.src = `http://${plugin.domain}:${window.location.port}/`;
    frame.style.display = "none";
    this.viewport.appendChild(frame);
    this.frames.set(plugin.plugin_id, frame);
    return frame;
  }
}
