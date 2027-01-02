<script setup lang="ts">
// 工作区 → 插件管理：分类/搜索/分页列表与快捷操作，完整设置与说明书在独立详情窗口。

import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { DetailOpenParams } from "@cogx/shared/types/DetailOpenParams";
import type { PluginCategoryCounts } from "@cogx/shared/types/PluginCategoryCounts";
import type { PluginUsageView } from "@cogx/shared/types/PluginUsageView";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { WorkshopPluginUpdateView } from "@cogx/shared/types/WorkshopPluginUpdateView";
import type { EnabledFilter, PluginRelationMaps, PluginViewModel } from "@src/ui/plugin-model";
import { buildPluginModel, loadPluginRelationMaps } from "@src/ui/plugin-model";
import { DEFAULT_PAGE_SIZE } from "@src/ui/pagination";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { showToast } from "@src/control/toast";
import { Button } from "@src/components/ui/button";
import { Spinner } from "@src/components/ui/spinner";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import PluginCard from "@src/control/components/PluginCard.vue";
import PluginToolbar from "@src/control/pages/workspace/PluginToolbar.vue";
import { loadPluginUsageMap, mergePluginUsage } from "@src/ui/plugin-model";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace, selectedWorkspaceId, settingsFocus } = store;

const searchText = useDraft("plugins.searchText", "");
const sourceFilter = useDraft("plugins.sourceFilter", "all");
const enabledFilter = ref<EnabledFilter>("all");
type PluginCategory = "private" | "added" | "missing" | "not_added";
const category = ref<PluginCategory>("private");
const categoryCounts = ref<PluginCategoryCounts>({
  private: 0,
  added: 0,
  missing: 0,
  not_added: 0,
});
const loading = ref(false);
const loadingMore = ref(false);
const plugins = ref<PluginViewModel[]>([]);
const sources = ref<string[]>([]);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
const usageByPlugin = ref<Map<string, PluginUsageView>>(new Map());
const rawPlugins = ref<PluginView[]>([]);
const relationMaps = ref<PluginRelationMaps>({
  instances: new Map(),
  permissions: new Map(),
});
let usageWorkspaceId: string | null = null;
let usageToken = 0;
let relationsWorkspaceId: string | null = null;
let relationsToken = 0;
let refreshToken = 0;
const pendingAction = ref<{ pluginId: string; action: string } | null>(null);
const cloneWithData = ref(false);
const pendingDelete = ref<PluginViewModel | null>(null);
const pendingUninstall = ref<PluginViewModel | null>(null);
const pendingClone = ref<PluginViewModel | null>(null);
const updatesByPluginId = ref<Record<string, WorkshopPluginUpdateView>>({});
const checkingUpdates = ref(false);
let searchTimer: ReturnType<typeof setTimeout> | null = null;

const hasActiveFilter = computed(
  () =>
    searchText.value.trim().length > 0 ||
    sourceFilter.value !== "all" ||
    enabledFilter.value !== "all",
);
// 来源筛选展示源 title：内置/本地走字典，挂载源与 Github 源按 source_id 查登记名称。
const sourceOptions = computed(() =>
  sources.value.map((value) => ({ value, label: store.sourceLabel(value) })),
);

// 用原始插件列表与当前关联数据（运行实例、授权、占用）重新组合展示模型。
function applyModels(): void {
  plugins.value = rawPlugins.value.map((plugin) =>
    mergePluginUsage(
      buildPluginModel(plugin, {
        runtime: relationMaps.value.instances.get(plugin.plugin_id) ?? null,
        permission: relationMaps.value.permissions.get(plugin.plugin_id) ?? null,
      }),
      usageByPlugin.value.get(plugin.plugin_id),
    ),
  );
}

