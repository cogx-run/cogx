<script setup lang="ts">
// CogX 工坊 → 工作区私有源：只读插件卡片列表，提供启动、终止、打开工作区主窗与独立打开 Dock 栏。

import { pluginSourceDisplayName } from "@src/ui/display-name";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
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
const loading = ref(true);
const busyId = ref<string | null>(null);

const workspace = computed(
  () => store.workspaces.value.find((item) => item.workspace_id === props.workspaceId) ?? null,
);
const sourcePlugins = computed(() => plugins.value.filter((plugin) => plugin.source === "local"));
const searchResults = ref<PluginViewModel[] | null>(null);
const displayed = computed(() => searchResults.value ?? sourcePlugins.value);
let searchTimer: ReturnType<typeof setTimeout> | null = null;

// 刷新本地插件清单：始终拉取全量本地插件用于计数，搜索关键字由宿主过滤。
async function refresh(): Promise<void> {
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
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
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
      notice.value = errorMessage(error);
    });
  }, 180);
});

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
    await api.dock.save({
      workspace_id: props.workspaceId,
      dock: { ...result, detached: true },
    });
  } catch (error) {
    notice.value = errorMessage(error);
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
  <PageShell
    block="cogx-page-workshop-workspace-source"
    :title="workspace?.name ?? workspaceId"
    :description="t('workshopWorkspaceSource.desc')"
  >
    <SectionCard block="cogx-page-workshop-workspace-source__summary-card">
      <div
        class="cogx-page-workshop-workspace-source__summary-header flex flex-wrap items-center justify-between gap-2"
      >
        <div
          class="cogx-page-workshop-workspace-source__summary-main flex min-w-0 flex-col gap-0.5"
        >
          <span
            class="cogx-page-workshop-workspace-source__summary-title truncate text-sm font-medium text-foreground"
          >
            {{ workspace?.name ?? workspaceId }}
          </span>
          <span
            class="cogx-page-workshop-workspace-source__summary-path cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ workspace?.path ?? workspaceId }} · .cogx/plugins ·
            {{ t("workshopWorkspaceSource.total", { count: sourcePlugins.length }) }}
          </span>
        </div>
        <div
          class="cogx-page-workshop-workspace-source__summary-actions flex flex-wrap items-center gap-2"
        >
          <Button
            variant="outline"
            bem="cogx-page-workshop-workspace-source__open-main-window-button"
            @click="openMainWindow"
          >
            {{ t("workshopWorkspaceSource.openMainWindow") }}
          </Button>
          <Button
            variant="outline"
            bem="cogx-page-workshop-workspace-source__open-dock-window-button"
            @click="openDockWindow"
          >
            {{ t("workshopWorkspaceSource.openDockWindow") }}
          </Button>
        </div>
      </div>
      <Input
        v-model="search"
        class="max-w-sm"
        :placeholder="t('workshopMountSource.searchPlaceholder')"
      />
      <p class="cogx-page-workshop-workspace-source__loading min-h-4 text-xs text-muted-foreground">
        {{ loading ? t("workshopWorkspaceSource.loading") : "" }}
      </p>
    </SectionCard>
    <SectionCard block="cogx-page-workshop-workspace-source__plugins-card">
      <EmptyState
        v-if="!loading && displayed.length === 0"
        :title="t('workshopWorkspaceSource.empty')"
      />
      <div
        v-else
        class="cogx-page-workshop-workspace-source__plugin-list grid gap-2 sm:grid-cols-2"
      >
        <Card
          v-for="plugin in displayed"
          :key="plugin.plugin_id"
          bem="cogx-page-workshop-workspace-source__plugin-card"
          class="gap-0 border-border/70 bg-card/80 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div
              class="cogx-page-workshop-workspace-source__plugin-header flex flex-wrap items-center gap-2"
            >
              <span
                class="cogx-page-workshop-workspace-source__plugin-title truncate text-sm font-medium text-foreground"
              >
                {{ plugin.title }}
              </span>
              <Badge v-if="plugin.running" variant="default">
                {{ t("workspacePlugins.tagRunning") }}
              </Badge>
              <Badge v-if="plugin.is_weblet" variant="outline">Weblet</Badge>
            </div>
            <p
              class="cogx-page-workshop-workspace-source__plugin-meta text-xs text-muted-foreground"
            >
              v{{ plugin.version }} · {{ pluginSourceDisplayName(plugin) }}
            </p>
            <p
              v-if="plugin.description"
              class="cogx-page-workshop-workspace-source__plugin-desc text-xs text-muted-foreground"
            >
              {{ plugin.description }}
            </p>
            <div
              class="cogx-page-workshop-workspace-source__plugin-actions flex flex-wrap items-center gap-1.5"
            >
              <Button
                v-if="!plugin.running"
                size="sm"
                bem="cogx-page-workshop-workspace-source__launch-button"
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
                bem="cogx-page-workshop-workspace-source__terminate-button"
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
