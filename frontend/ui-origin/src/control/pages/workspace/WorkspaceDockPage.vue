<script setup lang="ts">
// 工作区 → 程序坞：形态切换与独立排序设置。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import { useControlStore } from "@src/control/context";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { buildAllDockEntries, buildDockItemsAfterReorder, moveDockEntry } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { dockEntryIconUrl } from "@src/ui/dock-model";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Item } from "@src/components/ui/item";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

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

async function saveDock(next: DockConfig, message?: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await run(async () => {
    const result = await api.dock.set({ workspace_id: workspaceId, dock: next });
    dock.value = result.dock;
  }, message);
}

async function toggleDetached(): Promise<void> {
  if (busy.value || detaching.value) {
    return;
  }
  const next: DockConfig = {
    detached: !dock.value.detached,
    edge: dock.value.edge,
    items: dock.value.items,
    hidden: dock.value.hidden,
  };
  detaching.value = true;
  try {
    await saveDock(
      next,
      next.detached ? t("workspaceDock.detachedNotice") : t("workspaceDock.attachedNotice"),
    );
  } finally {
    detaching.value = false;
  }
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
    :title="t('workspaceDock.title')"
    :description="
      t('workspaceDock.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button variant="outline" :loading="loading" @click="refresh">
        {{ t("workspaceDock.refresh") }}
      </Button>
      <Button :loading="detaching" @click="toggleDetached">
        {{ dock.detached ? t("workspaceDock.attachAction") : t("workspaceDock.detachAction") }}
      </Button>
    </template>
    <p class="text-sm text-muted-foreground">
      {{
        t("workspaceDock.formLine", {
          form: dock.detached ? t("workspaceDock.formDetached") : t("workspaceDock.formAttached"),
        })
      }}
    </p>
    <SectionCard>
      <p v-if="loading" class="text-sm text-muted-foreground">{{ t("workspaceDock.loading") }}</p>
      <EmptyState v-else-if="entries.length === 0" :title="t('workspaceDock.empty')" />
      <div v-else class="flex flex-col gap-2">
        <Item
          v-for="(entry, index) in entries"
          :key="entry.key"
          variant="muted"
          size="sm"
          class="justify-between gap-2"
          :class="isHidden(entry) ? 'opacity-60' : ''"
        >
          <div class="flex min-w-0 items-center gap-3">
            <PluginAvatar
              :icon-url="dockEntryIconUrl(entry)"
              :title="entry.title"
              :seed="entry.id"
              size="sm"
            />
            <div class="min-w-0">
              <p class="flex items-center gap-1.5 truncate text-sm font-medium text-foreground">
                <span class="truncate">{{ entry.title }}</span>
                <Badge v-if="isHidden(entry)" variant="secondary">
                  {{ t("workspaceDock.hiddenTag") }}
                </Badge>
              </p>
              <p class="truncate text-xs text-muted-foreground">
                {{
                  entry.kind === "plugin"
                    ? t("workspaceDock.kindPlugin", { id: entry.id })
                    : t("workspaceDock.kindPreset", { id: entry.id })
                }}
              </p>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <Button variant="outline" size="xs" :disabled="index === 0" @click="move(entry, -1)">
              {{ t("workspaceDock.moveUp") }}
            </Button>
            <Button
              variant="outline"
              size="xs"
              :disabled="index === entries.length - 1"
              @click="move(entry, 1)"
            >
              {{ t("workspaceDock.moveDown") }}
            </Button>
            <Button variant="outline" size="xs" @click="toggleHidden(entry)">
              {{ isHidden(entry) ? t("workspaceDock.showAction") : t("workspaceDock.hideAction") }}
            </Button>
          </div>
        </Item>
      </div>
    </SectionCard>
  </PageShell>
</template>