// 加载工作区插件占用统计；与列表加载解耦，完成后合并到当前模型。
async function loadUsage(workspaceId: string, force = false): Promise<void> {
  if (!force && usageWorkspaceId === workspaceId) {
    return;
  }
  usageToken += 1;
  const current = usageToken;
  try {
    const usageMap = await loadPluginUsageMap(api, workspaceId);
    if (current !== usageToken || selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    usageByPlugin.value = usageMap;
    usageWorkspaceId = workspaceId;
    applyModels();
  } catch (error) {
    if (current === usageToken && selectedWorkspaceId.value === workspaceId) {
      setNotice(errorMessage(error));
    }
  }
}

// 加载工作区运行实例与授权索引；与列表筛选分页解耦，同一工作区只拉一次，推送时强制刷新。
async function loadRelations(workspaceId: string, force = false): Promise<void> {
  if (!force && relationsWorkspaceId === workspaceId) {
    return;
  }
  relationsToken += 1;
  const current = relationsToken;
  try {
    const maps = await loadPluginRelationMaps(api, workspaceId);
    if (current !== relationsToken || selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    relationMaps.value = maps;
    relationsWorkspaceId = workspaceId;
    applyModels();
  } catch (error) {
    if (current === relationsToken && selectedWorkspaceId.value === workspaceId) {
      setNotice(errorMessage(error));
    }
  }
}

async function refresh(reset = true, clearList = false): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    refreshToken += 1;
    rawPlugins.value = [];
    plugins.value = [];
    sources.value = [];
    total.value = 0;
    hasMore.value = false;
    page.value = 1;
    loading.value = false;
    loadingMore.value = false;
    return;
  }
  if (!reset && (loading.value || loadingMore.value)) {
    return;
  }
  if (reset) {
    refreshToken += 1;
    loading.value = true;
    loadingMore.value = false;
    if (clearList) {
      plugins.value = [];
      total.value = 0;
      hasMore.value = false;
      page.value = 1;
    }
    void loadUsage(workspaceId);
    void loadRelations(workspaceId);
  } else {
    loadingMore.value = true;
  }
  const current = refreshToken;
  try {
    const targetPage = reset ? 1 : page.value + 1;
    const result = await api.plugin.list({
      workspace_id: workspaceId,
      search: searchText.value.trim().length > 0 ? searchText.value.trim() : undefined,
      source: sourceFilter.value === "all" ? undefined : sourceFilter.value,
      enabled: enabledFilter.value === "all" ? undefined : enabledFilter.value === "enabled",
      category: category.value,
      page: targetPage,
      page_size: DEFAULT_PAGE_SIZE,
    });
    if (current !== refreshToken || selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    rawPlugins.value = reset ? result.items : [...rawPlugins.value, ...result.items];
    applyModels();
    sources.value = result.sources;
    categoryCounts.value = result.category_counts;
    page.value = result.page;
    total.value = result.total;
    hasMore.value = result.has_more;
  } catch (error) {
    if (current === refreshToken) {
      setNotice(errorMessage(error));
    }
  } finally {
    if (current === refreshToken) {
      loading.value = false;
      loadingMore.value = false;
    }
  }
}

// 手动刷新：列表与占用统计并行重新拉取，列表返回即可交互。
function refreshWithUsage(): void {
  const workspaceId = selectedWorkspaceId.value;
  void refresh(true, false);
  if (workspaceId !== null) {
    void loadUsage(workspaceId, true);
    void loadRelations(workspaceId, true);
  }
}

const { setNotice, busy, run } = usePageNotice(async () => {
  await refresh(true, false);
});

// 刷新 GitHub 源清单并检查已安装源插件是否有新版本；手动点击时失败给出提示。
async function checkUpdates(refreshAfter = false, notifyFailure = false): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || checkingUpdates.value) {
    return;
  }
  checkingUpdates.value = true;
  try {
    const result = await api.workshop.check_updates({ workspace_id: workspaceId });
    if (selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    const next: Record<string, WorkshopPluginUpdateView> = {};
    for (const item of result.items) {
      next[item.plugin_id] = item;
    }
    updatesByPluginId.value = next;
    const failed = result.sources.filter((item) => !item.ok);
    if (notifyFailure && result.sources.length > 0 && failed.length === result.sources.length) {
      showToast(
        t("workspacePlugins.updateCheckFailed", { message: failed[0]?.error ?? "" }),
        "error",
      );
    }
    if (refreshAfter) {
      await refresh(true, false);
    }
  } catch (error) {
    if (notifyFailure) {
      setNotice(errorMessage(error));
    }
  } finally {
    checkingUpdates.value = false;
  }
}

