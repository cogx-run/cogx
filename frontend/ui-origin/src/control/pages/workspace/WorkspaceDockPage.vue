<script setup lang="ts">
// 工作区 → 插件坞：形态切换与独立排序设置。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { buildAllDockEntries, buildDockItemsAfterReorder, moveDockEntry } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { dockEntryIconUrl } from "@src/ui/dock-model";
import { PhArrowClockwise } from "@phosphor-icons/vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Item } from "@src/components/ui/item";
import { Checkbox } from "@src/components/ui/checkbox";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, dock, plugins, presets } = store;

const loading = ref(false);
const detaching = ref(false);

const entries = computed(() => buildAllDockEntries(plugins.value, presets.value, dock.value.items));
const hiddenKeys = computed(() => {
  const keys = new Set<string>();
  for (const item of dock.value.hidden) {
    keys.add(`${item.kind}:${item.id}`);
  }
  return keys;
});

function isHidden(entry: DockEntry): boolean {
  return hiddenKeys.value.has(entry.key);
}

function toggleHidden(entry: DockEntry): void {
  if (busy.value) {
    return;
  }
  const item = { kind: entry.kind, id: entry.id };
  const hidden = isHidden(entry)
    ? dock.value.hidden.filter(
        (existing) => existing.kind !== entry.kind || existing.id !== entry.id,
      )
    : [...dock.value.hidden, item];
  void saveDock({ ...dock.value, hidden });
}

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    await Promise.all([store.refreshPlugins(), store.refreshPresets(), store.refreshDock()]);
  } finally {
    loading.value = false;
  }
}

const { busy, run } = usePageNotice();

async function saveDock(next: DockConfig): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await run(async () => {
    const result = await api.dock.save({ workspace_id: workspaceId, dock: next });
    dock.value = result.dock;
  });
}

async function toggleDetached(): Promise<void> {
  if (busy.value || detaching.value) {
    return;
  }
  const next: DockConfig = { ...dock.value, detached: !dock.value.detached };
  detaching.value = true;
  try {
    await saveDock(next);
  } finally {
    detaching.value = false;
  }
}

// 保存独立插件坞窗口外观：透明背景与系统标题栏与插件 Solo 窗口使用同一套语义。
function updateAppearance(patch: Partial<Pick<DockConfig, "transparent" | "titlebar">>): void {
  if (busy.value) {
    return;
  }
  void saveDock({ ...dock.value, ...patch });
}

function move(entry: DockEntry, delta: number): void {
  if (busy.value) {
    return;
  }
  const reordered = moveDockEntry(entries.value, entry.key, delta);
  if (reordered === entries.value) {
    return;
  }
  const items = buildDockItemsAfterReorder(reordered, dock.value.items);
  void saveDock({ ...dock.value, items });
}
</script>

<template>
  <PageShell
    block="cogx-page-workspace-dock"
    :title="t('workspaceDock.title')"
    :description="
      t('workspaceDock.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <SectionCard
      block="cogx-page-workspace-dock__appearance-card"
      :title="t('workspaceDock.appearanceTitle')"
    >
      <SettingRow
        :title="t('workspaceDock.formLabel')"
        :description="
          t('workspaceDock.formLine', {
            form: dock.detached ? t('workspaceDock.formDetached') : t('workspaceDock.formAttached'),
          })
        "
      >
        <Button
          class="w-44 justify-center"
          bem="cogx-page-workspace-dock__detach-button"
          :loading="detaching"
          :disabled="busy"
          @click="toggleDetached"
        >
          {{ dock.detached ? t("workspaceDock.attachAction") : t("workspaceDock.detachAction") }}
        </Button>
      </SettingRow>
      <SettingRow
        :title="t('workspaceDock.transparentLabel')"
        :description="t('workspaceDock.transparentDesc')"
      >
        <Checkbox
          id="cogx-dock-transparent"
          :model-value="dock.transparent"
          :disabled="busy"
          @update:model-value="updateAppearance({ transparent: $event === true })"
        />
      </SettingRow>
      <SettingRow
        :title="t('workspaceDock.titlebarLabel')"
        :description="t('workspaceDock.titlebarDesc')"
      >
        <Checkbox
          id="cogx-dock-titlebar"
          :model-value="dock.titlebar"
          :disabled="busy"
          @update:model-value="updateAppearance({ titlebar: $event === true })"
        />
      </SettingRow>
    </SectionCard>
    <SectionCard
      block="cogx-page-workspace-dock__entries-card"
      :title="t('workspaceDock.entriesTitle')"
    >
      <template #actions>
        <Button
          variant="ghost"
          size="icon-sm"
          bem="cogx-page-workspace-dock__refresh-button"
          :disabled="loading"
          :title="t('workspaceDock.refresh')"
          :aria-label="t('workspaceDock.refresh')"
          @click="refresh"
        >
          <PhArrowClockwise
            class="cogx-page-workspace-dock__refresh-icon size-4"
            :class="{ 'animate-spin': loading }"
            aria-hidden="true"
          />
        </Button>
      </template>
      <EmptyState v-if="!loading && entries.length === 0" :title="t('workspaceDock.empty')" />
      <div
        v-else-if="entries.length > 0"
        class="cogx-page-workspace-dock__entry-list flex flex-col gap-2"
      >
        <Item
          v-for="(entry, index) in entries"
          :key="entry.key"
          variant="muted"
          size="sm"
          bem="cogx-page-workspace-dock__entry"
          class="justify-between gap-2"
          :class="isHidden(entry) ? 'opacity-60' : ''"
        >
          <div class="cogx-page-workspace-dock__entry-main flex min-w-0 items-center gap-3">
            <PluginAvatar
              :icon-url="dockEntryIconUrl(entry)"
              :title="entry.title"
              :seed="entry.id"
              size="sm"
            />
            <div class="cogx-page-workspace-dock__entry-body min-w-0">
              <p
                class="cogx-page-workspace-dock__entry-title-row flex items-center gap-1.5 truncate text-sm font-medium text-foreground"
              >
                <span class="cogx-page-workspace-dock__entry-title truncate">
                  {{ entry.title }}
                </span>
                <Badge v-if="isHidden(entry)" variant="secondary">
                  {{ t("workspaceDock.hiddenTag") }}
                </Badge>
              </p>
              <p
                class="cogx-page-workspace-dock__entry-meta truncate text-xs text-muted-foreground"
              >
                {{
                  entry.kind === "plugin"
                    ? t("workspaceDock.kindPlugin", { id: entry.id })
                    : t("workspaceDock.kindPreset", { id: entry.id })
                }}
              </p>
            </div>
          </div>
          <div class="cogx-page-workspace-dock__entry-actions flex shrink-0 items-center gap-1.5">
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-dock__move-up-button"
              :disabled="index === 0"
              @click="move(entry, -1)"
            >
              {{ t("workspaceDock.moveUp") }}
            </Button>
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-dock__move-down-button"
              :disabled="index === entries.length - 1"
              @click="move(entry, 1)"
            >
              {{ t("workspaceDock.moveDown") }}
            </Button>
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-dock__visibility-button"
              @click="toggleHidden(entry)"
            >
              {{ isHidden(entry) ? t("workspaceDock.showAction") : t("workspaceDock.hideAction") }}
            </Button>
          </div>
        </Item>
      </div>
    </SectionCard>
  </PageShell>
</template>
