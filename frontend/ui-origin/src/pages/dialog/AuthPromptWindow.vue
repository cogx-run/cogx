<script setup lang="ts">
// 授权提示窗：展示宿主发起的插件授权申请，按钮经消息总线定位控制中心插件授权区。

import { ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Button } from "@src/components/ui/button";

const props = defineProps<{ client: HostClient }>();
const params = new URLSearchParams(window.location.search);
const workspaceId = params.get("workspace_id") ?? "";
const pluginId = params.get("plugin_id") ?? "";
const busy = ref(false);
const errorText = ref<string | null>(null);

async function dismiss(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  errorText.value = null;
  try {
    await props.client.api.dialog.auth_dismiss();
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}

async function openCenter(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  errorText.value = null;
  try {
    await props.client.api.dialog.permission_open_center({
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  } catch (error) {
    errorText.value = t("authPrompt.failed", { message: errorMessage(error) });
    busy.value = false;
  }
}
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
  >
    <WindowTitleBar
      :client="client"
      :title="t('authPrompt.title')"
      mode="dialog"
      @close="dismiss"
    />
    <div
      v-if="workspaceId.length > 0 && pluginId.length > 0"
      class="flex min-h-0 flex-1 flex-col justify-between gap-4 bg-background p-5"
    >
      <div class="flex min-h-0 flex-1 flex-col gap-2">
        <h1 class="text-sm font-medium text-foreground">{{ t("authPrompt.title") }}</h1>
        <p class="whitespace-pre-wrap break-words text-sm text-muted-foreground">
          {{ t("authPrompt.message", { plugin: pluginId }) }}
        </p>
      </div>
      <div class="flex items-center justify-end gap-2">
        <Button variant="outline" :disabled="busy" @click="dismiss">{{
          t("authPrompt.cancel")
        }}</Button>
        <Button :disabled="busy" @click="openCenter">{{ t("authPrompt.open") }}</Button>
      </div>
      <p v-if="errorText !== null" class="text-xs text-destructive">{{ errorText }}</p>
    </div>
    <div
      v-else
      class="flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("authPrompt.missingParams") }}
    </div>
  </div>
</template>
