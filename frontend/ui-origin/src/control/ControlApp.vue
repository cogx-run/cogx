<script setup lang="ts">
// CogX 控制中心 Vue 根组件：顶栏域切换器 + 可折叠侧栏 + 右侧单功能页。

import {
  computed,
  defineAsyncComponent,
  KeepAlive,
  onBeforeUnmount,
  onMounted,
  provide,
  ref,
} from "vue";
import type { Component } from "vue";
import { useI18n } from "vue-i18n";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { PhSidebarSimple } from "@phosphor-icons/vue";
import ControlDomainSwitcher from "@src/control/components/ControlDomainSwitcher.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Alert, AlertDescription } from "@src/components/ui/alert";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { ScrollArea } from "@src/components/ui/scroll-area";
import { refreshThemeLinks } from "@src/theme-links";
import { CONTROL_STORE_KEY } from "@src/control/context";
import { CONTROL_NAV } from "@src/control/navigation";
import { createControlStore, workshopTitleKey } from "@src/control/store";

const loadGlobalAppearance = () => import("@src/control/pages/global/GlobalAppearancePage.vue");
const loadGlobalBackups = () => import("@src/control/pages/global/GlobalBackupsPage.vue");
const loadGlobalCache = () => import("@src/control/pages/global/GlobalCachePage.vue");
const loadGlobalExit = () => import("@src/control/pages/global/GlobalExitPage.vue");
const loadGlobalLanguage = () => import("@src/control/pages/global/GlobalLanguagePage.vue");
const loadGlobalLogs = () => import("@src/control/pages/global/GlobalLogsPage.vue");
const loadGlobalStartup = () => import("@src/control/pages/global/GlobalStartupPage.vue");
const loadGlobalSystem = () => import("@src/control/pages/global/GlobalSystemPage.vue");
const loadGlobalWorkspace = () => import("@src/control/pages/global/GlobalWorkspacePage.vue");
const loadWorkspaceData = () => import("@src/control/pages/workspace/WorkspaceDataPage.vue");
const loadWorkspaceDock = () => import("@src/control/pages/workspace/WorkspaceDockPage.vue");
const loadWorkspaceImport = () => import("@src/control/pages/workspace/WorkspaceImportPage.vue");
const loadWorkspacePlugins = () => import("@src/control/pages/workspace/WorkspacePluginsPage.vue");
const loadWorkspacePrefs = () => import("@src/control/pages/workspace/WorkspacePrefsPage.vue");
const loadWorkspacePresets = () => import("@src/control/pages/workspace/WorkspacePresetsPage.vue");
const loadWorkspaceRunning = () => import("@src/control/pages/workspace/WorkspaceRunningPage.vue");
const loadWorkspaceTheme = () => import("@src/control/pages/workspace/WorkspaceThemePage.vue");
const loadWorkspaceTrash = () => import("@src/control/pages/workspace/WorkspaceTrashPage.vue");
const loadWorkshopMount = () => import("@src/control/pages/workshop/WorkshopMountPage.vue");
const loadWorkshopPlaceholder = () =>
  import("@src/control/pages/workshop/WorkshopPlaceholderPage.vue");

// 控制中心各功能页按需异步加载；KeepAlive 保留已访问页面的本地状态，v-if 控制 DOM 挂载。
const GlobalAppearancePage = defineAsyncComponent(loadGlobalAppearance);
const GlobalBackupsPage = defineAsyncComponent(loadGlobalBackups);
const GlobalCachePage = defineAsyncComponent(loadGlobalCache);
const GlobalExitPage = defineAsyncComponent(loadGlobalExit);
const GlobalLanguagePage = defineAsyncComponent(loadGlobalLanguage);
const GlobalLogsPage = defineAsyncComponent(loadGlobalLogs);
const GlobalStartupPage = defineAsyncComponent(loadGlobalStartup);
const GlobalSystemPage = defineAsyncComponent(loadGlobalSystem);
const GlobalWorkspacePage = defineAsyncComponent(loadGlobalWorkspace);
const WorkspaceDataPage = defineAsyncComponent(loadWorkspaceData);
const WorkspaceDockPage = defineAsyncComponent(loadWorkspaceDock);
const WorkspaceImportPage = defineAsyncComponent(loadWorkspaceImport);
const WorkspacePluginsPage = defineAsyncComponent(loadWorkspacePlugins);
const WorkspacePrefsPage = defineAsyncComponent(loadWorkspacePrefs);
const WorkspacePresetsPage = defineAsyncComponent(loadWorkspacePresets);
const WorkspaceRunningPage = defineAsyncComponent(loadWorkspaceRunning);
const WorkspaceThemePage = defineAsyncComponent(loadWorkspaceTheme);
const WorkspaceTrashPage = defineAsyncComponent(loadWorkspaceTrash);
const WorkshopMountPage = defineAsyncComponent(loadWorkshopMount);
const WorkshopPlaceholderPage = defineAsyncComponent(loadWorkshopPlaceholder);

