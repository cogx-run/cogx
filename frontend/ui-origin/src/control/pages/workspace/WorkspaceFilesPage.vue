<script setup lang="ts">
// 工作区 → 打开方式：配置通用打开方式、目录打开方式、固定预览后缀与自定义后缀的预览开关和打开方式。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { FileOpenPreferences } from "@cogx/shared/types/FileOpenPreferences";
import type { FileOpenRule } from "@cogx/shared/types/FileOpenRule";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { errorMessage } from "@cogx/ui-api";
import { PhPlus, PhTrash } from "@phosphor-icons/vue";
import { useControlStore } from "@src/control/context";
import { fetchLaunchers } from "@src/ui/launcher-data";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { launcherOpensExtension, normalizeExtensionInput } from "@src/ui/file-open";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import FileOpenLauncherPicker from "@src/control/pages/workspace/FileOpenLauncherPicker.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace } = store;
const notice = useToastNotice();

const launchers = ref<LauncherView[]>([]);
const pendingAction = ref<string | null>(null);
const newExtension = ref("");

// 打开方式配置：通用打开方式 + 目录打开方式 + 固定/自定义后缀规则。
const fileOpen = computed<FileOpenPreferences>(
  () =>
    selectedWorkspace.value?.preferences.file_open ?? {
      default_launchers: [],
      directory_launchers: [],
      rules: [],
    },
);
const allRules = computed<FileOpenRule[]>(() => fileOpen.value.rules);
const fixedRules = computed(() => allRules.value.filter((rule) => rule.fixed));
const customRules = computed(() => allRules.value.filter((rule) => !rule.fixed));

// 通用打开方式候选：可同时打开文件与目录的程序。
const generalCandidates = computed(() =>
  launchers.value.filter((launcher) => launcher.open_directory && launcher.open_files.length > 0),
);
// 目录打开方式候选：可打开目录的程序。
const directoryCandidates = computed(() =>
  launchers.value.filter((launcher) => launcher.open_directory),
);

// 指定后缀的打开方式候选：声明支持该后缀或通配的程序。
function suffixCandidates(extension: string): LauncherView[] {
  return launchers.value.filter((launcher) => launcherOpensExtension(launcher, extension));
}

