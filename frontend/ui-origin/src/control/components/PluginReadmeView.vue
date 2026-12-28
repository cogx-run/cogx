<script setup lang="ts">
// 插件说明书单屏视图：加载 #cogx-readme 内容，清理后写入 Shadow DOM 隔离渲染。

import { onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@cogx/ui-api";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";
import { README_SHADOW_STYLE } from "@src/control/components/readme-style";
import { Button } from "@src/components/ui/button";
import { Card } from "@src/components/ui/card";

const props = defineProps<{ workspaceId: string; pluginId: string; title: string }>();
const emit = defineEmits<{ close: [] }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const host = ref<HTMLElement | null>(null);
const status = ref<"loading" | "ready" | "empty" | "error">("loading");
const message = ref<string | null>(null);
let shadowRoot: ShadowRoot | null = null;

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
  shadow.innerHTML = `<style>${README_SHADOW_STYLE}</style><div class="readme">${html}</div>`;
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
  <div
    class="cogx-plugin-readme-view fixed inset-0 z-50 flex items-center justify-center bg-foreground/40 p-6"
  >
    <Card
      bem="cogx-plugin-readme-view__card"
      class="max-h-[85vh] w-full max-w-3xl gap-0 overflow-hidden rounded-lg py-0 shadow-xl"
    >
      <header
        class="cogx-plugin-readme-view__header flex shrink-0 items-center justify-between border-b border-border px-4 py-3"
      >
        <div class="cogx-plugin-readme-view__heading flex min-w-0 flex-col">
          <h2 class="cogx-plugin-readme-view__title truncate text-sm font-semibold text-foreground">
            {{ t("pluginReadme.title", { title }) }}
          </h2>
          <span
            class="cogx-plugin-readme-view__plugin-id cogx-selectable truncate text-xs text-muted-foreground"
            >{{ pluginId }}</span
          >
        </div>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-plugin-readme-view__close-button"
          @click="emit('close')"
        >
          {{ t("pluginReadme.close") }}
        </Button>
      </header>
      <div class="cogx-plugin-readme-view__body min-h-[18rem] flex-1 overflow-y-auto px-6 py-4">
        <p
          v-if="status === 'loading'"
          class="cogx-plugin-readme-view__loading text-xs text-muted-foreground"
        >
          {{ t("pluginReadme.loading") }}
        </p>
        <p
          v-else-if="status === 'empty'"
          class="cogx-plugin-readme-view__empty text-xs text-muted-foreground"
        >
          {{ t("pluginReadme.empty") }}
        </p>
        <p
          v-else-if="status === 'error'"
          class="cogx-plugin-readme-view__error cogx-selectable text-xs text-destructive"
        >
          {{ message }}
        </p>
        <div
          ref="host"
          class="cogx-plugin-readme-view__content"
          :class="status === 'ready' ? '' : 'hidden'"
        ></div>
      </div>
    </Card>
  </div>
</template>
