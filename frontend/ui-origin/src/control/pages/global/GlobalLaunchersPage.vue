<script setup lang="ts">
// 全局管理 → 程序启动器：扫描系统应用（结果与图标缓存在缓存目录）、手动添加、搜索筛选、编辑能力、隐藏与取消隐藏。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LauncherUpdateParams } from "@cogx/shared/types/LauncherUpdateParams";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { errorMessage } from "@cogx/ui-api";
import {
  PhArrowsClockwise,
  PhEyeSlash,
  PhPencilSimple,
  PhPlus,
  PhRocketLaunch,
  PhTrash,
} from "@phosphor-icons/vue";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { launcherIconUrl } from "@src/ui/launcher-icon";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import LauncherEditDialog from "@src/control/pages/global/LauncherEditDialog.vue";

const SOURCE_OPTIONS = ["all", "start_menu", "registry", "steam", "applications", "manual"];
const CAPABILITY_OPTIONS = ["all", "directory", "files"];

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();

const launchers = ref<LauncherView[]>([]);
const hiddenLaunchers = ref<LauncherView[]>([]);
const scannedAt = ref<number | null>(null);
const loading = ref(false);
const scanning = ref(false);
const adding = ref(false);
const actionBusy = ref(false);
const hidingId = ref<string | null>(null);
const unhidingId = ref<string | null>(null);
const editing = ref<LauncherView | null>(null);
const savingEdit = ref(false);
const autoScanned = ref(false);
const searchText = ref("");
const sourceFilter = ref("all");
const capabilityFilter = ref("all");
const hiddenDialogOpen = ref(false);
const failedIcons = ref<{ [launcherId: string]: boolean }>({});
// 列表请求代际编号：只采纳最新一次响应，避免快速操作时旧响应覆盖新状态。
let loadGeneration = 0;

// 内置资源管理器与终端永远存在且不落盘，管理页不罗列，仅保留在打开方式下拉中可选。
const visibleLaunchers = computed(() =>
  launchers.value.filter((launcher) => launcher.source !== "builtin"),
);

const scannedCount = computed(
  () => visibleLaunchers.value.filter((launcher) => launcher.source !== "manual").length,
);

