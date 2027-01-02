<script setup lang="ts">
// 工坊发布页 → 发布本地插件：顶部选发布源，再选插件并只读确认资料，最后生成暂存产物并验证发布。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "@cogx/ui-api";
import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";
import type { WorkshopPublishPrepareResult } from "@cogx/shared/types/WorkshopPublishPrepareResult";
import type { WorkshopPublishViewResult } from "@cogx/shared/types/WorkshopPublishViewResult";
import type { WorkshopPublishVerifyResult } from "@cogx/shared/types/WorkshopPublishVerifyResult";
import type { WorkshopSourceOption } from "@cogx/shared/types/WorkshopSourceOption";
import { useControlStore } from "@src/control/context";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";
import EmptyState from "@src/components/common/EmptyState.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const emit = defineEmits<{ (event: "go-source"): void }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const workspaceId = useDraft("workshopPublish.workspaceId", "");
const selectedSourceId = useDraft("workshopPublish.selectedSourceId", "");
const selectedPluginId = useDraft("workshopPublish.selectedPluginId", "");
const loading = ref(false);
const view = ref<WorkshopPublishViewResult | null>(null);
const preparing = ref(false);
const verifying = ref(false);
const prepareResult = ref<WorkshopPublishPrepareResult | null>(null);
const verifyResult = ref<WorkshopPublishVerifyResult | null>(null);

const workspaces = computed(() => store.workspaces.value);
const sources = computed<WorkshopSourceOption[]>(() => view.value?.sources ?? []);
const candidates = computed<WorkshopPublishCandidate[]>(() => view.value?.candidates ?? []);
const selectedSource = computed(
  () => sources.value.find((item) => item.source_id === selectedSourceId.value) ?? null,
);
const selectedCandidate = computed(
  () => candidates.value.find((item) => item.plugin_id === selectedPluginId.value) ?? null,
);
const canPrepare = computed(
  () =>
    selectedSource.value?.eligible === true &&
    selectedCandidate.value?.publishable === true &&
    !preparing.value,
);
const sourcePlaceholderText = computed(() =>
  sources.value.length === 0
    ? t("workshopPublish.sourcePlaceholderEmpty")
    : t("workshopPublish.sourcePlaceholder"),
);
const verifyPassed = computed(() => {
  const value = verifyResult.value;
  return (
    value !== null &&
    value.entry_found &&
    value.version_matches &&
    value.sha256_matches &&
    value.asset_reachable
  );
});

// 源种类文案；所有已添加源都列出，开发源给出不可发布提示。
function sourceOptionLabel(source: WorkshopSourceOption): string {
  let kindKey = "workshopPublish.sourceKindLocal";
  if (source.kind === "github") {
    kindKey = "workshopPublish.sourceKindGithub";
  } else if (source.kind === "mount") {
    kindKey = "workshopPublish.sourceKindMount";
  }
  return `${source.title} · ${t(kindKey)}`;
}

// 选中的插件行的只读行号提示；没有定位到时返回空字符串。
function lineText(line: number | null | undefined): string {
  if (line === null || line === undefined) {
    return "";
  }
  return t("workshopPublish.fieldLineHint", { line });
}

// 校验问题文案：字段 + 行号 + 规范提示均由前端按代码本地化。
function problemText(problem: WorkshopPublishCandidate["problems"][number]): string {
  const message = t(
    problem.code === "missing_title"
      ? "workshopPublish.problemMissingTitle"
      : "workshopPublish.problemInvalidVersion",
  );
  if (problem.line === null || problem.line === undefined) {
    return message;
  }
  return t("workshopPublish.problemWithLine", { line: problem.line, message });
}

// 读取后端原始错误文本，保留失败地址与状态码等诊断信息；无原始文本时退回统一错误文案。
function errorDetail(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) {
    return error.message;
  }
  return errorMessage(error);
}

// 读取发布视图：包含全部已添加源与当前工作区可发布插件候选。
async function loadView(): Promise<void> {
  if (workspaceId.value.length === 0) {
    view.value = null;
    return;
  }
  loading.value = true;
  try {
    const result = await api.workshop.publish_view({ workspace_id: workspaceId.value });
    view.value = result;
    if (!result.sources.some((item) => item.source_id === selectedSourceId.value)) {
      const preferred = result.sources.find((item) => item.eligible) ?? result.sources[0];
      selectedSourceId.value = preferred?.source_id ?? "";
    }
    if (!result.candidates.some((item) => item.plugin_id === selectedPluginId.value)) {
      selectedPluginId.value = "";
    }
  } catch (error) {
    showToast(errorMessage(error), "error");
  } finally {
    loading.value = false;
  }
}