const GLOBAL_PAGES: Record<string, Component> = {
  workspaces: GlobalWorkspacePage,
  appearance: GlobalAppearancePage,
  startup: GlobalStartupPage,
  exit: GlobalExitPage,
  system: GlobalSystemPage,
  language: GlobalLanguagePage,
  logs: GlobalLogsPage,
  backups: GlobalBackupsPage,
  cache: GlobalCachePage,
};

const WORKSPACE_PAGES: Record<string, Component> = {
  prefs: WorkspacePrefsPage,
  theme: WorkspaceThemePage,
  running: WorkspaceRunningPage,
  plugins: WorkspacePluginsPage,
  presets: WorkspacePresetsPage,
  dock: WorkspaceDockPage,
  import: WorkspaceImportPage,
  data: WorkspaceDataPage,
  trash: WorkspaceTrashPage,
};

// 首屏空闲时预取其余页面 chunk，避免首次切换菜单等待下载；失败时保持按需加载。
const PAGE_PREFETCHERS: Array<() => Promise<unknown>> = [
  loadGlobalAppearance,
  loadGlobalBackups,
  loadGlobalCache,
  loadGlobalExit,
  loadGlobalLanguage,
  loadGlobalLogs,
  loadGlobalStartup,
  loadGlobalSystem,
  loadGlobalWorkspace,
  loadWorkspaceData,
  loadWorkspaceDock,
  loadWorkspaceImport,
  loadWorkspacePlugins,
  loadWorkspacePrefs,
  loadWorkspacePresets,
  loadWorkspaceRunning,
  loadWorkspaceTheme,
  loadWorkspaceTrash,
  loadWorkshopMount,
  loadWorkshopPlaceholder,
];

const { t } = useI18n();
const props = defineProps<{ client: HostClient }>();
const store = createControlStore(props.client);
provide(CONTROL_STORE_KEY, store);
const { domain, activeMenu, notice, selectedWorkspaceId, sidebarCollapsed } = store;

/// 限流弹窗数据：首次超限时由宿主推送，控制中心展示一次并允许禁用作品。
interface RateLimitAlert {
  workspace_id: string;
  plugin_id: string;
}

const rateLimitAlert = ref<RateLimitAlert | null>(null);
const isNarrow = ref(false);
const overlayOpen = ref(false);
const NARROW_BREAKPOINT = 960;

// 接收宿主限流提示：只保留最新一条，按钮可禁用作品。
function handleRateLimitAlert(data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const workspaceId = data["workspace_id"];
  const pluginId = data["plugin_id"];
  if (typeof workspaceId !== "string" || typeof pluginId !== "string") {
    return;
  }
  rateLimitAlert.value = { workspace_id: workspaceId, plugin_id: pluginId };
}

function dismissRateLimitAlert(): void {
  rateLimitAlert.value = null;
}

function disableRateLimitedPlugin(): void {
  const alert = rateLimitAlert.value;
  if (alert === null) {
    return;
  }
  void store.client.api.plugin
    .set({ workspace_id: alert.workspace_id, plugin_id: alert.plugin_id, enabled: false })
    .catch((error: unknown) => {
      store.setNotice(errorMessage(error));
    })
    .finally(() => {
      rateLimitAlert.value = null;
    });
}

const navGroups = computed(() => CONTROL_NAV[domain.value]);

