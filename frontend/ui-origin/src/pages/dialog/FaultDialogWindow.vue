<script setup lang="ts">
// 故障弹窗：按语言字典生成故障标题与说明，提供重启插件、终止运行、按误报忽略与后续诊断入口。

import { computed, ref } from "vue";
import type { PluginFaultAction } from "@cogx/shared/types/PluginFaultAction";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Button } from "@src/components/ui/button";

const props = defineProps<{ client: HostClient }>();
const params = new URLSearchParams(window.location.search);
const faultId = params.get("fault_id") ?? "";
const kind = params.get("kind") ?? "";
const pluginId = params.get("plugin_id") ?? "";
const detail = params.get("message") ?? "";
const sourceText = params.get("source") ?? "";

const pending = ref(false);
const errorText = ref<string | null>(null);

const faultTitle = computed(() => {
  const fallback = t("fault.defaultTitle");
  return t(`fault.kinds.${kind}.title`, undefined, fallback);
});
const faultDescription = computed(() => {
  const fallback = t("fault.defaultTitle");
  return t(
    `fault.kinds.${kind}.description`,
    { plugin: pluginId, detail },
    detail.length > 0 ? detail : fallback,
  );
});

async function respond(action: PluginFaultAction): Promise<void> {
  if (pending.value || faultId.length === 0) {
    return;
  }
  pending.value = true;
  errorText.value = null;
  try {
    await props.client.api.dialog.resolve({ kind: "fault", fault_id: faultId, action });
  } catch (error) {
    errorText.value = errorMessage(error);
    pending.value = false;
  }
}
</script>

<template>
  <div
    class="cogx-window-shell cogx-fault-dialog-window cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
    data-cogx-dialog-window
    data-cogx-window-kind="fault"
  >
    <WindowTitleBar
      :client="client"
      :title="faultTitle"
      mode="dialog"
      @close="respond('dismiss')"
    />
    <div
      v-if="faultId.length > 0"
      class="cogx-fault-dialog-window__body flex min-h-0 flex-1 flex-col justify-between gap-4 bg-background p-5"
    >
      <div class="cogx-fault-dialog-window__info flex min-h-0 flex-1 flex-col gap-2">
        <h1 class="cogx-fault-dialog-window__title text-sm font-medium text-foreground">
          {{ faultTitle }}
        </h1>
        <p
          class="cogx-fault-dialog-window__message whitespace-pre-wrap break-words text-sm text-muted-foreground"
        >
          {{ faultDescription }}
        </p>
      </div>
      <div class="cogx-fault-dialog-window__actions flex flex-col items-end gap-2">
        <div
          class="cogx-fault-dialog-window__buttons flex flex-wrap items-center justify-end gap-2"
        >
          <Button
            bem="cogx-fault-dialog-window__restart-button"
            :disabled="pending"
            @click="respond('restart')"
            >{{ t("fault.restart") }}</Button
          >
          <Button
            variant="destructive"
            bem="cogx-fault-dialog-window__terminate-button"
            :disabled="pending"
            @click="respond('terminate')"
          >
            {{ t("fault.terminate") }}
          </Button>
          <Button
            variant="outline"
            bem="cogx-fault-dialog-window__dismiss-button"
            :disabled="pending"
            @click="respond('dismiss')"
          >
            {{ t("fault.dismiss") }}
          </Button>
          <Button
            variant="outline"
            bem="cogx-fault-dialog-window__feedback-button"
            disabled
            :title="t('fault.feedbackTitle')"
          >
            {{ t("fault.feedback") }}
          </Button>
        </div>
        <p
          v-if="sourceText.length > 0"
          class="cogx-fault-dialog-window__source max-w-full truncate text-xs text-muted-foreground"
        >
          {{ t("fault.from", { source: sourceText }) }}
        </p>
      </div>
      <p v-if="errorText !== null" class="cogx-fault-dialog-window__error text-xs text-destructive">
        {{ errorText }}
      </p>
    </div>
    <div
      v-else
      class="cogx-fault-dialog-window__missing flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("fault.missingParams") }}
    </div>
  </div>
</template>