// 复制文本到剪贴板并提示。
async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast(t("workshopPublish.copied"), "success");
  } catch {
    showToast(t("workshopPublish.noticeCopyFailed"), "error");
  }
}

// 打开选中插件的代码目录（支持工作区私有插件与挂载源插件），由用户自行修改源码后重新读取。
async function openPluginCodeDir(candidate: WorkshopPublishCandidate): Promise<void> {
  try {
    await api.workshop.open_plugin_code_dir({
      workspace_id: workspaceId.value,
      plugin_id: candidate.plugin_id,
    });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

// 生成发布产物：Rust 负责打包、sha256 与清单合并，全部产物写入 cache 暂存目录。
async function prepare(): Promise<void> {
  const source = selectedSource.value;
  const candidate = selectedCandidate.value;
  if (source === null || candidate === null || !canPrepare.value) {
    return;
  }
  preparing.value = true;
  verifyResult.value = null;
  try {
    prepareResult.value = await api.workshop.publish_prepare({
      workspace_id: workspaceId.value,
      plugin_id: candidate.plugin_id,
      source_id: source.source_id,
    });
  } catch (error) {
    showToast(errorMessage(error), "error");
  } finally {
    preparing.value = false;
  }
}

// 打开暂存目录：位于 ~/.cogx_global/cache/publish 下。
async function openPublishDir(): Promise<void> {
  const result = prepareResult.value;
  if (result === null) {
    return;
  }
  try {
    await api.workshop.open_publish_dir({
      source_id: result.source_id,
      plugin_id: result.plugin_id,
    });
  } catch (error) {
    showToast(errorMessage(error), "error");
  }
}

// 验证发布：核对远程清单条目与 Release 资产可访问性。
async function verify(): Promise<void> {
  const result = prepareResult.value;
  if (result === null || verifying.value) {
    return;
  }
  verifying.value = true;
  try {
    verifyResult.value = await api.workshop.publish_verify({
      source_id: result.source_id,
      plugin_id: result.plugin_id,
      version: result.version,
      sha256: result.sha256,
    });
    const ok = verifyPassed.value;
    showToast(
      t(ok ? "workshopPublish.verifySuccess" : "workshopPublish.verifyIncomplete"),
      ok ? "success" : "error",
    );
    if (ok) {
      await loadView();
    }
  } catch (error) {
    showToast(errorMessage(error), "error");
  } finally {
    verifying.value = false;
  }
}

onMounted(async () => {
  const preferred = store.selectedWorkspaceId.value ?? workspaces.value[0]?.workspace_id ?? "";
  workspaceId.value = preferred;
  await loadView();
});

// 工作区列表变化时：补选默认工作区，或清理已失效的选择。
watch(
  () => workspaces.value,
  (list) => {
    if (list.length === 0) {
      workspaceId.value = "";
      return;
    }
    if (!list.some((item) => item.workspace_id === workspaceId.value)) {
      workspaceId.value = store.selectedWorkspaceId.value ?? list[0]?.workspace_id ?? "";
    }
  },
);
watch(workspaceId, () => {
  prepareResult.value = null;
  verifyResult.value = null;
  void loadView();
});
watch(selectedSourceId, () => {
  prepareResult.value = null;
  verifyResult.value = null;
});
watch(selectedPluginId, () => {
  prepareResult.value = null;
  verifyResult.value = null;
});
</script>

<template>
  <div class="cogx-workshop-publish-plugin flex flex-col gap-4">
    <SectionCard block="cogx-workshop-publish-plugin__source-card">
      <div class="cogx-workshop-publish-plugin__source-row flex flex-wrap items-end gap-3">
        <div class="cogx-workshop-publish-plugin__source-field flex min-w-64 flex-1 flex-col gap-1">
          <label
            class="cogx-workshop-publish-plugin__label text-xs font-medium text-muted-foreground"
          >
            {{ t("workshopPublish.sourceSelectTitle") }}
          </label>
          <Select v-model="selectedSourceId">
            <SelectTrigger class="cogx-workshop-publish-plugin__source-select w-full">
              <SelectValue :placeholder="sourcePlaceholderText" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem
                v-for="source in sources"
                :key="source.source_id"
                :value="source.source_id"
              >
                {{ sourceOptionLabel(source) }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-workshop-publish-plugin__workspace-field flex min-w-48 flex-col gap-1">
          <label
            class="cogx-workshop-publish-plugin__label text-xs font-medium text-muted-foreground"
          >
            {{ t("workshopPublish.workspaceLabel") }}
          </label>
          <Select v-model="workspaceId">
            <SelectTrigger class="cogx-workshop-publish-plugin__workspace-select w-full">
              <SelectValue :placeholder="t('workshopPublish.workspacePlaceholder')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem
                v-for="workspace in workspaces"
                :key="workspace.workspace_id"
                :value="workspace.workspace_id"
              >
                {{ workspace.name }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
      <div
        v-if="sources.length === 0"
        class="cogx-workshop-publish-plugin__source-empty-block flex flex-wrap items-center gap-2"
      >
        <p class="cogx-workshop-publish-plugin__source-empty text-xs text-muted-foreground">
          {{ t("workshopPublish.sourceEmpty") }}
        </p>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-workshop-publish-plugin__go-source-button"
          @click="emit('go-source')"
        >
          {{ t("workshopPublish.goCreateSource") }}
        </Button>
      </div>
      <p
        v-else-if="selectedSource !== null && !selectedSource.eligible"
        class="cogx-workshop-publish-plugin__source-warning text-xs text-destructive"
      >
        {{ t("workshopPublish.sourceNotEligible") }}
      </p>
    </SectionCard>

    <SectionCard
      block="cogx-workshop-publish-plugin__candidate-card"
      :title="t('workshopPublish.pickPluginTitle')"
      :description="t('workshopPublish.pickPluginDesc')"
    >
      <div
        v-if="loading && view === null"
        class="cogx-workshop-publish-plugin__loading flex min-h-24 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <EmptyState v-else-if="workspaceId.length === 0" :title="t('workshopPublish.noWorkspace')" />
      <EmptyState
        v-else-if="candidates.length === 0"
        :title="t('workshopPublish.candidateEmpty')"
      />
      <div v-else class="cogx-workshop-publish-plugin__candidate-list flex flex-col gap-2">
        <Card
          v-for="candidate in candidates"
          :key="candidate.plugin_id"
          bem="cogx-workshop-publish-plugin__candidate-item"
          class="cursor-pointer gap-0 py-3"
          :class="
            candidate.plugin_id === selectedPluginId ? 'border-primary bg-primary/5' : 'bg-muted/20'
          "
          @click="selectedPluginId = candidate.plugin_id"
        >
          <CardContent class="flex flex-wrap items-center justify-between gap-3 px-4">
            <div class="cogx-workshop-publish-plugin__candidate-main flex min-w-0 flex-col gap-1">
              <div
                class="cogx-workshop-publish-plugin__candidate-title-row flex flex-wrap items-center gap-2"
              >
                <span class="cogx-workshop-publish-plugin__candidate-title text-sm font-medium">
                  {{ candidate.title }}
                </span>
                <Badge variant="secondary">{{ candidate.version }}</Badge>
                <Badge :variant="candidate.publishable ? 'secondary' : 'destructive'">
                  {{
                    candidate.publishable
                      ? t("workshopPublish.candidatePublishable")
                      : t("workshopPublish.candidateProblems", {
                          count: candidate.problems.length,
                        })
                  }}
                </Badge>
              </div>
              <span
                class="cogx-workshop-publish-plugin__candidate-meta text-xs text-muted-foreground"
              >
                {{ candidate.plugin_id }} ·
                {{ t("workshopPublish.candidateSource", { title: candidate.source_title }) }}
              </span>
            </div>
          </CardContent>
        </Card>
      </div>
    </SectionCard>

    <SectionCard
      v-if="selectedCandidate !== null"
      block="cogx-workshop-publish-plugin__detail-card"
      :title="t('workshopPublish.detailsTitle')"
      :description="t('workshopPublish.detailsDesc')"
    >
      <div class="cogx-workshop-publish-plugin__field-grid grid gap-3 sm:grid-cols-2">
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span class="cogx-workshop-publish-plugin__field-label text-xs text-muted-foreground">
            {{ t("workshopPublish.fieldPluginName") }}
          </span>
          <Input :model-value="selectedCandidate.plugin_name" readonly />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldTitle") }}</span>
            <span v-if="selectedCandidate.lines.title !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.title) }}
            </span>
          </span>
          <Input :model-value="selectedCandidate.title" readonly />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldVersion") }}</span>
            <span v-if="selectedCandidate.lines.version !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.version) }}
            </span>
          </span>
          <Input :model-value="selectedCandidate.version" readonly />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldAuthor") }}</span>
            <span v-if="selectedCandidate.lines.author !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.author) }}
            </span>
          </span>
          <Input :model-value="selectedCandidate.author" readonly />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1 sm:col-span-2">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldDescription") }}</span>
            <span v-if="selectedCandidate.lines.description !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.description) }}
            </span>
          </span>
          <Input :model-value="selectedCandidate.description" readonly />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1 sm:col-span-2">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldKeywords") }}</span>
            <span v-if="selectedCandidate.lines.keywords !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.keywords) }}
            </span>
          </span>
          <Input
            :model-value="
              selectedCandidate.keywords.length > 0
                ? selectedCandidate.keywords.join(' / ')
                : t('workshopPublish.fieldNotDeclared')
            "
            readonly
          />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span
            class="cogx-workshop-publish-plugin__field-label flex items-center justify-between text-xs text-muted-foreground"
          >
            <span>{{ t("workshopPublish.fieldIcon") }}</span>
            <span v-if="selectedCandidate.lines.icon !== null" class="opacity-70">
              {{ lineText(selectedCandidate.lines.icon) }}
            </span>
          </span>
          <Input
            :model-value="selectedCandidate.icon ?? t('workshopPublish.fieldNotDeclared')"
            readonly
          />
        </div>
        <div class="cogx-workshop-publish-plugin__field flex flex-col gap-1">
          <span class="cogx-workshop-publish-plugin__field-label text-xs text-muted-foreground">
            {{ t("workshopPublish.fieldPermissions") }}
          </span>
          <div class="cogx-workshop-publish-plugin__permissions flex flex-col gap-1 text-xs">
            <span
              v-if="selectedCandidate.permission_lines.length === 0"
              class="text-muted-foreground"
            >
              {{ t("workshopPublish.fieldNotDeclared") }}
            </span>
            <span
              v-for="line in selectedCandidate.permission_lines"
              :key="line"
              class="cogx-workshop-publish-plugin__permission-line"
            >
              {{ line }}
            </span>
          </div>
        </div>
      </div>
      <div
        v-if="selectedCandidate.problems.length > 0"
        class="cogx-workshop-publish-plugin__problems flex flex-col gap-1"
      >
        <span
          class="cogx-workshop-publish-plugin__problems-title text-xs font-medium text-destructive"
        >
          {{ t("workshopPublish.problemsTitle") }}
        </span>
        <span
          v-for="problem in selectedCandidate.problems"
          :key="`${problem.field}:${problem.code}`"
          class="cogx-workshop-publish-plugin__problem text-xs text-destructive"
        >
          {{ problemText(problem) }}
        </span>
      </div>
      <div class="cogx-workshop-publish-plugin__detail-actions flex flex-wrap items-center gap-2">
        <Button
          variant="outline"
          bem="cogx-workshop-publish-plugin__open-code-button"
          @click="openPluginCodeDir(selectedCandidate)"
        >
          {{ t("workshopPublish.openCodeDir") }}
        </Button>
        <Button
          variant="outline"
          bem="cogx-workshop-publish-plugin__reload-button"
          :loading="loading"
          @click="loadView"
        >
          {{ t("workshopPublish.reloadCandidate") }}
        </Button>
      </div>
    </SectionCard>

    <SectionCard
      block="cogx-workshop-publish-plugin__prepare-card"
      :title="t('workshopPublish.resultTitle')"
      :description="t('workshopPublish.prepareHint')"
    >
      <div class="cogx-workshop-publish-plugin__prepare-row flex flex-wrap items-center gap-2">
        <Button
          bem="cogx-workshop-publish-plugin__prepare-button"
          :loading="preparing"
          :disabled="!canPrepare"
          @click="prepare"
        >
          {{ t("workshopPublish.prepareAction") }}
        </Button>
        <Button
          v-if="prepareResult !== null"
          variant="outline"
          bem="cogx-workshop-publish-plugin__open-dir-button"
          @click="openPublishDir"
        >
          {{ t("workshopPublish.openStagingDir") }}
        </Button>
      </div>
      <template v-if="prepareResult !== null">
        <div class="cogx-workshop-publish-plugin__result flex flex-col gap-3">
          <div class="cogx-workshop-publish-plugin__result-item flex flex-col gap-1">
            <span class="cogx-workshop-publish-plugin__result-label text-xs text-muted-foreground">
              {{ t("workshopPublish.stagingDirLabel") }}
            </span>
            <span class="cogx-workshop-publish-plugin__result-value break-all text-xs">
              {{ prepareResult.staging_dir }}
            </span>
          </div>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div
              class="cogx-workshop-publish-plugin__copy-field flex min-w-56 flex-1 flex-col gap-1"
            >
              <span
                class="cogx-workshop-publish-plugin__result-label text-xs text-muted-foreground"
              >
                {{ t("workshopPublish.releaseTagLabel") }}
              </span>
              <Input :model-value="prepareResult.tag" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.tag)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div
              class="cogx-workshop-publish-plugin__copy-field flex min-w-56 flex-1 flex-col gap-1"
            >
              <span
                class="cogx-workshop-publish-plugin__result-label text-xs text-muted-foreground"
              >
                {{ t("workshopPublish.assetNameLabel") }}
              </span>
              <Input :model-value="prepareResult.asset_name" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.asset_name)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div
              class="cogx-workshop-publish-plugin__copy-field flex min-w-56 flex-1 flex-col gap-1"
            >
              <span
                class="cogx-workshop-publish-plugin__result-label text-xs text-muted-foreground"
              >
                {{ t("workshopPublish.assetUrlLabel") }}
              </span>
              <Input :model-value="prepareResult.asset_url" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.asset_url)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="cogx-workshop-publish-plugin__json-block flex flex-col gap-1">
            <div
              class="cogx-workshop-publish-plugin__json-header flex items-center justify-between gap-2"
            >
              <span
                class="cogx-workshop-publish-plugin__result-label text-xs text-muted-foreground"
              >
                {{ t("workshopPublish.sourceJsonLabel") }}
              </span>
              <Button variant="outline" size="sm" @click="copyText(prepareResult.source_json)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
            <pre
              class="cogx-workshop-publish-plugin__json max-h-64 overflow-auto rounded-md border border-border bg-muted/40 p-3 text-xs"
              >{{ prepareResult.source_json }}</pre>
          </div>
          <div class="cogx-workshop-publish-plugin__steps flex flex-col gap-1">
            <span class="cogx-workshop-publish-plugin__steps-title text-xs font-medium">
              {{ t("workshopPublish.stepsTitle") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              1. {{ t("workshopPublish.stepOne") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              2. {{ t("workshopPublish.stepTwo") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              3. {{ t("workshopPublish.stepThree") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              4. {{ t("workshopPublish.stepFour") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              5. {{ t("workshopPublish.stepFive") }}
            </span>
            <span class="cogx-workshop-publish-plugin__step text-xs text-muted-foreground">
              6. {{ t("workshopPublish.stepSix") }}
            </span>
          </div>
          <div class="cogx-workshop-publish-plugin__verify-row flex flex-wrap items-center gap-2">
            <Button
              bem="cogx-workshop-publish-plugin__verify-button"
              :loading="verifying"
              @click="verify"
            >
              {{ t("workshopPublish.verifyAction") }}
            </Button>
            <Badge
              v-if="verifyResult !== null"
              :variant="verifyPassed ? 'secondary' : 'destructive'"
            >
              {{
                t(
                  verifyPassed
                    ? "workshopPublish.verifySuccess"
                    : "workshopPublish.verifyIncomplete",
                )
              }}
            </Badge>
          </div>
          <span
            v-if="verifyResult !== null"
            class="cogx-workshop-publish-plugin__verify-detail text-xs text-muted-foreground"
          >
            {{
              t("workshopPublish.verifyDetails", {
                found: verifyResult.entry_found
                  ? t("workshopPublish.yes")
                  : t("workshopPublish.no"),
                version: verifyResult.version_matches
                  ? t("workshopPublish.yes")
                  : t("workshopPublish.no"),
                hash: verifyResult.sha256_matches
                  ? t("workshopPublish.yes")
                  : t("workshopPublish.no"),
                asset: verifyResult.asset_reachable
                  ? t("workshopPublish.yes")
                  : t("workshopPublish.no"),
              })
            }}
          </span>
        </div>
      </template>
    </SectionCard>
  </div>
</template>
