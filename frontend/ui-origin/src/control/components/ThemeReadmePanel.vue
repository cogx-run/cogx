<script setup lang="ts">
// 主题 / UI 说明书面板：用 Shadow DOM 隔离渲染 Markdown 或已清洗 HTML。

import { onMounted, ref, watch } from "vue";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";
import { README_SHADOW_STYLE } from "@src/control/components/readme-style";
import { Card, CardContent } from "@src/components/ui/card";

const props = defineProps<{ readme: PluginReadme | null }>();

const host = ref<HTMLElement | null>(null);
let shadowRoot: ShadowRoot | null = null;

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
}

watch(() => props.readme, paint);
onMounted(paint);
</script>

<template>
  <Card bem="cogx-theme-readme-panel" class="gap-0 bg-muted/30 py-4">
    <CardContent class="px-4">
      <div ref="host" class="cogx-theme-readme-panel__content"></div>
    </CardContent>
  </Card>
</template>