useActivePage({
  domain: "workspace",
  menu: "plugins",
  refresh: () => refresh(true, false),
  pushEvents: ["plugin.changed", "permission.changed"],
  onActivate: () => {
    void checkUpdates();
  },
  onPush: () => {
    const workspaceId = selectedWorkspaceId.value;
    if (workspaceId !== null) {
      void loadRelations(workspaceId, true);
    }
    void refresh(true, false);
  },
});

// 搜索输入框保留短暂防抖；分类与下拉筛选点击后立即清空列表并加载。
watch(searchText, () => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    void refresh(true, true);
  }, 250);
});

watch([sourceFilter, enabledFilter, category], () => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
    searchTimer = null;
  }
  void refresh(true, true);
});

watch(selectedWorkspaceId, () => {
  usageByPlugin.value = new Map();
  usageWorkspaceId = null;
  relationMaps.value = { instances: new Map(), permissions: new Map() };
  relationsWorkspaceId = null;
  updatesByPluginId.value = {};
  pendingUninstall.value = null;
  rawPlugins.value = [];
  void refresh(true, true);
});

onBeforeUnmount(() => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
    searchTimer = null;
  }
});

// 执行插件写操作：忙碌期间拒绝重复触发，并记录当前动作供对应按钮显示 loading。
async function runPluginAction(
  plugin: PluginViewModel,
  action: string,
  operation: () => Promise<unknown>,
): Promise<void> {
  if (busy.value) {
    return;
  }
  pendingAction.value = { pluginId: plugin.plugin_id, action };
  try {
    await run(operation);
  } finally {
    pendingAction.value = null;
  }
}

// 安装 Github 源插件：下载插件包校验后自动添加到工作区并启用。
function installPlugin(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "install", async () => {
    await api.workshop.install_plugin({
      workspace_id: workspaceId,
      source_id: plugin.source,
      plugin_name: plugin.plugin_name,
    });
    showToast(t("workspacePlugins.installSuccess", { title: plugin.title }), "success");
  });
}

// 更新已安装的 Github 源插件：走同一安装接口，后端保留登记状态与数据并备份旧代码。
function updatePlugin(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "update", async () => {
    const view = await api.workshop.install_plugin({
      workspace_id: workspaceId,
      source_id: plugin.source,
      plugin_name: plugin.plugin_name,
    });
    const next = { ...updatesByPluginId.value };
    delete next[plugin.plugin_id];
    updatesByPluginId.value = next;
    showToast(
      t("workspacePlugins.updateSuccess", { version: view.meta?.version ?? "" }),
      "success",
    );
  });
}

function askUninstall(plugin: PluginViewModel): void {
  pendingUninstall.value = plugin;
}

function confirmUninstallPlugin(): void {
  const plugin = pendingUninstall.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingUninstall.value = null;
  if (plugin === null || workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "uninstall", async () => {
    await api.workshop.uninstall_plugin({
      workspace_id: workspaceId,
      source_id: plugin.source,
      plugin_name: plugin.plugin_name,
    });
    const next = { ...updatesByPluginId.value };
    delete next[plugin.plugin_id];
    updatesByPluginId.value = next;
    showToast(t("workspacePlugins.uninstallSuccess", { title: plugin.title }), "success");
  });
}

function setAdded(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "toggle-added", () =>
    api.plugin.update({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      added: !plugin.added,
    }),
  );
}

function setEnabled(plugin: PluginViewModel, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "set-enabled", () =>
    api.plugin.update({ workspace_id: workspaceId, plugin_id: plugin.plugin_id, enabled }),
  );
}

// 打开独立插件详情窗口：标题由前端传入插件名，后端拼上工作区名。
function openDetail(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "detail", () =>
    api.view.open_detail({
      workspace_id: workspaceId,
      kind: "plugin",
      target_id: plugin.plugin_id,
      title: plugin.title,
    }),
  );
}

// 打开克隆确认弹窗。
function askClone(plugin: PluginViewModel): void {
  cloneWithData.value = false;
  pendingClone.value = plugin;
}

