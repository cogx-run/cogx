<script setup lang="ts">
// CogX 工坊 → 工作区私有源：只读插件卡片列表，提供启动、终止、打开工作区主窗与独立打开 Dock 栏。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { loadPluginModelsBundle } from "@src/ui/plugin-model";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const props = defineProps<{ workspaceId: string }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();
const plugins = ref<PluginViewModel[]>([]);
const search = ref("");
const loading = ref(false);
const busyId = ref<string | null>(null);

const workspace = computed(
  () => store.workspaces.value.find((item) => item.workspace_id === props.workspaceId) ?? null,
);
const sourcePlugins = computed(() => plugins.value.filter((plugin) => plugin.source === "local"));
const filtered = computed(() => {
  const needle = search.value.trim().toLowerCase();
  if (needle.length === 0) {
    return sourcePlugins.value;
  }
  return sourcePlugins.value.filter((plugin) =>
    `${plugin.title} ${plugin.plugin_id} ${plugin.description}`.toLowerCase().includes(needle),
  );
});

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    const bundle = await loadPluginModelsBundle(api, props.workspaceId, {
      includeRuntime: true,
      includePermissions: false,
      includeUsage: false,
    });
    plugins.value = bundle.models;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 启动插件：普通插件用 Dock 形态（附带启动工作区主窗），Weblet 用 Solo 形态。
async function launch(plugin: PluginViewModel): Promise<void> {
  if (busyId.value !== null) {
    return;
  }
  busyId.value = plugin.plugin_id;
  try {
    await api.plugin.open({
      workspace_id: props.workspaceId,
      plugin_id: plugin.plugin_id,
      mode: plugin.is_weblet ? "solo" : "dock",
    });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busyId.value = null;
  }
}

async function terminate(plugin: PluginViewModel): Promise<void> {
  if (busyId.value !== null) {
    return;
  }
  busyId.value = plugin.plugin_id;
  try {
    await api.plugin.close({ workspace_id: props.workspaceId, plugin_id: plugin.plugin_id });
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busyId.value = null;
  }
}

async function openMainWindow(): Promise<void> {
  try {
    await api.workspace.open({ workspace_id: props.workspaceId });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 独立打开 Dock 栏：读取当前 Dock 配置后切换为 detached 形态。
async function openDockWindow(): Promise<void> {
  try {
    const result = await api.dock.get({ workspace_id: props.workspaceId });
    await api.dock.set({
      workspace_id: props.workspaceId,
      dock: { ...result.dock, detached: true },
    });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

onMounted(() => {
  void refresh();
});
</script>

<template>
  <PageShell
    :title="workspace?.name ?? workspaceId"
    :description="t('workshopWorkspaceSource.desc')"
  >
    <SectionCard>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex min-w-0 flex-col gap-0.5">
          <span class="truncate text-sm font-medium text-foreground">
            {{ workspace?.name ?? workspaceId }}
          </span>
          <span class="cogx-selectable break-all text-xs text-muted-foreground">
            {{ workspace?.path ?? workspaceId }} · .cogx/plugins ·
            {{ t("workshopWorkspaceSource.total", { count: sourcePlugins.length }) }}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Button variant="outline" @click="openMainWindow">
            {{ t("workshopWorkspaceSource.openMainWindow") }}
          </Button>
          <Button variant="outline" @click="openDockWindow">
            {{ t("workshopWorkspaceSource.openDockWindow") }}
          </Button>
        </div>
      </div>
      <Input
        v-model="search"
        class="max-w-sm"
        :placeholder="t('workshopMountSource.searchPlaceholder')"
      />
      <p v-if="loading" class="text-xs text-muted-foreground">
        {{ t("workshopWorkspaceSource.loading") }}
      </p>
    </SectionCard>
    <SectionCard>
      <EmptyState v-if="filtered.length === 0" :title="t('workshopWorkspaceSource.empty')" />
      <div v-else class="grid gap-2 sm:grid-cols-2">
        <Card
          v-for="plugin in filtered"
          :key="plugin.plugin_id"
          class="gap-0 border-border/70 bg-card/80 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div class="flex flex-wrap items-center gap-2">
              <span class="truncate text-sm font-medium text-foreground">{{ plugin.title }}</span>
              <Badge v-if="plugin.running" variant="default">
                {{ t("workspacePlugins.tagRunning") }}
              </Badge>
              <Badge v-if="plugin.is_weblet" variant="outline">Weblet</Badge>
            </div>
            <p class="text-xs text-muted-foreground">
              {{ plugin.plugin_id }} · v{{ plugin.version }}
            </p>
            <p v-if="plugin.description" class="text-xs text-muted-foreground">
              {{ plugin.description }}
            </p>
            <div class="flex flex-wrap items-center gap-1.5">
              <Button
                v-if="!plugin.running"
                size="sm"
                :disabled="busyId !== null || !plugin.enabled"
                :loading="busyId === plugin.plugin_id"
                @click="launch(plugin)"
              >
                {{ t("workshopWorkspaceSource.launch") }}
              </Button>
              <Button
                v-else
                variant="destructive"
                size="sm"
                :disabled="busyId !== null"
                :loading="busyId === plugin.plugin_id"
                @click="terminate(plugin)"
              >
                {{ t("workshopWorkspaceSource.terminate") }}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
  </PageShell>
</template>
