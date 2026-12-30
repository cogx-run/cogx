<script setup lang="ts">
// 通用说明书渲染：清理后写入 Shadow DOM 隔离渲染，链接统一新窗口打开。

import { onMounted, ref, watch } from "vue";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";
import { README_SHADOW_STYLE } from "@src/control/components/readme-style";

const props = defineProps<{ readme: PluginReadme | null }>();

const host = ref<HTMLElement | null>(null);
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

// 渲染正文：整体写入 Shadow DOM，链接统一新窗口打开。
function paint(): void {
  const shadow = ensureShadow();
  if (shadow === null) {
    return;
  }
  if (props.readme === null) {
    shadow.innerHTML = "";
    return;
  }
  shadow.innerHTML = `<style>${README_SHADOW_STYLE}</style><div class="readme">${renderReadmeHtml(props.readme)}</div>`;
  const links = shadow.querySelectorAll("a");
  for (const link of Array.from(links)) {
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noreferrer noopener");
  }
}

watch(() => props.readme, paint);
onMounted(paint);
</script>

<template>
  <div ref="host" class="cogx-readme-panel"></div>
</template>