// 确认克隆：按弹窗中是否勾选连同数据一起复制。
function confirmClone(): void {
  const plugin = pendingClone.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingClone.value = null;
  if (plugin === null || workspaceId === null) {
    return;
  }
  const withData = cloneWithData.value;
  void runPluginAction(plugin, "clone", () =>
    api.plugin.clone({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      copy_data: withData,
    }),
  );
}

// 重启运行中的插件实例。
function restart(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "restart", () =>
    api.plugin.restart({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }),
  );
}

function askDeletePlugin(plugin: PluginViewModel): void {
  pendingDelete.value = plugin;
}

function confirmDeletePlugin(): void {
  const plugin = pendingDelete.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingDelete.value = null;
  if (plugin === null || workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "delete", () =>
    api.plugin.delete({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }),
  );
}

function open(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "open", async () => {
    if (!plugin.added) {
      await api.plugin.update({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        added: true,
      });
    }
    if (!plugin.enabled) {
      await api.plugin.update({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        enabled: true,
      });
    }
    // 运行形态决定是否唤醒工作区主窗：Dock 由宿主打开主窗，Solo 只打开独立窗口。
    await api.plugin.run({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
  });
}

function close(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void runPluginAction(plugin, "close", () =>
    api.plugin.close({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }),
  );
}

function pluginById(pluginId: string): PluginViewModel | null {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin;
    }
  }
  return null;
}

// 收到 settings-open 定位插件时直接打开独立详情窗口。
watch(
  settingsFocus,
  (focus) => {
    if (focus === null || focus.plugin_id.length === 0) {
      return;
    }
    if (focus.workspace_id !== selectedWorkspaceId.value) {
      return;
    }
    void refresh(true).then(async () => {
      const plugin = pluginById(focus.plugin_id);
      const params: DetailOpenParams = {
        workspace_id: focus.workspace_id,
        kind: "plugin",
        target_id: focus.plugin_id,
      };
      if (plugin !== null) {
        params.title = plugin.title;
      }
      try {
        await api.view.open_detail(params);
      } catch (error) {
        setNotice(errorMessage(error));
      }
    });
  },
  { immediate: true },
);
</script>

