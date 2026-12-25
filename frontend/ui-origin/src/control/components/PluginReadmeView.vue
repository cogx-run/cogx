<script setup lang="ts">
// 插件说明书单屏视图：加载 #cogx-readme 内容，清理后写入 Shadow DOM 隔离渲染。

import { onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@cogx/ui-api";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";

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
  .readme { color: #1e293b; font-size: 13px; line-height: 1.7; word-break: break-word; }
  .readme h1 { font-size: 18px; font-weight: 600; margin: 0 0 12px; }
  .readme h2 { font-size: 15px; font-weight: 600; margin: 18px 0 8px; }
  .readme h3 { font-size: 14px; font-weight: 600; margin: 14px 0 6px; }
  .readme p { margin: 0 0 10px; }
  .readme ul, .readme ol { margin: 0 0 10px; padding-left: 20px; }
  .readme li { margin: 2px 0; }
  .readme code { background: #f1f5f9; border-radius: 4px; padding: 1px 4px; font-size: 12px; }
  .readme pre { background: #0f172a; color: #e2e8f0; padding: 12px; border-radius: 8px; overflow: auto; }
  .readme pre code { background: transparent; color: inherit; padding: 0; }
  .readme a { color: #0284c7; text-decoration: underline; }
  .readme table { border-collapse: collapse; margin: 0 0 12px; }
  .readme th, .readme td { border: 1px solid #cbd5e1; padding: 4px 8px; }
  .readme blockquote { border-left: 3px solid #cbd5e1; margin: 0 0 10px; padding-left: 10px; color: #475569; }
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
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-6">
    <div
      class="flex max-h-[85vh] w-full max-w-3xl flex-col rounded-lg border border-slate-200 bg-white shadow-xl"
    >
      <header
        class="flex shrink-0 items-center justify-between border-b border-slate-200 px-4 py-3"
      >
        <div class="flex min-w-0 flex-col">
          <h2 class="truncate text-sm font-semibold text-slate-900">
            {{ t("pluginReadme.title", { title }) }}
          </h2>
          <span class="truncate text-[11px] text-slate-500">{{ pluginId }}</span>
        </div>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="emit('close')"
        >
          {{ t("pluginReadme.close") }}
        </button>
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto px-6 py-4">
        <p v-if="status === 'loading'" class="text-xs text-slate-400">
          {{ t("pluginReadme.loading") }}
        </p>
        <p v-else-if="status === 'empty'" class="text-xs text-slate-400">
          {{ t("pluginReadme.empty") }}
        </p>
        <p v-else-if="status === 'error'" class="text-xs text-rose-600">{{ message }}</p>
        <div ref="host" :class="status === 'ready' ? '' : 'hidden'"></div>
      </div>
    </div>
  </div>
</template>
