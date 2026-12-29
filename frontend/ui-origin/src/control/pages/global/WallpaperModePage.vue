<script setup lang="ts">
// 总设置 → 壁纸模式：按显示器序号卡片罗列槽位，级联选择工作区与目标并独立启停。

import { onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { WallpaperListResult } from "@cogx/shared/types/WallpaperListResult";
import type { WallpaperSlotTarget } from "@cogx/shared/types/WallpaperSlotTarget";
import type { WallpaperSlotView } from "@cogx/shared/types/WallpaperSlotView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import WallpaperTargetPicker from "@src/control/components/WallpaperTargetPicker.vue";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { workspaces } = store;
const notice = useToastNotice();

const slots = ref<WallpaperSlotView[]>([]);
const loading = ref(true);
const busyKey = ref<string | null>(null);

function applyResult(result: WallpaperListResult): void {
  slots.value = result.slots;
}

async function loadSlots(): Promise<void> {
  loading.value = true;
  try {
    const result = await api.wallpaper.list();
    applyResult(result);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function runAction(
  key: string,
  operation: () => Promise<WallpaperListResult>,
): Promise<void> {
  if (busyKey.value !== null) {
    return;
  }
  busyKey.value = key;
  notice.value = null;
  try {
    const result = await operation();
    applyResult(result);
    await store.refreshPlugins();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busyKey.value = null;
  }
}

function selectTarget(slot: WallpaperSlotView, target: WallpaperSlotTarget | null): void {
  void runAction(`set:${slot.display_id}`, () =>
    api.wallpaper.update(
      target === null ? { display_id: slot.display_id } : { display_id: slot.display_id, target },
    ),
  );
}

function startSlot(slot: WallpaperSlotView): void {
  void runAction(`start:${slot.display_id}`, () =>
    api.wallpaper.start({ display_id: slot.display_id }),
  );
}

function stopSlot(slot: WallpaperSlotView): void {
  void runAction(`stop:${slot.display_id}`, () =>
    api.wallpaper.stop({ display_id: slot.display_id }),
  );
}

// 组装下拉触发器展示的目标文案：工作区名 / 类型 · 目标标题。
function slotTargetLabel(slot: WallpaperSlotView): string {
  if (slot.target === null) {
    return "";
  }
  const workspace = slot.workspace_name ?? slot.target.workspace_id;
  const kind =
    slot.target.kind === "preset" ? t("wallpaperMode.kindPreset") : t("wallpaperMode.kindPlugin");
  const title = slot.target_title ?? slot.target.target_id;
  return `${workspace} / ${kind} · ${title}`;
}

const disposers = [
  store.client.onPush("workspaces-changed", () => {
    void loadSlots();
  }),
];

onMounted(() => {
  void loadSlots();
});

onBeforeUnmount(() => {
  for (const dispose of disposers) {
    dispose();
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-wallpaper-mode"
    :title="t('wallpaperMode.title')"
    :description="t('wallpaperMode.desc')"
  >
    <EmptyState v-if="slots.length === 0 && !loading" :title="t('wallpaperMode.empty')" />
    <div v-else class="cogx-page-wallpaper-mode__list flex flex-col gap-2">
      <div
        v-for="slot in slots"
        :key="slot.display_id"
        class="cogx-page-wallpaper-mode__card flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/70 bg-card/85 px-4 py-3"
      >
        <div class="cogx-page-wallpaper-mode__info flex min-w-0 flex-col gap-1">
          <div class="cogx-page-wallpaper-mode__title-row flex flex-wrap items-center gap-2">
            <span class="cogx-page-wallpaper-mode__index text-sm font-semibold text-foreground">
              {{ t("wallpaperMode.slotIndex", { index: slot.index }) }}
            </span>
            <span class="cogx-page-wallpaper-mode__name truncate text-sm text-foreground">
              {{ slot.name }}
            </span>
            <Badge v-if="slot.primary" variant="outline">{{ t("wallpaperMode.primary") }}</Badge>
            <Badge :variant="slot.running ? 'default' : 'secondary'">
              {{ slot.running ? t("wallpaperMode.running") : t("wallpaperMode.stopped") }}
            </Badge>
          </div>
          <span class="cogx-page-wallpaper-mode__meta text-xs text-muted-foreground">
            {{ slot.width }}×{{ slot.height }}
          </span>
          <span
            v-if="slot.target !== null"
            class="cogx-page-wallpaper-mode__target-text truncate text-xs text-muted-foreground"
          >
            {{ slot.workspace_name ?? slot.target.workspace_id }} ·
            {{
              slot.target.kind === "preset"
                ? t("wallpaperMode.kindPreset")
                : t("wallpaperMode.kindPlugin")
            }}
            · {{ slot.target_title ?? slot.target.target_id }}
          </span>
        </div>
        <div
          class="cogx-page-wallpaper-mode__actions flex flex-wrap items-center justify-end gap-2"
        >
          <WallpaperTargetPicker
            :model-value="slot.target"
            :workspaces="workspaces"
            :label="slotTargetLabel(slot)"
            :disabled="busyKey !== null"
            @select="(target) => selectTarget(slot, target)"
          />
          <Button
            size="sm"
            bem="cogx-page-wallpaper-mode__start-button"
            :disabled="busyKey !== null || slot.target === null || slot.running"
            :loading="busyKey === `start:${slot.display_id}`"
            @click="startSlot(slot)"
          >
            {{ t("wallpaperMode.start") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-wallpaper-mode__stop-button"
            :disabled="busyKey !== null || !slot.running"
            :loading="busyKey === `stop:${slot.display_id}`"
            @click="stopSlot(slot)"
          >
            {{ t("wallpaperMode.stop") }}
          </Button>
        </div>
      </div>
    </div>
  </PageShell>
</template>
