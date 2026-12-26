<script setup lang="ts">
// 插件说明书单屏视图：加载 #cogx-readme 内容，清理后写入 Shadow DOM 隔离渲染。

import { onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@cogx/ui-api";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";
import { Button } from "@src/components/ui/button";
import { Card } from "@src/components/ui/card";
import { Skeleton } from "@src/components/ui/skeleton";

const props = defineProps<{ workspaceId: string; pluginId: string; title: string }>();
const emit = defineEmits<{ close: [] }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const host = ref<HTMLElement | null>(null);
const status = ref<"loading" | "ready" | "empty" | "error">("loading");
const message = ref<string | null>(null);
let shadowRoot: ShadowRoot | null = null;

const shadowStyle = `
  :host { display: block; }
  .readme { color: var(--foreground); font-size: var(--font-size-sm); line-height: 1.7; word-break: break-word; user-select: text; -webkit-user-select: text; }
  .readme h1 { font-size: var(--font-size-lg); font-weight: 600; margin: 0 0 12px; }
  .readme h2 { font-size: var(--font-size-base); font-weight: 600; margin: 18px 0 8px; }
  .readme h3 { font-size: var(--font-size-sm); font-weight: 600; margin: 14px 0 6px; }
  .readme p { margin: 0 0 10px; }
  .readme ul, .readme ol { margin: 0 0 10px; padding-left: 20px; }
  .readme li { margin: 2px 0; }
  .readme code { background: var(--muted); border-radius: var(--radius-sm); padding: 1px 4px; font-size: var(--font-size-xs); }
  .readme pre { background: var(--muted); color: var(--foreground); padding: 12px; border-radius: var(--radius-md); overflow: auto; }
  .readme pre code { background: transparent; color: inherit; padding: 0; }
  .readme a { color: var(--primary); text-decoration: underline; }
  .readme table { border-collapse: collapse; margin: 0 0 12px; }
  .readme th, .readme td { border: 1px solid var(--border); padding: 4px 8px; }
  .readme blockquote { border-left: 3px solid var(--border); margin: 0 0 10px; padding-left: 10px; color: var(--muted-foreground); }
  .readme img { max-width: 100%; }
`;

// 确保宿主节点只创建一次 ShadowRoot。
function ensureShadow(): ShadowRoot | null {
  if (shadowRoot !== null) {
    return shadowRoot;
  }
  if (host.value === null) {
    return null;
  }
  shadowRoot = host.value.attachShadow({ mode: "open" });
  return shadowRoot;
}

// 渲染正文：整体写入 Shadow DOM，链接统一新窗口打开，防止控制中心被导航离开。
function paint(html: string): void {
  const shadow = ensureShadow();
  if (shadow === null) {
    return;
  }
  shadow.innerHTML = `<style>${shadowStyle}</style><div class="readme">${html}</div>`;
  const links = shadow.querySelectorAll("a");
  for (const link of Array.from(links)) {
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noreferrer noopener");
  }
}

async function load(): Promise<void> {
  status.value = "loading";
  message.value = null;
  try {
    const detail = await api.plugin.detail({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
    });
    if (detail.readme === null) {
      status.value = "empty";
      return;
    }
    paint(renderReadmeHtml(detail.readme));
    status.value = "ready";
  } catch (error) {
    status.value = "error";
    message.value = errorMessage(error);
  }
}

watch(
  () => [props.workspaceId, props.pluginId],
  () => {
    void load();
  },
);

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-foreground/40 p-6">
    <Card class="max-h-[85vh] w-full max-w-3xl gap-0 overflow-hidden rounded-lg py-0 shadow-xl">
      <header class="flex shrink-0 items-center justify-between border-b border-border px-4 py-3">
        <div class="flex min-w-0 flex-col">
          <h2 class="truncate text-sm font-semibold text-foreground">
            {{ t("pluginReadme.title", { title }) }}
          </h2>
          <span class="cogx-selectable truncate text-xs text-muted-foreground">{{ pluginId }}</span>
        </div>
        <Button variant="outline" size="sm" @click="emit('close')">
          {{ t("pluginReadme.close") }}
        </Button>
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        <div v-if="status === 'loading'" class="flex flex-col gap-2">
          <Skeleton class="h-4 w-2/3" />
          <Skeleton class="h-4 w-full" />
          <Skeleton class="h-4 w-4/5" />
        </div>
        <p v-else-if="status === 'empty'" class="text-xs text-muted-foreground">
          {{ t("pluginReadme.empty") }}
        </p>
        <p v-else-if="status === 'error'" class="text-xs text-destructive">{{ message }}</p>
        <div ref="host" :class="status === 'ready' ? '' : 'hidden'"></div>
      </div>
    </Card>
  </div>
</template>
