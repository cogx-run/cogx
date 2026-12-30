<script setup lang="ts">
// 工作区 → 文件管理：配置固定 HTML 预览与自定义后缀的内置预览、打开方式多选列表。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { FileOpenRule } from "@cogx/shared/types/FileOpenRule";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { errorMessage } from "@cogx/ui-api";
import { PhPlus, PhTrash } from "@phosphor-icons/vue";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import {
  FIXED_PREVIEW_EXTENSIONS,
  isFixedPreviewExtension,
  normalizeExtensionInput,
} from "@src/ui/file-open";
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

// 合并固定 HTML 规则与已保存规则，保证旧配置里缺少固定规则时也能完整展示。
const allRules = computed<FileOpenRule[]>(() => {
  const stored = selectedWorkspace.value?.preferences.file_open.rules ?? [];
  const result: FileOpenRule[] = [];
  for (const extension of FIXED_PREVIEW_EXTENSIONS) {
    const found = stored.find((rule) => rule.extension === extension);
    if (found !== undefined) {
      result.push(found);
    } else {
      result.push({ extension, preview: true, launchers: [] });
    }
  }
  for (const rule of stored) {
    if (!isFixedPreviewExtension(rule.extension)) {
      result.push(rule);
    }
  }
  return result;
});
const fixedRules = computed(() =>
  allRules.value.filter((rule) => isFixedPreviewExtension(rule.extension)),
);
const customRules = computed(() =>
  allRules.value.filter((rule) => !isFixedPreviewExtension(rule.extension)),
);

async function loadLaunchers(): Promise<void> {
  try {
    const result = await api.launcher.list();
    launchers.value = result.launchers;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

useActivePage({
  domain: "workspace",
  menu: "files",
  refresh: loadLaunchers,
});

// 保存规则列表并刷新工作区视图；成功返回 true。
async function saveRules(nextRules: FileOpenRule[]): Promise<boolean> {
  const workspace = selectedWorkspace.value;
  if (workspace === null || pendingAction.value !== null) {
    return false;
  }
  pendingAction.value = "save";
  notice.value = null;
  try {
    await api.workspace.update({
      workspace_id: workspace.workspace_id,
      file_open: { rules: nextRules },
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
  const next = allRules.value.map((rule) => {
    if (rule.extension !== extension) {
      return rule;
    }
    return { ...rule, ...patch };
  });
  void saveRules(next);
}

function setLaunchers(rule: FileOpenRule, launcherIds: string[]): void {
  patchRule(rule.extension, { launchers: launcherIds });
}

function togglePreview(rule: FileOpenRule, next: boolean): void {
  if (isFixedPreviewExtension(rule.extension)) {
    return;
  }
  patchRule(rule.extension, { preview: next });
}

function removeRule(rule: FileOpenRule): void {
  if (isFixedPreviewExtension(rule.extension)) {
    return;
  }
  const next = allRules.value.filter((item) => item.extension !== rule.extension);
  void saveRules(next);
}

// 添加自定义后缀：校验格式与重复后写入规则列表并清空输入框。
async function addRule(): Promise<void> {
  const extension = normalizeExtensionInput(newExtension.value);
  if (extension === null) {
    notice.value = t("workspaceFiles.invalidExtension");
    return;
  }
  if (allRules.value.some((rule) => rule.extension === extension)) {
    notice.value = t("workspaceFiles.duplicateExtension");
    return;
  }
  const saved = await saveRules([...allRules.value, { extension, preview: false, launchers: [] }]);
  if (saved) {
    newExtension.value = "";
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
                :extension="rule.extension"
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
                :extension="rule.extension"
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
            class="cogx-page-workspace-files__add-input max-w-48"
            :placeholder="t('workspaceFiles.addPlaceholder')"
            :disabled="pendingAction !== null"
            @keyup.enter="addRule"
          />
          <Button
            variant="outline"
            size="sm"
            bem="cogx-page-workspace-files__add-button"
            :loading="pendingAction !== null"
            @click="addRule"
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
