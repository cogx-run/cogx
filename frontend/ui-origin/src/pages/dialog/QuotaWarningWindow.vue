<script setup lang="ts">
// 配额将满提示窗：告知插件存储即将用满，可直接打开独立授权弹窗修改配额。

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
const workspaceName = params.get("workspace_name") ?? workspaceId;
const pluginTitle = params.get("plugin_title") ?? pluginId;
const usedMb = params.get("used_mb") ?? "0";
const quotaMb = params.get("quota_mb") ?? "0";
const busy = ref(false);
const errorText = ref<string | null>(null);

// 关闭当前提示窗。
async function dismiss(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  errorText.value = null;
  try {
    await props.client.api.window.close();
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}

// 打开独立授权弹窗修改配额，再关闭当前提示窗。
async function modifyQuota(): Promise<void> {
  if (busy.value || workspaceId.length === 0 || pluginId.length === 0) {
    return;
  }
  busy.value = true;
  errorText.value = null;
  try {
    await props.client.api.permission.open_dialog({
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
    await props.client.api.window.close();
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}
</script>

<template>
  <div
    class="cogx-window-shell cogx-quota-warning-window cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
    data-cogx-dialog-window
    data-cogx-window-kind="quota"
  >
    <WindowTitleBar
      :client="client"
      :title="t('quotaWarning.title')"
      mode="dialog"
      @close="dismiss"
    />
    <div
      class="cogx-quota-warning-window__body flex min-h-0 flex-1 flex-col justify-between gap-4 bg-background p-5"
    >
      <div class="cogx-quota-warning-window__info flex min-h-0 flex-1 flex-col gap-2">
        <h1 class="cogx-quota-warning-window__title text-sm font-medium text-foreground">
          {{ t("quotaWarning.title") }}
        </h1>
        <p
          class="cogx-quota-warning-window__message whitespace-pre-wrap break-words text-sm text-muted-foreground"
        >
          {{
            t("quotaWarning.message", {
              workspace: workspaceName,
              plugin: pluginTitle,
              used: usedMb,
              quota: quotaMb,
            })
          }}
        </p>
      </div>
      <div class="cogx-quota-warning-window__actions flex items-center justify-end gap-2">
        <Button
          variant="outline"
          bem="cogx-quota-warning-window__ack-button"
          :disabled="busy"
          @click="dismiss"
        >
          {{ t("quotaWarning.ack") }}
        </Button>
        <Button
          bem="cogx-quota-warning-window__modify-quota-button"
          :disabled="busy"
          @click="modifyQuota"
        >
          {{ t("quotaWarning.modifyQuota") }}
        </Button>
      </div>
      <p
        v-if="errorText !== null"
        class="cogx-quota-warning-window__error text-xs text-destructive"
      >
        {{ errorText }}
      </p>
    </div>
  </div>
</template>