const placeholderTitle = computed(() => {
  return t(workshopTitleKey(activeMenu.value));
});

const activePage = computed<{ component: Component; props: Record<string, unknown> } | null>(() => {
  if (domain.value === "global") {
    const component = GLOBAL_PAGES[activeMenu.value] ?? GlobalWorkspacePage;
    return { component, props: {} };
  }
  if (domain.value === "workshop") {
    if (activeMenu.value === "mount") {
      return { component: WorkshopMountPage, props: {} };
    }
    return { component: WorkshopPlaceholderPage, props: { title: placeholderTitle.value } };
  }
  if (selectedWorkspaceId.value === null) {
    return null;
  }
  const component = WORKSPACE_PAGES[activeMenu.value] ?? WorkspacePrefsPage;
  return { component, props: {} };
});

const collapsedIcons = computed(() => !isNarrow.value && sidebarCollapsed.value);

const sidebarClass = computed(() => {
  if (isNarrow.value) {
    return [
      "absolute inset-y-0 left-0 z-40 w-[240px] p-3 shadow-xl transition-transform duration-200 ease-out",
      overlayOpen.value ? "translate-x-0" : "-translate-x-full",
    ];
  }
  return [
    "relative z-10 p-3 transition-[width,padding] duration-200 ease-out",
    sidebarCollapsed.value ? "w-[60px] px-2" : "w-[220px]",
  ];
});

function selectMenu(menu: string): void {
  store.selectMenu(menu);
  if (isNarrow.value) {
    overlayOpen.value = false;
  }
}

function updateViewport(): void {
  isNarrow.value = window.innerWidth < NARROW_BREAKPOINT;
  if (!isNarrow.value) {
    overlayOpen.value = false;
  }
}

async function toggleSidebar(): Promise<void> {
  if (isNarrow.value) {
    overlayOpen.value = !overlayOpen.value;
    return;
  }
  const next = !sidebarCollapsed.value;
  store.setSidebarCollapsed(next);
  try {
    await props.client.api.settings.set({ control_sidebar_collapsed: next });
  } catch (error) {
    store.setNotice(errorMessage(error));
  }
}

async function loadSidebarPreference(): Promise<void> {
  try {
    const result = await props.client.api.settings.get();
    store.setSidebarCollapsed(result.settings.control_sidebar_collapsed);
  } catch {
    // 读取失败保持默认展开，不阻塞控制中心。
  }
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && isNarrow.value && overlayOpen.value) {
    overlayOpen.value = false;
  }
}

// 处理 openUrl 的 settings/open 定位推送：切到对应工作区作品管理并高亮目标作品。
function handleSettingsOpen(data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const workspaceId = data["workspace_id"];
  const pluginId = data["plugin_id"];
  const panel = data["panel"];
  if (typeof workspaceId !== "string" || typeof pluginId !== "string") {
    return;
  }
  store.openWorkspaceDomain(workspaceId, "plugins");
  const previousNonce = store.settingsFocus.value?.nonce ?? 0;
  store.settingsFocus.value = {
    workspace_id: workspaceId,
    plugin_id: pluginId,
    panel: typeof panel === "string" ? panel : "permissions",
    nonce: previousNonce + 1,
  };
}

const unsubscribers: Array<() => void> = [];

unsubscribers.push(
  store.events.subscribe("workspaces-changed", () => {
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  }),
  store.events.subscribe("settings-open", (_event, data) => {
    handleSettingsOpen(data);
  }),
  store.events.subscribe("plugin-rate-limit", (_event, data) => {
    handleRateLimitAlert(data);
  }),
  store.events.subscribe("theme-changed", (_event, data) => {
    if (data !== null && typeof data === "object" && !Array.isArray(data)) {
      const workspaceId = (data as Record<string, unknown>)["workspace_id"];
      if (workspaceId === null || workspaceId === undefined) {
        void refreshThemeLinks(props.client);
      }
    }
  }),
);

function prefetchPages(): void {
  for (const load of PAGE_PREFETCHERS) {
    void load().catch(() => {
      // 预取失败不影响后续按需加载。
    });
  }
}

