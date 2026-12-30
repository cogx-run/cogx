<script setup lang="ts">
// 工作区 → 插件坞：形态设置、分类标签（默认分类固定 + 自定义分类增删与拖拽排序）与条目卡片筛选/拖拽排序/标签设置。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { DockCategory } from "@cogx/shared/types/DockCategory";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { errorMessage } from "@cogx/ui-api";
import { PhArrowClockwise, PhPlus, PhX } from "@phosphor-icons/vue";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import {
  DEFAULT_DOCK_CATEGORY_IDS,
  HIDDEN_CATEGORY_ID,
  buildAllDockEntries,
  buildDockItemsAfterReorder,
  dockCategoryOrder,
  dockEntryCustomCategory,
  dockEntryDefaultCategory,
  dockEntryIconUrl,
  filterDockEntriesByCategory,
  isDockEntryHidden,
  reorderCategoryOrder,
  reorderDockEntries,
  withDockCategoryAdded,
  withDockCategoryRemoved,
  withDockEntryTag,
} from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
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
import SettingRow from "@src/components/common/SettingRow.vue";

const CATEGORY_NAME_MAX_LENGTH = 32;

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, dock, plugins, presets } = store;

const launchers = ref<LauncherView[]>([]);
const loading = ref(false);
const detaching = ref(false);
const activeCategory = ref<string>("plugin");
const addDialogOpen = ref(false);
const newCategoryName = ref("");
const addCategoryError = ref<string | null>(null);
const pendingDeleteCategory = ref<DockCategory | null>(null);
const draggedCategoryId = ref<string | null>(null);
const draggedEntryKey = ref<string | null>(null);
const toast = useToastNotice();

const { busy, run } = usePageNotice();

// 分类标签顺序：默认分类与自定义分类按用户顺序排列。
const categoryOrder = computed(() => dockCategoryOrder(dock.value));

// 分类标签视图：区分默认分类（无删除按钮）与自定义分类（可删除）。
const categoryTags = computed(() =>
  categoryOrder.value.map((categoryId) => ({
    id: categoryId,
    name: categoryName(categoryId),
    builtin: isDefaultCategory(categoryId),
  })),
);

const entries = computed(() =>
  buildAllDockEntries(plugins.value, presets.value, launchers.value, dock.value.items),
);
const filteredEntries = computed(() =>
  filterDockEntriesByCategory(entries.value, activeCategory.value, dock.value),
);

// 分类标签文案：默认分类走翻译，自定义分类取用户填写的名称。
function categoryName(categoryId: string): string {
  switch (categoryId) {
    case "plugin":
      return t("workspaceDock.defaultCategories.plugin");
    case "weblet":
      return t("workspaceDock.defaultCategories.weblet");
    case "preset":
      return t("workspaceDock.defaultCategories.preset");
    case "launcher":
      return t("workspaceDock.defaultCategories.launcher");
    case "hidden":
      return t("workspaceDock.defaultCategories.hidden");
    default: {
      const found = dock.value.categories.find((category) => category.category_id === categoryId);
      return found?.name ?? categoryId;
    }
  }
}

function isDefaultCategory(categoryId: string): boolean {
  return (DEFAULT_DOCK_CATEGORY_IDS as readonly string[]).includes(categoryId);
}

function categoryCount(categoryId: string): number {
  return filterDockEntriesByCategory(entries.value, categoryId, dock.value).length;
}

function defaultCategoryLabel(entry: DockEntry): string {
  return categoryName(dockEntryDefaultCategory(entry));
}

// 条目类型与标识文案。
function entryMeta(entry: DockEntry): string {
  if (entry.kind === "plugin") {
    return t("workspaceDock.kindPlugin", { id: entry.id });
  }
  if (entry.kind === "preset") {
    return t("workspaceDock.kindPreset", { id: entry.id });
  }
  return t("workspaceDock.kindLauncher", { id: entry.id });
}

// 条目自定义分类下拉框当前值：未归属自定义分类时为 none（隐藏由独立按钮控制）。
function customTagOf(entry: DockEntry): string {
  return dockEntryCustomCategory(dock.value, entry) ?? "none";
}

function setCustomTag(entry: DockEntry, value: string): void {
  if (busy.value) {
    return;
  }
  const tag = value === "none" ? null : value;
  void saveDock(withDockEntryTag(dock.value, entry, tag));
}