<template>
  <PageShell
    block="cogx-page-workspace-plugins"
    :title="t('workspacePlugins.title')"
    :description="
      t('workspacePlugins.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-workspace-plugins__check-updates-button"
        :loading="checkingUpdates"
        @click="checkUpdates(true, true)"
      >
        {{ t("workspacePlugins.checkUpdates") }}
      </Button>
      <Button
        variant="outline"
        bem="cogx-page-workspace-plugins__refresh-button"
        :loading="loading"
        @click="refreshWithUsage"
      >
        {{ t("workspacePlugins.refresh") }}
      </Button>
    </template>
    <div class="cogx-page-workspace-plugins__categories flex flex-wrap items-center gap-2">
      <Button
        v-for="item in [
          {
            id: 'private' as const,
            label: t('workspacePlugins.categoryPrivate'),
            count: categoryCounts.private,
          },
          {
            id: 'added' as const,
            label: t('workspacePlugins.categoryAdded'),
            count: categoryCounts.added,
          },
          {
            id: 'missing' as const,
            label: t('workspacePlugins.categoryMissing'),
            count: categoryCounts.missing,
          },
          {
            id: 'not_added' as const,
            label: t('workspacePlugins.categoryNotAdded'),
            count: categoryCounts.not_added,
          },
        ]"
        :key="item.id"
        :variant="category === item.id ? 'default' : 'outline'"
        size="sm"
        bem="cogx-page-workspace-plugins__category-button"
        :loading="loading && category === item.id"
        :disabled="loading"
        @click="category = item.id"
      >
        {{ item.label }}（{{ item.count }}）
      </Button>
    </div>
    <PluginToolbar
      :search-text="searchText"
      :source-filter="sourceFilter"
      :enabled-filter="enabledFilter"
      :sources="sourceOptions"
      :shown="plugins.length"
      :total="total"
      :disabled="loading"
      @search="searchText = $event"
      @source="sourceFilter = $event"
      @enabled="enabledFilter = $event"
    />
    <p
      v-if="!loading && plugins.length === 0 && !hasActiveFilter"
      class="cogx-page-workspace-plugins__empty text-xs text-muted-foreground"
    >
      {{ t("workspacePlugins.emptyDir") }}
    </p>
    <p
      v-else-if="!loading && plugins.length === 0"
      class="cogx-page-workspace-plugins__empty-filter text-xs text-muted-foreground"
    >
      {{ t("workspacePlugins.emptyFilter") }}
    </p>
    <div
      v-if="loading && plugins.length === 0"
      class="cogx-page-workspace-plugins__loading flex items-center justify-center gap-2 py-8 text-xs text-muted-foreground"
    >
      <Spinner class="size-4" />
      <span>{{ t("workspacePlugins.loading") }}</span>
    </div>
    <div v-else class="cogx-page-workspace-plugins__list flex flex-col gap-2">
      <PluginCard
        v-for="plugin in plugins"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :busy="busy"
        :update="updatesByPluginId[plugin.plugin_id] ?? null"
        :pending-action="
          pendingAction !== null && pendingAction.pluginId === plugin.plugin_id
            ? pendingAction.action
            : ''
        "
        @install="installPlugin(plugin)"
        @update="updatePlugin(plugin)"
        @uninstall="askUninstall(plugin)"
        @toggle-added="setAdded(plugin)"
        @set-enabled="setEnabled(plugin, $event)"
        @open="open(plugin)"
        @close="close(plugin)"
        @restart="restart(plugin)"
        @ask-clone="askClone(plugin)"
        @delete="askDeletePlugin(plugin)"
        @detail="openDetail(plugin)"
      />
    </div>
    <div v-if="hasMore" class="cogx-page-workspace-plugins__pagination flex justify-center">
      <Button
        variant="outline"
        bem="cogx-page-workspace-plugins__load-more-button"
        :loading="loadingMore"
        @click="refresh(false, false)"
      >
        {{ t("workspacePlugins.loadMore") }}
      </Button>
    </div>
    <ConfirmDialog
      :open="pendingUninstall !== null"
      :title="t('workspacePlugins.uninstallTitle')"
      :description="
        pendingUninstall !== null
          ? t('workspacePlugins.uninstallConfirm', { title: pendingUninstall.title })
          : ''
      "
      :confirm-text="t('workspacePlugins.uninstallAction')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingUninstall = null;
          }
        }
      "
      @confirm="confirmUninstallPlugin"
    />
    <ConfirmDialog
      :open="pendingDelete !== null"
      :title="t('workspacePlugins.delete')"
      :description="
        pendingDelete !== null
          ? t('workspacePlugins.confirmDelete', { title: pendingDelete.title })
          : ''
      "
      :confirm-text="t('workspacePlugins.delete')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingDelete = null;
          }
        }
      "
      @confirm="confirmDeletePlugin"
    />
    <!-- 克隆确认弹窗：确认来源与目标目录，并可选择连同数据一起复制。 -->
    <Dialog
      :open="pendingClone !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingClone = null;
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("workspacePlugins.confirmCloneTitle") }}</DialogTitle>
          <DialogDescription class="cogx-selectable break-all">
            {{
              pendingClone !== null
                ? t("workspacePlugins.confirmCloneMessage", {
                    title: pendingClone.title,
                    source: store.sourceLabel(pendingClone.source),
                    target: ".cogx/plugins",
                  })
                : ""
            }}
          </DialogDescription>
        </DialogHeader>
        <div class="cogx-page-workspace-plugins__clone-field flex items-center gap-2">
          <Checkbox
            id="cogx-clone-with-data-dialog"
            :model-value="cloneWithData"
            @update:model-value="cloneWithData = $event === true"
          />
          <Label for="cogx-clone-with-data-dialog" class="cursor-pointer text-sm font-normal">
            {{ t("workspacePlugins.cloneWithData") }}
          </Label>
        </div>
        <DialogFooter class="gap-2">
          <Button
            variant="outline"
            bem="cogx-page-workspace-plugins__clone-cancel-button"
            @click="pendingClone = null"
          >
            {{ t("common.cancel") }}
          </Button>
          <Button
            bem="cogx-page-workspace-plugins__clone-confirm-button"
            :loading="busy"
            @click="confirmClone"
          >
            {{ t("workspacePlugins.clone") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </PageShell>
</template>