onMounted(() => {
  updateViewport();
  window.addEventListener("resize", updateViewport);
  window.addEventListener("keydown", handleKeydown);
  void loadSidebarPreference();
  void store.refreshWorkspaces(null);
  if (typeof window.requestIdleCallback === "function") {
    window.requestIdleCallback(prefetchPages, { timeout: 2500 });
  } else {
    window.setTimeout(prefetchPages, 1200);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("resize", updateViewport);
  window.removeEventListener("keydown", handleKeydown);
  for (const unsubscribe of unsubscribers) {
    unsubscribe();
  }
  unsubscribers.length = 0;
  store.events.dispose();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden"
  >
    <WindowTitleBar :client="client" :title="t('labels.control_window_title')">
      <template #leading>
        <button
          type="button"
          class="cogx-titlebar__btn cogx-titlebar__btn--leading"
          :aria-label="t('shell.toggleSidebar')"
          :aria-expanded="isNarrow ? overlayOpen : !sidebarCollapsed"
          @click="toggleSidebar"
        >
          <PhSidebarSimple aria-hidden="true" />
        </button>
      </template>
    </WindowTitleBar>
    <header class="flex h-14 shrink-0 items-center gap-3 border-b border-border bg-background px-4">
      <ControlDomainSwitcher />
    </header>
    <Alert v-if="notice !== null" class="mx-6 mt-4 w-auto shrink-0">
      <AlertDescription class="cogx-selectable">{{ notice }}</AlertDescription>
    </Alert>
    <div class="relative flex min-h-0 flex-1">
      <div
        v-if="isNarrow && overlayOpen"
        class="absolute inset-0 z-30 bg-black/25"
        @click="overlayOpen = false"
      ></div>
      <aside
        class="flex shrink-0 flex-col gap-4 overflow-hidden border-r border-sidebar-border bg-sidebar text-sidebar-foreground"
        :class="sidebarClass"
      >
        <ScrollArea class="min-h-0 flex-1">
          <nav v-for="group in navGroups" :key="group.id" class="flex flex-col gap-1">
            <p v-if="!collapsedIcons" class="px-2 pb-1 text-xs font-medium text-muted-foreground">
              {{ t(group.labelKey) }}
            </p>
            <Button
              v-for="item in group.items"
              :key="item.id"
              variant="ghost"
              class="w-full rounded-lg px-2.5 text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
              :class="[
                activeMenu === item.id
                  ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
                  : '',
                collapsedIcons ? 'justify-center px-0' : 'justify-start gap-2',
              ]"
              :title="collapsedIcons ? t(item.labelKey) : undefined"
              :aria-label="t(item.labelKey)"
              @click="selectMenu(item.id)"
            >
              <component :is="item.icon" class="size-4 shrink-0" />
              <span v-if="!collapsedIcons" class="truncate">{{ t(item.labelKey) }}</span>
            </Button>
          </nav>
        </ScrollArea>
      </aside>
      <main class="cogx-scroll-area min-w-0 flex-1 overflow-y-auto bg-background">
        <div class="mx-auto flex w-full max-w-[1120px] flex-col gap-6 px-6 py-6">
          <Card v-if="domain === 'workspace' && selectedWorkspaceId === null">
            <CardContent class="px-6 text-sm text-muted-foreground">
              {{ t("shell.noWorkspace") }}
            </CardContent>
          </Card>
          <KeepAlive v-else>
            <component
              :is="activePage?.component"
              v-if="activePage !== null"
              v-bind="activePage.props"
            />
          </KeepAlive>
        </div>
      </main>
    </div>
    <Dialog
      :open="rateLimitAlert !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            dismissRateLimitAlert();
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("rateLimitAlert.title") }}</DialogTitle>
          <DialogDescription class="cogx-selectable break-all">
            {{
              rateLimitAlert !== null
                ? t("rateLimitAlert.message", { plugin: rateLimitAlert.plugin_id })
                : ""
            }}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter class="gap-2">
          <Button variant="outline" @click="dismissRateLimitAlert()">
            {{ t("rateLimitAlert.dismiss") }}
          </Button>
          <Button variant="destructive" @click="disableRateLimitedPlugin()">
            {{ t("rateLimitAlert.disable") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