// 隐藏/显示独立按钮：隐藏后条目只在「隐藏」筛选标签下出现，显示则清除隐藏标签。
function toggleHidden(entry: DockEntry): void {
  if (busy.value) {
    return;
  }
  const tag = isDockEntryHidden(dock.value, entry) ? null : HIDDEN_CATEGORY_ID;
  void saveDock(withDockEntryTag(dock.value, entry, tag));
}

// 条目拖拽排序：按下时记录拖拽源，放到目标卡片上后把源移动到目标位置并保存。
function onEntryDragStart(entry: DockEntry, event: DragEvent): void {
  if (busy.value) {
    event.preventDefault();
    return;
  }
  draggedEntryKey.value = entry.key;
  event.dataTransfer?.setData("text/plain", entry.key);
  if (event.dataTransfer !== null) {
    event.dataTransfer.effectAllowed = "move";
  }
}

function onEntryDrop(target: DockEntry, event: DragEvent): void {
  event.preventDefault();
  const sourceKey = draggedEntryKey.value ?? event.dataTransfer?.getData("text/plain") ?? null;
  draggedEntryKey.value = null;
  if (sourceKey === null || busy.value) {
    return;
  }
  const reordered = reorderDockEntries(entries.value, sourceKey, target.key);
  if (reordered === null) {
    return;
  }
  const items = buildDockItemsAfterReorder(reordered, dock.value.items);
  void saveDock({ ...dock.value, items });
}

async function refresh(): Promise<void> {
  loading.value = true;
  try {
    await Promise.all([
      store.refreshPlugins(),
      store.refreshPresets(),
      store.refreshDock(),
      loadLaunchers(),
    ]);
  } finally {
    loading.value = false;
  }
}

async function loadLaunchers(): Promise<void> {
  try {
    const result = await api.launcher.list();
    if (!result.scanned) {
      const scanned = await api.launcher.scan();
      launchers.value = scanned.launchers;
      return;
    }
    launchers.value = result.launchers;
  } catch (error) {
    toast.value = errorMessage(error);
  }
}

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

// 生成自定义分类标识：custom.<时间戳><随机串>，冲突时重新生成。
function createCategoryId(): string {
  let candidate = `custom.${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  while (dock.value.categories.some((category) => category.category_id === candidate)) {
    candidate = `custom.${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  }
  return candidate;
}

function openAddCategory(): void {
  newCategoryName.value = "";
  addCategoryError.value = null;
  addDialogOpen.value = true;
}

async function confirmAddCategory(): Promise<void> {
  const name = newCategoryName.value.trim();
  if (name.length === 0 || name.length > CATEGORY_NAME_MAX_LENGTH) {
    addCategoryError.value = t("workspaceDock.categoryNameInvalid");
    return;
  }
  const duplicated = dock.value.categories.some(
    (category) => category.name.toLowerCase() === name.toLowerCase(),
  );
  if (duplicated) {
    addCategoryError.value = t("workspaceDock.categoryDuplicate");
    return;
  }
  addDialogOpen.value = false;
  await saveDock(withDockCategoryAdded(dock.value, { category_id: createCategoryId(), name }));
}

function askDeleteCategory(categoryId: string): void {
  if (busy.value || isDefaultCategory(categoryId)) {
    return;
  }
  pendingDeleteCategory.value = { category_id: categoryId, name: categoryName(categoryId) };
}

async function confirmDeleteCategory(): Promise<void> {
  const category = pendingDeleteCategory.value;
  pendingDeleteCategory.value = null;
  if (category === null) {
    return;
  }
  await saveDock(withDockCategoryRemoved(dock.value, category.category_id));
}

function onCategoryDragStart(categoryId: string, event: DragEvent): void {
  draggedCategoryId.value = categoryId;
  event.dataTransfer?.setData("text/plain", categoryId);
  if (event.dataTransfer !== null) {
    event.dataTransfer.effectAllowed = "move";
  }
}

function onCategoryDrop(targetId: string, event: DragEvent): void {
  event.preventDefault();
  const sourceId = draggedCategoryId.value ?? event.dataTransfer?.getData("text/plain") ?? null;
  draggedCategoryId.value = null;
  if (sourceId === null) {
    return;
  }
  const nextOrder = reorderCategoryOrder(categoryOrder.value, sourceId, targetId);
  if (nextOrder === null) {
    return;
  }
  void saveDock({ ...dock.value, category_order: nextOrder });
}

