<script setup lang="ts">
// 确认浮窗：展示插件或宿主语义键决定的标题/正文/按钮文字，返回用户选择。

import { computed, ref } from "vue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Button } from "@src/components/ui/button";

const props = defineProps<{ client: HostClient }>();
const params = new URLSearchParams(window.location.search);
const requestId = params.get("request_id") ?? "";
const hostKind = params.get("host_kind");
const isPresetReopen = hostKind === "preset_reopen";
const titleParam = params.get("title") ?? "";
const messageParam = params.get("message") ?? "";
const confirmParam = params.get("confirm_text");
const cancelParam = params.get("cancel_text");
const sourceText =
  params.get("source") ??
  [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
    .filter((item) => item.length > 0)
    .join(" · ");

const resolved = ref(false);
const errorText = ref<string | null>(null);

const title = computed(() => (isPresetReopen ? t("confirm.presetReopen.title") : titleParam));
const message = computed(() => (isPresetReopen ? t("confirm.presetReopen.message") : messageParam));
const cancelText = computed(() => {
  if (!isPresetReopen && cancelParam !== null && cancelParam.length > 0) {
    return cancelParam;
  }
  return t("confirm.defaultCancel");
});
const confirmText = computed(() => {
  if (isPresetReopen) {
    return t("confirm.presetReopen.confirm");
  }
  if (confirmParam !== null && confirmParam.length > 0) {
    return confirmParam;
  }
  return t("confirm.defaultConfirm");
});

async function respond(confirmed: boolean): Promise<void> {
  if (resolved.value || requestId.length === 0) {
    return;
  }
  resolved.value = true;
  errorText.value = null;
  try {
    await props.client.api.dialog.resolve({ kind: "confirm", request_id: requestId, confirmed });
  } catch (error) {
    errorText.value = errorMessage(error);
    resolved.value = false;
  }
}
</script>

<template>
  <div
    class="cogx-window-shell cogx-confirm-dialog-window cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
    data-cogx-dialog-window
    data-cogx-window-kind="confirm"
  >
    <WindowTitleBar :client="client" :title="title" mode="dialog" @close="respond(false)" />
    <div
      v-if="requestId.length > 0"
      class="cogx-confirm-dialog-window__body flex min-h-0 flex-1 flex-col justify-between gap-4 bg-background p-5"
    >
      <div class="cogx-confirm-dialog-window__info flex min-h-0 flex-1 flex-col gap-2">
        <h1 class="cogx-confirm-dialog-window__title text-sm font-medium text-foreground">
          {{ title }}
        </h1>
        <p
          class="cogx-confirm-dialog-window__message whitespace-pre-wrap break-words text-sm text-muted-foreground"
        >
          {{ message }}
        </p>
      </div>
      <div class="cogx-confirm-dialog-window__actions flex flex-col items-end gap-2">
        <div class="cogx-confirm-dialog-window__buttons flex items-center gap-2">
          <Button
            variant="outline"
            bem="cogx-confirm-dialog-window__cancel-button"
            :disabled="resolved"
            @click="respond(false)"
            >{{ cancelText }}</Button
          >
          <Button
            bem="cogx-confirm-dialog-window__confirm-button"
            :disabled="resolved"
            @click="respond(true)"
            >{{ confirmText }}</Button
          >
        </div>
        <p
          class="cogx-confirm-dialog-window__source max-w-full truncate text-xs text-muted-foreground"
        >
          {{ t("confirm.from", { source: sourceText }) }}
        </p>
      </div>
      <p
        v-if="errorText !== null"
        class="cogx-confirm-dialog-window__error text-xs text-destructive"
      >
        {{ errorText }}
      </p>
    </div>
    <div
      v-else
      class="cogx-confirm-dialog-window__missing flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("confirm.missingParams") }}
    </div>
  </div>
</template>
