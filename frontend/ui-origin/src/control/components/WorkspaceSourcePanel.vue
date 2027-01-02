<script setup lang="ts">
// 工作区私有源面板：展示工作区信息与 .cogx/plugins 私有插件卡片，可启动、终止、打开主窗或独立 Dock 栏。

import { setNotice } from "@src/control/toast";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { loadPluginModelsBundle } from "@src/ui/plugin-model";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@cogx/ui-api";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import { Spinner } from "@src/components/ui/spinner";
import EmptyState from "@src/components/common/EmptyState.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const props = defineProps<{ workspaceId: string }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const plugins = ref<PluginViewModel[]>([]);
const search = ref("");
const loaded = ref(false);
const loading = ref(false);
const busyId = ref<string | null>(null);
const searchResults = ref<PluginViewModel[] | null>(null);
let searchTimer: ReturnType<typeof setTimeout> | null = null;

const workspace = computed(
  () => store.workspaces.value.find((item) => item.workspace_id === props.workspaceId) ?? null,
);
const sourcePlugins = computed(() => plugins.value.filter((plugin) => plugin.source === "local"));
const displayed = computed(() => searchResults.value ?? sourcePlugins.value);

// 刷新本地插件清单：拉取全量本地插件用于计数，搜索关键字由宿主过滤。
async function refresh(): Promise<void> {
  if (props.workspaceId.length === 0) {
    return;
  }
  loading.value = true;
  try {
    const bundle = await loadPluginModelsBundle(api, props.workspaceId, {
      includeRuntime: true,
      includePermissions: false,
      listParams: { source: "local" },
    });
    plugins.value = bundle.models;
    await runSearch(search.value.trim());
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    loading.value = false;
    loaded.value = true;
  }
}

// 按关键字请求宿主搜索本地插件；空关键字回落到全量列表。
async function runSearch(trimmed: string): Promise<void> {
  if (trimmed.length === 0) {
    searchResults.value = null;
    return;
  }
  const bundle = await loadPluginModelsBundle(api, props.workspaceId, {
    includeRuntime: true,
    includePermissions: false,
    listParams: { source: "local", search: trimmed },
  });
  searchResults.value = bundle.models;
}

watch(search, (value) => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    void runSearch(value.trim()).catch((error: unknown) => {
      setNotice(errorMessage(error));
    });
  }, 180);
});

watch(
  () => props.workspaceId,
  () => {
    searchResults.value = null;
    plugins.value = [];
    loaded.value = false;
    void refresh();
  },
);

// 启动插件：普通插件用 Dock 形态（附带启动工作区主窗），Weblet 用 Solo 形态。
async function launch(plugin: PluginViewModel): Promise<void> {
  if (busyId.value !== null) {
    return;
  }
  busyId.value = plugin.plugin_id;
  try {
    await api.plugin.run({
      workspace_id: props.workspaceId,
      plugin_id: plugin.plugin_id,
      mode: plugin.is_weblet ? "solo" : "dock",
    });
    await refresh();
  } catch (error) {
    setNotice(errorMessage(error));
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
    setNotice(errorMessage(error));
  } finally {
    busyId.value = null;
  }
}

async function openMainWindow(): Promise<void> {
  try {
    await api.workspace.open({ workspace_id: props.workspaceId });
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

// 独立打开 Dock 栏：读取当前 Dock 配置后切换为 detached 形态。
async function openDockWindow(): Promise<void> {
  try {
    const result = await api.dock.get({ workspace_id: props.workspaceId });
    await api.dock.save({
      workspace_id: props.workspaceId,
      dock: { ...result, detached: true },
    });
  } catch (error) {
    setNotice(errorMessage(error));
  }
}

onMounted(() => {
  void refresh();
});

onBeforeUnmount(() => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
    searchTimer = null;
  }
});
</script>

<template>
  <div class="cogx-workspace-source-panel flex flex-col gap-4">
    <SectionCard block="cogx-workspace-source-panel__summary-card">
      <div
        class="cogx-workspace-source-panel__summary-header flex flex-wrap items-center justify-between gap-2"
      >
        <div class="cogx-workspace-source-panel__summary-main flex min-w-0 flex-col gap-0.5">
          <span
            class="cogx-workspace-source-panel__summary-title truncate text-sm font-medium text-foreground"
          >
            {{ workspace?.name ?? "" }}
          </span>
          <span
            class="cogx-workspace-source-panel__summary-path cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ workspace?.path ?? "" }} · .cogx/plugins ·
            {{ t("workshopWorkspaceSource.total", { count: sourcePlugins.length }) }}
          </span>
        </div>
        <div class="cogx-workspace-source-panel__summary-actions flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            bem="cogx-workspace-source-panel__open-main-window-button"
            @click="openMainWindow"
          >
            {{ t("workshopWorkspaceSource.openMainWindow") }}
          </Button>
          <Button
            variant="outline"
            bem="cogx-workspace-source-panel__open-dock-window-button"
            @click="openDockWindow"
          >
            {{ t("workshopWorkspaceSource.openDockWindow") }}
          </Button>
        </div>
      </div>
      <div class="cogx-workspace-source-panel__search-row flex items-center gap-2">
        <Input
          v-model="search"
          class="cogx-workspace-source-panel__search max-w-sm"
          :placeholder="t('workshopMountSource.searchPlaceholder')"
        />
        <Button variant="outline" size="sm" :loading="loading" @click="refresh">
          {{ t("workshopGithub.refresh") }}
        </Button>
      </div>
    </SectionCard>
    <SectionCard block="cogx-workspace-source-panel__plugins-card">
      <div
        v-if="!loaded"
        class="cogx-workspace-source-panel__loading flex min-h-24 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <EmptyState v-else-if="displayed.length === 0" :title="t('workshopWorkspaceSource.empty')" />
      <div v-else class="cogx-workspace-source-panel__plugin-list grid gap-2 sm:grid-cols-2">
        <Card
          v-for="plugin in displayed"
          :key="plugin.plugin_id"
          bem="cogx-workspace-source-panel__plugin-card"
          class="gap-0 border-border/70 bg-card/80 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div
              class="cogx-workspace-source-panel__plugin-header flex flex-wrap items-center gap-2"
            >
              <span
                class="cogx-workspace-source-panel__plugin-title truncate text-sm font-medium text-foreground"
              >
                {{ plugin.title }}
              </span>
              <Badge v-if="plugin.running" variant="default">
                {{ t("workspacePlugins.tagRunning") }}
              </Badge>
              <Badge variant="outline">v{{ plugin.version }}</Badge>
              <Badge v-if="plugin.is_weblet" variant="outline">Weblet</Badge>
            </div>
            <span class="cogx-workspace-source-panel__plugin-name text-xs text-muted-foreground">
              {{ plugin.plugin_name }}
            </span>
            <p
              v-if="plugin.description"
              class="cogx-workspace-source-panel__plugin-desc text-xs text-muted-foreground"
            >
              {{ plugin.description }}
            </p>
            <div
              class="cogx-workspace-source-panel__plugin-actions flex flex-wrap items-center gap-1.5"
            >
              <Button
                v-if="!plugin.running"
                size="sm"
                bem="cogx-workspace-source-panel__launch-button"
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
                bem="cogx-workspace-source-panel__terminate-button"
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
  </div>
</template>