// 当前筛选分类被删除时回退到插件分类，避免停留在不存在的标签。
watch(categoryOrder, (order) => {
  if (!order.includes(activeCategory.value)) {
    activeCategory.value = "plugin";
  }
});

useActivePage({
  domain: "workspace",
  menu: "dock",
  refresh,
});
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
      block="cogx-page-workspace-dock__categories-card"
      :title="t('workspaceDock.categorySettingsTitle')"
      :description="t('workspaceDock.categorySettingsDesc')"
    >
      <div class="cogx-page-workspace-dock__category-tags flex flex-wrap items-center gap-2">
        <div
          v-for="tag in categoryTags"
          :key="tag.id"
          draggable="true"
          class="cogx-page-workspace-dock__category-tag flex items-center gap-1 rounded-md border px-2 py-1 text-xs"
          :class="[
            tag.id === activeCategory
              ? 'border-primary bg-primary/10 text-foreground'
              : 'border-border/70 bg-muted/30 text-muted-foreground',
            draggedCategoryId === tag.id ? 'opacity-50' : '',
          ]"
          :data-dock-category-tag="tag.id"
          @dragstart="onCategoryDragStart(tag.id, $event)"
          @dragover.prevent
          @drop="onCategoryDrop(tag.id, $event)"
          @dragend="draggedCategoryId = null"
        >
          <span class="cogx-page-workspace-dock__category-name">{{ tag.name }}</span>
          <button
            v-if="!tag.builtin"
            type="button"
            class="cogx-page-workspace-dock__category-remove cogx-hover cogx-hover--subtle flex size-4 items-center justify-center rounded text-muted-foreground"
            :title="t('workspaceDock.categoryDeleteConfirm')"
            :aria-label="t('workspaceDock.categoryDeleteConfirm')"
            @click.stop="askDeleteCategory(tag.id)"
          >
            <PhX class="size-3" aria-hidden="true" />
          </button>
        </div>
        <Button
          variant="outline"
          size="xs"
          bem="cogx-page-workspace-dock__category-add-button"
          :disabled="busy"
          @click="openAddCategory"
        >
          <PhPlus class="cogx-page-workspace-dock__category-add-icon size-3.5" />
          {{ t("workspaceDock.categoryAdd") }}
        </Button>
      </div>
      <p class="cogx-page-workspace-dock__category-hint mt-2 text-xs text-muted-foreground">
        {{ t("workspaceDock.categoryDragHint") }}
      </p>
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
      <div class="cogx-page-workspace-dock__filters flex flex-wrap items-center gap-1.5">
        <Button
          v-for="tag in categoryTags"
          :key="`filter-${tag.id}`"
          size="xs"
          :variant="activeCategory === tag.id ? 'default' : 'outline'"
          bem="cogx-page-workspace-dock__filter-tab"
          :data-dock-filter="tag.id"
          @click="activeCategory = tag.id"
        >
          {{ tag.name }} · {{ categoryCount(tag.id) }}
        </Button>
      </div>
      <EmptyState v-if="!loading && entries.length === 0" :title="t('workspaceDock.empty')" />
      <EmptyState
        v-else-if="filteredEntries.length === 0"
        :title="t('workspaceDock.categoryEmpty')"
      />
      <div
        v-else
        class="cogx-page-workspace-dock__entry-list mt-3 grid grid-cols-2 gap-2 md:grid-cols-3 xl:grid-cols-4"
      >
        <article
          v-for="entry in filteredEntries"
          :key="entry.key"
          draggable="true"
          bem="cogx-page-workspace-dock__entry"
          class="cogx-page-workspace-dock__entry-card flex min-w-0 cursor-grab flex-col gap-2 rounded-lg border border-border/70 bg-card/60 p-2.5 active:cursor-grabbing"
          :class="[
            isDockEntryHidden(dock, entry) ? 'opacity-60' : '',
            draggedEntryKey === entry.key ? 'opacity-40' : '',
          ]"
          :data-dock-entry="entry.key"
          @dragstart="onEntryDragStart(entry, $event)"
          @dragover.prevent
          @drop="onEntryDrop(entry, $event)"
          @dragend="draggedEntryKey = null"
        >
          <div class="cogx-page-workspace-dock__entry-main flex min-w-0 items-center gap-2">
            <PluginAvatar
              :icon-url="dockEntryIconUrl(entry)"
              :title="entry.title"
              :seed="entry.id"
              size="sm"
            />
            <div class="cogx-page-workspace-dock__entry-body min-w-0 flex-1">
              <p
                class="cogx-page-workspace-dock__entry-title truncate text-xs font-medium text-foreground"
                :title="entry.title"
              >
                {{ entry.title }}
              </p>
              <p
                class="cogx-page-workspace-dock__entry-meta truncate text-[11px] text-muted-foreground"
                :title="entryMeta(entry)"
              >
                {{ entryMeta(entry) }}
              </p>
            </div>
          </div>
          <div
            class="cogx-page-workspace-dock__entry-tags flex min-w-0 flex-wrap items-center gap-1"
          >
            <Badge
              variant="outline"
              class="cogx-page-workspace-dock__entry-default-tag max-w-full truncate"
            >
              {{ defaultCategoryLabel(entry) }}
            </Badge>
          </div>
          <div
            class="cogx-page-workspace-dock__entry-actions flex items-center justify-between gap-1.5"
          >
            <Button
              variant="outline"
              size="xs"
              bem="cogx-page-workspace-dock__visibility-button"
              :disabled="busy"
              @click="toggleHidden(entry)"
            >
              {{
                isDockEntryHidden(dock, entry)
                  ? t("workspaceDock.showAction")
                  : t("workspaceDock.hideAction")
              }}
            </Button>
            <Select
              :model-value="customTagOf(entry)"
              :disabled="busy"
              @update:model-value="(value) => setCustomTag(entry, String(value))"
            >
              <SelectTrigger size="sm" class="cogx-page-workspace-dock__entry-tag-select w-24">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="none">{{ t("workspaceDock.entryTagNone") }}</SelectItem>
                <SelectItem
                  v-for="category in dock.categories"
                  :key="category.category_id"
                  :value="category.category_id"
                >
                  {{ category.name }}
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
        </article>
      </div>
    </SectionCard>
    <Dialog
      :open="addDialogOpen"
      @update:open="
        (open: boolean) => {
          addDialogOpen = open;
        }
      "
    >
      <DialogContent class="cogx-page-workspace-dock__category-dialog sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("workspaceDock.categoryAddTitle") }}</DialogTitle>
          <DialogDescription>{{ t("workspaceDock.categoryAddDesc") }}</DialogDescription>
        </DialogHeader>
        <div class="cogx-page-workspace-dock__category-field flex flex-col gap-1.5">
          <span class="text-xs text-muted-foreground">{{
            t("workspaceDock.categoryNameLabel")
          }}</span>
          <Input
            v-model="newCategoryName"
            class="cogx-page-workspace-dock__category-input"
            :placeholder="t('workspaceDock.categoryNamePlaceholder')"
            :maxlength="CATEGORY_NAME_MAX_LENGTH"
            :disabled="busy"
            @keyup.enter="confirmAddCategory"
          />
          <p
            v-if="addCategoryError !== null"
            class="cogx-page-workspace-dock__category-error text-xs text-destructive"
          >
            {{ addCategoryError }}
          </p>
        </div>
        <DialogFooter class="gap-2">
          <Button
            variant="outline"
            bem="cogx-page-workspace-dock__category-cancel-button"
            :disabled="busy"
            @click="addDialogOpen = false"
          >
            {{ t("common.cancel") }}
          </Button>
          <Button
            bem="cogx-page-workspace-dock__category-confirm-button"
            :loading="busy"
            @click="confirmAddCategory"
          >
            {{ t("common.confirm") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <ConfirmDialog
      :open="pendingDeleteCategory !== null"
      :title="t('workspaceDock.categoryDeleteTitle')"
      :description="
        pendingDeleteCategory !== null
          ? t('workspaceDock.categoryDeleteDesc', { name: pendingDeleteCategory.name })
          : ''
      "
      :confirm-text="t('workspaceDock.categoryDeleteConfirm')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingDeleteCategory = null;
          }
        }
      "
      @confirm="confirmDeleteCategory"
    />
  </PageShell>
</template>
