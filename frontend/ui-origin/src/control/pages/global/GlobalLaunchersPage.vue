<script setup lang="ts">
// 全局管理 → 启动器管理：扫描系统应用、手动添加、编辑名称/图标/参数/能力与删除。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LauncherUpdateParams } from "@cogx/shared/types/LauncherUpdateParams";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { errorMessage } from "@cogx/ui-api";
import {
  PhArrowsClockwise,
  PhPencilSimple,
  PhPlus,
  PhRocketLaunch,
  PhTrash,
} from "@phosphor-icons/vue";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import LauncherEditDialog from "@src/control/pages/global/LauncherEditDialog.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();

const launchers = ref<LauncherView[]>([]);
const loading = ref(false);
const scanning = ref(false);
const adding = ref(false);
const deletingId = ref<string | null>(null);
const editing = ref<LauncherView | null>(null);
const savingEdit = ref(false);
const autoScanned = ref(false);

const sortedLaunchers = computed(() => {
  const items = [...launchers.value];
  items.sort((left, right) => {
    const leftBuiltin = left.source === "builtin" ? 0 : 1;
    const rightBuiltin = right.source === "builtin" ? 0 : 1;
    if (leftBuiltin !== rightBuiltin) {
      return leftBuiltin - rightBuiltin;
    }
    return left.name.localeCompare(right.name);
  });
  return items;
});

async function load(): Promise<void> {
  loading.value = true;
  try {
    const result = await api.launcher.list();
    launchers.value = result.launchers;
    if (!result.scanned && !autoScanned.value) {
      autoScanned.value = true;
      void rescan(true);
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function rescan(silent = false): Promise<void> {
  if (scanning.value) {
    return;
  }
  scanning.value = true;
  if (!silent) {
    notice.value = null;
  }
  try {
    const result = await api.launcher.scan();
    launchers.value = result.launchers;
    if (!silent) {
      notice.value = t("globalLaunchers.scanned", { count: result.launchers.length });
    }
  } catch (error) {
    if (!silent) {
      notice.value = errorMessage(error);
    }
  } finally {
    scanning.value = false;
  }
}

// 调用后端解析并保存手动添加的启动器路径。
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

async function removeLauncher(launcher: LauncherView): Promise<void> {
  if (deletingId.value !== null || launcher.source === "builtin") {
    return;
  }
  deletingId.value = launcher.launcher_id;
  notice.value = null;
  try {
    await api.launcher.delete({ launcher_id: launcher.launcher_id });
    await load();
    notice.value = t("globalLaunchers.deleted");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    deletingId.value = null;
  }
}

function openEdit(launcher: LauncherView): void {
  editing.value = launcher;
}

async function saveEdit(params: LauncherUpdateParams): Promise<void> {
  if (savingEdit.value) {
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

function renderableIcon(icon: string | null): string | null {
  if (icon === null) {
    return null;
  }
  if (icon.startsWith("http://") || icon.startsWith("https://") || icon.startsWith("data:")) {
    return icon;
  }
  return null;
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
    <SectionCard block="cogx-page-global-launchers__table-card">
      <div v-if="!loading && launchers.length === 0" class="cogx-page-global-launchers__empty">
        <EmptyState :title="t('globalLaunchers.empty')" />
      </div>
      <div v-else class="cogx-page-global-launchers__table-wrap overflow-x-auto">
        <table
          class="cogx-page-global-launchers__table w-full min-w-[760px] border-collapse text-xs"
        >
          <thead class="cogx-page-global-launchers__table-head">
            <tr class="border-b border-border text-left text-muted-foreground">
              <th class="px-2 py-2 font-medium">{{ t("globalLaunchers.colLauncher") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalLaunchers.colCapabilities") }}</th>
              <th class="px-2 py-2 font-medium">{{ t("globalLaunchers.colTarget") }}</th>
              <th class="px-2 py-2 text-right font-medium">
                {{ t("globalLaunchers.colActions") }}
              </th>
            </tr>
          </thead>
          <tbody class="cogx-page-global-launchers__table-body">
            <tr
              v-for="launcher in sortedLaunchers"
              :key="launcher.launcher_id"
              class="border-b border-border/50 last:border-b-0"
            >
              <td class="px-2 py-2 align-top">
                <div class="cogx-page-global-launchers__identity flex items-center gap-2">
                  <span
                    class="cogx-page-global-launchers__icon flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-md border border-border/70 bg-muted/40"
                  >
                    <img
                      v-if="renderableIcon(launcher.icon) !== null"
                      :src="renderableIcon(launcher.icon) ?? ''"
                      alt=""
                      class="size-6 object-contain"
                    />
                    <PhRocketLaunch v-else class="size-4 text-muted-foreground" />
                  </span>
                  <div
                    class="cogx-page-global-launchers__identity-body flex min-w-0 flex-col gap-0.5"
                  >
                    <span class="truncate font-medium text-foreground">{{ launcher.name }}</span>
                    <span class="flex flex-wrap items-center gap-1 text-muted-foreground">
                      <Badge variant="outline">{{ sourceLabel(launcher.source) }}</Badge>
                      <span class="cogx-selectable truncate">{{ launcher.launcher_id }}</span>
                    </span>
                  </div>
                </div>
              </td>
              <td class="px-2 py-2 align-top">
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
                    class="text-muted-foreground"
                  >
                    {{ t("globalLaunchers.capNone") }}
                  </span>
                </div>
              </td>
              <td class="px-2 py-2 align-top">
                <span
                  class="cogx-page-global-launchers__target cogx-selectable block max-w-[320px] truncate text-muted-foreground"
                  :title="launcher.target"
                >
                  {{ launcher.target }}
                </span>
              </td>
              <td class="px-2 py-2 align-top">
                <div class="cogx-page-global-launchers__actions flex justify-end gap-1.5">
                  <Button
                    variant="outline"
                    size="sm"
                    bem="cogx-page-global-launchers__edit-button"
                    :disabled="deletingId !== null"
                    @click="openEdit(launcher)"
                  >
                    <PhPencilSimple class="cogx-page-global-launchers__edit-icon size-3.5" />
                    {{ t("globalLaunchers.edit") }}
                  </Button>
                  <Button
                    v-if="launcher.source !== 'builtin'"
                    variant="destructive"
                    size="sm"
                    bem="cogx-page-global-launchers__delete-button"
                    :loading="deletingId === launcher.launcher_id"
                    :disabled="deletingId !== null && deletingId !== launcher.launcher_id"
                    @click="removeLauncher(launcher)"
                  >
                    <PhTrash class="cogx-page-global-launchers__delete-icon size-3.5" />
                    {{ t("globalLaunchers.delete") }}
                  </Button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </SectionCard>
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