async function loadLaunchers(): Promise<void> {
  try {
    const result = await fetchLaunchers(api);
    launchers.value = result.items;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

useActivePage({
  domain: "workspace",
  menu: "files",
  refresh: loadLaunchers,
});

// 保存完整打开方式配置并刷新工作区视图；成功返回 true。
async function savePreferences(next: FileOpenPreferences): Promise<boolean> {
  const workspace = selectedWorkspace.value;
  if (workspace === null || pendingAction.value !== null) {
    return false;
  }
  pendingAction.value = "save";
  notice.value = null;
  try {
    await api.workspace.update({
      workspace_id: workspace.workspace_id,
      file_open: next,
    });
    await store.refreshWorkspaces(workspace.workspace_id);
    return true;
  } catch (error) {
    notice.value = errorMessage(error);
    return false;
  } finally {
    pendingAction.value = null;
  }
}

// 更新指定后缀规则的局部字段。
function patchRule(extension: string, patch: Partial<FileOpenRule>): void {
  const nextRules = allRules.value.map((rule) => {
    if (rule.extension !== extension) {
      return rule;
    }
    return { ...rule, ...patch };
  });
  void savePreferences({ ...fileOpen.value, rules: nextRules });
}

function setLaunchers(rule: FileOpenRule, launcherIds: string[]): void {
  patchRule(rule.extension, { launchers: launcherIds });
}

function setDefaultLaunchers(launcherIds: string[]): void {
  void savePreferences({ ...fileOpen.value, default_launchers: launcherIds });
}

function setDirectoryLaunchers(launcherIds: string[]): void {
  void savePreferences({ ...fileOpen.value, directory_launchers: launcherIds });
}

function togglePreview(rule: FileOpenRule, next: boolean): void {
  if (rule.fixed) {
    return;
  }
  patchRule(rule.extension, { preview: next });
}

function removeRule(rule: FileOpenRule): void {
  if (rule.fixed) {
    return;
  }
  const nextRules = allRules.value.filter((item) => item.extension !== rule.extension);
  void savePreferences({ ...fileOpen.value, rules: nextRules });
}

// 批量添加自定义后缀：支持英文/中文逗号与空白分隔，一次添加多个。
async function addRules(): Promise<void> {
  const tokens = newExtension.value
    .split(/[,，\s]+/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
  if (tokens.length === 0) {
    notice.value = t("workspaceFiles.invalidExtension");
    return;
  }
  const added: FileOpenRule[] = [];
  let invalid = false;
  let duplicate = false;
  for (const token of tokens) {
    const extension = normalizeExtensionInput(token);
    if (extension === null) {
      invalid = true;
      continue;
    }
    if (
      allRules.value.some((rule) => rule.extension === extension) ||
      added.some((rule) => rule.extension === extension)
    ) {
      duplicate = true;
      continue;
    }
    added.push({ extension, fixed: false, preview: false, launchers: [] });
  }
  if (added.length === 0) {
    if (duplicate && !invalid) {
      notice.value = t("workspaceFiles.duplicateExtension");
    } else {
      notice.value = t("workspaceFiles.invalidExtension");
    }
    return;
  }
  const saved = await savePreferences({
    ...fileOpen.value,
    rules: [...allRules.value, ...added],
  });
  if (saved) {
    newExtension.value = "";
    if (invalid) {
      notice.value = t("workspaceFiles.invalidExtension");
    }
  }
}
</script>

<template>
  <PageShell
    block="cogx-page-workspace-files"
    :title="t('workspaceFiles.title')"
    :description="t('workspaceFiles.desc')"
  >
    <template v-if="selectedWorkspace !== null">
      <SectionCard
        block="cogx-page-workspace-files__default-card"
        :title="t('workspaceFiles.defaultTitle')"
        :description="t('workspaceFiles.defaultDesc')"
      >
        <div
          class="cogx-page-workspace-files__row flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/70 bg-muted/20 px-3 py-2"
        >
          <div
            class="cogx-page-workspace-files__row-main flex min-w-0 flex-wrap items-center gap-2"
          >
            <Badge variant="secondary">{{ t("workspaceFiles.defaultBadge") }}</Badge>
            <span class="text-xs text-muted-foreground">{{
              t("workspaceFiles.defaultLabel")
            }}</span>
          </div>
          <FileOpenLauncherPicker
            :launchers="launchers"
            :candidates="generalCandidates"
            :model-value="fileOpen.default_launchers"
            :disabled="pendingAction !== null"
            @update:model-value="setDefaultLaunchers"
          />
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-page-workspace-files__directory-card"
        :title="t('workspaceFiles.directoryTitle')"
        :description="t('workspaceFiles.directoryDesc')"
      >
        <div
          class="cogx-page-workspace-files__row flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/70 bg-muted/20 px-3 py-2"
        >
          <div
            class="cogx-page-workspace-files__row-main flex min-w-0 flex-wrap items-center gap-2"
          >
            <Badge variant="secondary">{{ t("workspaceFiles.directoryBadge") }}</Badge>
            <span class="text-xs text-muted-foreground">{{
              t("workspaceFiles.directoryLabel")
            }}</span>
          </div>
          <FileOpenLauncherPicker
            :launchers="launchers"
            :candidates="directoryCandidates"
            :model-value="fileOpen.directory_launchers"
            :disabled="pendingAction !== null"
            @update:model-value="setDirectoryLaunchers"
          />
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-page-workspace-files__fixed-card"
        :title="t('workspaceFiles.fixedTitle')"
        :description="t('workspaceFiles.fixedDesc')"
      >
        <div class="cogx-page-workspace-files__fixed-list flex flex-col gap-3">
          <div
            v-for="rule in fixedRules"
            :key="rule.extension"
            class="cogx-page-workspace-files__row flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/70 bg-muted/20 px-3 py-2"
          >
            <div
              class="cogx-page-workspace-files__row-main flex min-w-0 flex-wrap items-center gap-2"
            >
              <Badge variant="outline" class="cogx-page-workspace-files__extension">
                {{ rule.extension }}
              </Badge>
              <Badge variant="secondary">{{ t("workspaceFiles.fixedPreviewBadge") }}</Badge>
            </div>
            <div class="cogx-page-workspace-files__row-actions flex flex-wrap items-center gap-2">
              <span class="text-xs text-muted-foreground">{{
                t("workspaceFiles.openersLabel")
              }}</span>
              <FileOpenLauncherPicker
                :launchers="launchers"
                :candidates="suffixCandidates(rule.extension)"
                :model-value="rule.launchers"
                :disabled="pendingAction !== null"
                @update:model-value="(ids: string[]) => setLaunchers(rule, ids)"
              />
            </div>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        block="cogx-page-workspace-files__custom-card"
        :title="t('workspaceFiles.customTitle')"
        :description="t('workspaceFiles.customDesc')"
      >
        <div v-if="customRules.length === 0" class="cogx-page-workspace-files__empty">
          <EmptyState :title="t('workspaceFiles.empty')" />
        </div>
        <div v-else class="cogx-page-workspace-files__custom-list flex flex-col gap-3">
          <div
            v-for="rule in customRules"
            :key="rule.extension"
            class="cogx-page-workspace-files__row flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/70 bg-muted/20 px-3 py-2"
          >
            <div
              class="cogx-page-workspace-files__row-main flex min-w-0 flex-wrap items-center gap-3"
            >
              <Badge variant="outline" class="cogx-page-workspace-files__extension">
                {{ rule.extension }}
              </Badge>
              <div class="cogx-page-workspace-files__preview-toggle flex items-center gap-2">
                <Checkbox
                  :id="`cogx-file-preview-${rule.extension}`"
                  :model-value="rule.preview"
                  :disabled="pendingAction !== null"
                  @update:model-value="togglePreview(rule, $event === true)"
                />
                <label
                  :for="`cogx-file-preview-${rule.extension}`"
                  class="cogx-page-workspace-files__preview-label text-xs text-foreground"
                >
                  {{ t("workspaceFiles.previewLabel") }}
                </label>
              </div>
            </div>
            <div class="cogx-page-workspace-files__row-actions flex flex-wrap items-center gap-2">
              <span class="text-xs text-muted-foreground">{{
                t("workspaceFiles.openersLabel")
              }}</span>
              <FileOpenLauncherPicker
                :launchers="launchers"
                :candidates="suffixCandidates(rule.extension)"
                :model-value="rule.launchers"
                :disabled="pendingAction !== null"
                @update:model-value="(ids: string[]) => setLaunchers(rule, ids)"
              />
              <Button
                variant="destructive"
                size="sm"
                bem="cogx-page-workspace-files__delete-button"
                :disabled="pendingAction !== null"
                @click="removeRule(rule)"
              >
                <PhTrash class="cogx-page-workspace-files__delete-icon size-3.5" />
                {{ t("workspaceFiles.delete") }}
              </Button>
            </div>
          </div>
        </div>
        <div class="cogx-page-workspace-files__add-row mt-3 flex flex-wrap items-center gap-2">
          <Input
            v-model="newExtension"
            class="cogx-page-workspace-files__add-input max-w-72"
            :placeholder="t('workspaceFiles.addPlaceholder')"
            :disabled="pendingAction !== null"
            @keyup.enter="addRules"
          />
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-workspace-files__add-button"
            :loading="pendingAction !== null"
            @click="addRules"
          >
            <PhPlus class="cogx-page-workspace-files__add-icon size-3.5" />
            {{ t("workspaceFiles.addAction") }}
          </Button>
        </div>
      </SectionCard>

      <p class="cogx-page-workspace-files__hint text-xs text-muted-foreground">
        {{ t("workspaceFiles.hint") }}
      </p>
    </template>
    <SectionCard v-else block="cogx-page-workspace-files__pick-card">
      <EmptyState :title="t('workspaceFiles.pickWorkspace')" />
    </SectionCard>
  </PageShell>
</template>
