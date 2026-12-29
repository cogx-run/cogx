<script setup lang="ts">
// 通知卡窗：展示插件标题/正文与宿主追加的来源标注，点击推送 notify-click，数秒后自动消失。

import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";

const props = defineProps<{ client: HostClient }>();
const AUTO_DISMISS_MS = 6000;
const params = new URLSearchParams(window.location.search);
const notificationId = params.get("id") ?? "";
const hostKind = params.get("host_kind");
const titleParam = params.get("title") ?? "";
const body = params.get("body") ?? "";
const sourceText =
  params.get("source") ??
  [params.get("workspace_id") ?? "", params.get("plugin_id") ?? ""]
    .filter((item) => item.length > 0)
    .join(" · ");

const finished = ref(false);
let timer: ReturnType<typeof setTimeout> | null = null;

const title = computed(() =>
  hostKind === "plugin_wake_failed" ? t("notify.pluginWakeFailedTitle") : titleParam,
);

async function finish(action: () => Promise<void>): Promise<void> {
  if (finished.value) {
    return;
  }
  finished.value = true;
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
  try {
    await action();
  } catch (error) {
    console.error("[cogx] notify card action failed", error);
  }
}

function onClick(): void {
  void finish(async () => {
    await props.client.api.dialog.resolve({
      kind: "notify",
      notification_id: notificationId,
      action: "click",
    });
  });
}

// 标题栏关闭按钮按取消处理：通知卡直接忽略。
function onDismiss(): void {
  void finish(async () => {
    await props.client.api.dialog.resolve({
      kind: "notify",
      notification_id: notificationId,
      action: "dismiss",
    });
  });
}

onMounted(() => {
  if (notificationId.length === 0) {
    return;
  }
  timer = setTimeout(() => {
    void finish(async () => {
      await props.client.api.dialog.resolve({
        kind: "notify",
        notification_id: notificationId,
        action: "dismiss",
      });
    });
  }, AUTO_DISMISS_MS);
});

onBeforeUnmount(() => {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-notify-card cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
    data-cogx-dialog-window
    data-cogx-window-kind="notify"
  >
    <WindowTitleBar :client="client" :title="title" mode="dialog" @close="onDismiss" />
    <div
      v-if="notificationId.length > 0"
      class="cogx-notify-card__body flex min-h-0 flex-1 cursor-pointer flex-col justify-between bg-card p-4"
      @click="onClick"
    >
      <div class="cogx-notify-card__content flex flex-col gap-1.5">
        <p class="cogx-notify-card__title truncate text-sm font-medium text-foreground">
          {{ title }}
        </p>
        <p class="cogx-notify-card__message line-clamp-2 text-xs text-muted-foreground">
          {{ body }}
        </p>
      </div>
      <p class="cogx-notify-card__source truncate text-xs text-muted-foreground">
        {{ t("notify.from", { source: sourceText }) }}
      </p>
    </div>
    <div
      v-else
      class="cogx-notify-card__missing flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("notify.missingParams") }}
    </div>
  </div>
</template>