const sortedLaunchers = computed(() => {
  const keyword = searchText.value.trim().toLowerCase();
  const items = visibleLaunchers.value.filter((launcher) => {
    if (sourceFilter.value !== "all" && launcher.source !== sourceFilter.value) {
      return false;
    }
    if (capabilityFilter.value === "directory" && !launcher.open_directory) {
      return false;
    }
    if (capabilityFilter.value === "files" && launcher.open_files.length === 0) {
      return false;
    }
    if (keyword.length === 0) {
      return true;
    }
    const haystack = [
      launcher.name,
      launcher.launcher_id,
      launcher.target,
      launcher.install_dir ?? "",
      launcher.publisher ?? "",
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(keyword);
  });
  items.sort((left, right) => left.name.localeCompare(right.name));
  return items;
});

async function load(): Promise<void> {
  const generation = ++loadGeneration;
  loading.value = true;
  try {
    const result = await api.launcher.list();
    if (generation !== loadGeneration) {
      return;
    }
    launchers.value = result.launchers;
    hiddenLaunchers.value = result.hidden;
    scannedAt.value = result.scanned_at;
    if (!result.scanned && !autoScanned.value) {
      autoScanned.value = true;
      void rescan(true);
    }
  } catch (error) {
    if (generation === loadGeneration) {
      notice.value = errorMessage(error);
    }
  } finally {
    if (generation === loadGeneration) {
      loading.value = false;
    }
  }
}

async function rescan(silent = false): Promise<void> {
  if (scanning.value) {
    return;
  }
  scanning.value = true;
  const generation = ++loadGeneration;
  if (!silent) {
    notice.value = null;
  }
  try {
    const result = await api.launcher.scan();
    if (generation !== loadGeneration) {
      return;
    }
    launchers.value = result.launchers;
    hiddenLaunchers.value = result.hidden;
    scannedAt.value = result.scanned_at;
    if (!silent) {
      notice.value = t("globalLaunchers.scanned", { count: result.launchers.length });
    }
  } catch (error) {
    if (!silent && generation === loadGeneration) {
      notice.value = errorMessage(error);
    }
  } finally {
    scanning.value = false;
    if (generation === loadGeneration) {
      loading.value = false;
    }
  }
}

// 调用后端解析并保存手动添加的程序启动器路径。
async function addLauncher(path: string): Promise<void> {
  if (adding.value) {
    return;
  }
  adding.value = true;
  notice.value = null;
  try {
    await api.launcher.add({ path });
    await load();
    notice.value = t("globalLaunchers.added");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    adding.value = false;
  }
}

async function pickLauncherFile(): Promise<void> {
  if (adding.value) {
    return;
  }
  try {
    const picked = await api.dialog.pick_files({ title: t("globalLaunchers.pickFileTitle") });
    const path = picked.paths[0];
    if (path === undefined || path.length === 0) {
      return;
    }
    await addLauncher(path);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function pickLauncherDirectory(): Promise<void> {
  if (adding.value) {
    return;
  }
  try {
    const picked = await api.dialog.pick_directory({ title: t("globalLaunchers.pickDirTitle") });
    if (picked.path === null || picked.path.length === 0) {
      return;
    }
    await addLauncher(picked.path);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 扫描项点「隐藏」：写入 launchers.json 的隐藏标记并从列表移除；手动添加项点「删除」：真正删除记录。
// 成功后直接更新本地列表并作废旧的在途请求，不再二次拉取，避免竞态。
async function removeLauncher(launcher: LauncherView): Promise<void> {
  if (actionBusy.value || launcher.source === "builtin") {
    return;
  }
  actionBusy.value = true;
  hidingId.value = launcher.launcher_id;
  notice.value = null;
  try {
    await api.launcher.delete({ launcher_id: launcher.launcher_id });
    loadGeneration += 1;
    launchers.value = launchers.value.filter((item) => item.launcher_id !== launcher.launcher_id);
    if (launcher.source === "manual") {
      notice.value = t("globalLaunchers.deleted");
    } else if (!hiddenLaunchers.value.some((item) => item.launcher_id === launcher.launcher_id)) {
      hiddenLaunchers.value = [...hiddenLaunchers.value, launcher];
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    hidingId.value = null;
    actionBusy.value = false;
  }
}

// 取消隐藏：清除 launchers.json 的隐藏标记并恢复出现在列表与打开方式下拉框中。
async function unhideLauncher(launcher: LauncherView): Promise<void> {
  if (actionBusy.value) {
    return;
  }
  actionBusy.value = true;
  unhidingId.value = launcher.launcher_id;
  notice.value = null;
  try {
    await api.launcher.unhide({ launcher_id: launcher.launcher_id });
    loadGeneration += 1;
    hiddenLaunchers.value = hiddenLaunchers.value.filter(
      (item) => item.launcher_id !== launcher.launcher_id,
    );
    if (!launchers.value.some((item) => item.launcher_id === launcher.launcher_id)) {
      launchers.value = [...launchers.value, launcher];
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    unhidingId.value = null;
    actionBusy.value = false;
  }
}

function openEdit(launcher: LauncherView): void {
  editing.value = launcher;
}

async function saveEdit(params: LauncherUpdateParams): Promise<void> {
  if (savingEdit.value || actionBusy.value) {
    return;
  }
  savingEdit.value = true;
  notice.value = null;
  try {
    await api.launcher.update(params);
    editing.value = null;
    await load();
    notice.value = t("globalLaunchers.updated");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingEdit.value = false;
  }
}

function sourceLabel(source: LauncherView["source"]): string {
  return t(`globalLaunchers.source.${source}`);
}

function capabilityLabel(capability: string): string {
  if (capability === "all") {
    return t("globalLaunchers.filterCapabilityAll");
  }
  if (capability === "directory") {
    return t("globalLaunchers.filterCapabilityDirectory");
  }
  return t("globalLaunchers.filterCapabilityFiles");
}

function iconUrlFor(launcher: LauncherView): string | null {
  if (failedIcons.value[launcher.launcher_id] === true) {
    return null;
  }
  return launcherIconUrl(launcher.icon);
}

function markIconFailed(launcher: LauncherView): void {
  failedIcons.value = { ...failedIcons.value, [launcher.launcher_id]: true };
}

function fileCapabilityLabel(launcher: LauncherView): string {
  if (launcher.open_files.length === 0) {
    return t("globalLaunchers.filesNone");
  }
  if (launcher.open_files.includes("*")) {
    return t("globalLaunchers.filesAll");
  }
  return launcher.open_files.join(" ");
}

const scanStatusText = computed(() => {
  if (scannedAt.value === null) {
    return t("globalLaunchers.neverScanned");
  }
  return t("globalLaunchers.lastScan", {
    time: formatTime(scannedAt.value),
    count: scannedCount.value,
  });
});

useActivePage({
  domain: "global",
  menu: "launchers",
  refresh: load,
});
</script>

<template>
  <PageShell
    block="cogx-page-global-launchers"
    :title="t('globalLaunchers.title')"
    :description="t('globalLaunchers.desc')"
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-global-launchers__hidden-button"
        :disabled="loading || hiddenLaunchers.length === 0"
        @click="hiddenDialogOpen = true"
      >
        <PhEyeSlash class="cogx-page-global-launchers__hidden-icon size-4" />
        {{ t("globalLaunchers.hiddenButton", { count: hiddenLaunchers.length }) }}
      </Button>
      <Button
        variant="outline"
        bem="cogx-page-global-launchers__scan-button"
        :loading="scanning"
        :disabled="adding"
        @click="rescan()"
      >
        <PhArrowsClockwise class="cogx-page-global-launchers__scan-icon size-4" />
        {{ t("globalLaunchers.scan") }}
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button
            bem="cogx-page-global-launchers__add-button"
            :loading="adding"
            :disabled="scanning"
          >
            <PhPlus class="cogx-page-global-launchers__add-icon size-4" />
            {{ t("globalLaunchers.add") }}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="min-w-44">
          <DropdownMenuItem @select.prevent="pickLauncherFile">
            {{ t("globalLaunchers.addFile") }}
          </DropdownMenuItem>
          <DropdownMenuItem @select.prevent="pickLauncherDirectory">
            {{ t("globalLaunchers.addDirectory") }}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </template>
    <SectionCard block="cogx-page-global-launchers__filter-card">
      <div class="cogx-page-global-launchers__filters flex flex-wrap items-center gap-2">
        <Input
          v-model="searchText"
          class="cogx-page-global-launchers__search max-w-xs flex-1"
          :placeholder="t('globalLaunchers.searchPlaceholder')"
        />
        <Select v-model="sourceFilter">
          <SelectTrigger size="sm" class="w-36">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="source in SOURCE_OPTIONS" :key="source" :value="source">
              {{
                source === "all"
                  ? t("globalLaunchers.filterSourceAll")
                  : t(`globalLaunchers.source.${source}`)
              }}
            </SelectItem>
          </SelectContent>
        </Select>
        <Select v-model="capabilityFilter">
          <SelectTrigger size="sm" class="w-40">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem
              v-for="capability in CAPABILITY_OPTIONS"
              :key="capability"
              :value="capability"
            >
              {{ capabilityLabel(capability) }}
            </SelectItem>
          </SelectContent>
        </Select>
        <span class="cogx-page-global-launchers__scan-status ml-auto text-xs text-muted-foreground">
          {{ scanStatusText }}
        </span>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-global-launchers__list-card">
      <div
        v-if="!loading && visibleLaunchers.length === 0"
        class="cogx-page-global-launchers__empty"
      >
        <EmptyState :title="t('globalLaunchers.empty')" />
      </div>
      <div v-else-if="sortedLaunchers.length === 0" class="cogx-page-global-launchers__empty">
        <EmptyState :title="t('globalLaunchers.emptyFiltered')" />
      </div>
      <div v-else class="cogx-page-global-launchers__cards grid grid-cols-1 gap-2 lg:grid-cols-2">
        <article
          v-for="launcher in sortedLaunchers"
          :key="launcher.launcher_id"
          class="cogx-page-global-launchers__card flex min-w-0 gap-3 rounded-lg border border-border/70 bg-card/60 p-3"
        >
          <span
            class="cogx-page-global-launchers__icon flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-border/70 bg-muted/40"
          >
            <img
              v-if="iconUrlFor(launcher) !== null"
              :src="iconUrlFor(launcher) ?? ''"
              alt=""
              class="size-8 object-contain"
              @error="markIconFailed(launcher)"
            />
            <PhRocketLaunch v-else class="size-5 text-muted-foreground" />
          </span>
          <div class="cogx-page-global-launchers__card-body flex min-w-0 flex-1 flex-col gap-1.5">
            <div
              class="cogx-page-global-launchers__card-head flex items-start justify-between gap-2"
            >
              <div class="cogx-page-global-launchers__identity flex min-w-0 flex-col gap-0.5">
                <span
                  class="cogx-page-global-launchers__name truncate text-sm font-medium text-foreground"
                  :title="launcher.name"
                  >{{ launcher.name }}</span
                >
                <span
                  class="cogx-page-global-launchers__meta flex flex-wrap items-center gap-1 text-xs text-muted-foreground"
                >
                  <Badge variant="outline">{{ sourceLabel(launcher.source) }}</Badge>
                  <span class="cogx-selectable truncate">{{ launcher.launcher_id }}</span>
                </span>
              </div>
              <div class="cogx-page-global-launchers__actions flex shrink-0 items-center gap-1">
                <Button
                  variant="outline"
                  size="xs"
                  bem="cogx-page-global-launchers__edit-button"
                  :disabled="actionBusy"
                  @click="openEdit(launcher)"
                >
                  <PhPencilSimple class="cogx-page-global-launchers__edit-icon size-3.5" />
                  {{ t("globalLaunchers.edit") }}
                </Button>
                <Button
                  v-if="launcher.source === 'manual'"
                  variant="destructive"
                  size="xs"
                  bem="cogx-page-global-launchers__delete-button"
                  :loading="hidingId === launcher.launcher_id"
                  :disabled="actionBusy"
                  @click="removeLauncher(launcher)"
                >
                  <PhTrash class="cogx-page-global-launchers__delete-icon size-3.5" />
                  {{ t("globalLaunchers.delete") }}
                </Button>
                <Button
                  v-else
                  variant="outline"
                  size="xs"
                  bem="cogx-page-global-launchers__hide-button"
                  :loading="hidingId === launcher.launcher_id"
                  :disabled="actionBusy"
                  @click="removeLauncher(launcher)"
                >
                  <PhEyeSlash class="cogx-page-global-launchers__hide-icon size-3.5" />
                  {{ t("globalLaunchers.hide") }}
                </Button>
              </div>
            </div>
            <div class="cogx-page-global-launchers__capabilities flex flex-wrap gap-1">
              <Badge v-if="launcher.open_directory" variant="secondary">
                {{ t("globalLaunchers.capDirectory") }}
              </Badge>
              <Badge
                v-if="launcher.open_files.length > 0"
                variant="secondary"
                class="cogx-page-global-launchers__files-badge"
              >
                {{ fileCapabilityLabel(launcher) }}
              </Badge>
              <span
                v-if="!launcher.open_directory && launcher.open_files.length === 0"
                class="text-xs text-muted-foreground"
              >
                {{ t("globalLaunchers.capNone") }}
              </span>
            </div>
          </div>
        </article>
      </div>
    </SectionCard>
    <Dialog
      :open="hiddenDialogOpen"
      @update:open="
        (open: boolean) => {
          hiddenDialogOpen = open;
        }
      "
    >
      <DialogContent class="cogx-page-global-launchers__hidden-dialog sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{{ t("globalLaunchers.hiddenDialogTitle") }}</DialogTitle>
          <DialogDescription>{{ t("globalLaunchers.hiddenDialogDesc") }}</DialogDescription>
        </DialogHeader>
        <div
          v-if="hiddenLaunchers.length === 0"
          class="cogx-page-global-launchers__hidden-empty py-6 text-center text-xs text-muted-foreground"
        >
          {{ t("globalLaunchers.hiddenEmpty") }}
        </div>
        <div
          v-else
          class="cogx-page-global-launchers__hidden-list flex max-h-96 flex-col gap-2 overflow-y-auto"
        >
          <article
            v-for="launcher in hiddenLaunchers"
            :key="`hidden-${launcher.launcher_id}`"
            class="cogx-page-global-launchers__hidden-card flex min-w-0 items-center gap-3 rounded-lg border border-border/70 bg-card/60 p-2.5"
          >
            <PluginAvatar
              :icon-url="iconUrlFor(launcher)"
              :title="launcher.name"
              :seed="launcher.launcher_id"
              size="sm"
            />
            <div class="cogx-page-global-launchers__hidden-body min-w-0 flex-1">
              <p
                class="cogx-page-global-launchers__hidden-name truncate text-sm font-medium text-foreground"
                :title="launcher.name"
              >
                {{ launcher.name }}
              </p>
              <p
                class="cogx-page-global-launchers__hidden-meta flex flex-wrap items-center gap-1 text-xs text-muted-foreground"
              >
                <Badge variant="outline">{{ sourceLabel(launcher.source) }}</Badge>
                <span class="cogx-selectable truncate">{{ launcher.launcher_id }}</span>
              </p>
            </div>
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-global-launchers__unhide-button"
              :loading="unhidingId === launcher.launcher_id"
              :disabled="actionBusy"
              @click="unhideLauncher(launcher)"
            >
              {{ t("globalLaunchers.unhide") }}
            </Button>
          </article>
        </div>
        <DialogFooter>
          <Button
            variant="outline"
            bem="cogx-page-global-launchers__hidden-close-button"
            @click="hiddenDialogOpen = false"
          >
            {{ t("globalLaunchers.close") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <LauncherEditDialog
      :launcher="editing"
      :saving="savingEdit"
      @update:open="
        (open: boolean) => {
          if (!open) {
            editing = null;
          }
        }
      "
      @save="saveEdit"
    />
  </PageShell>
</template>
