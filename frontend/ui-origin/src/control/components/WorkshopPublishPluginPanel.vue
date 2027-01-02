<script setup lang="ts">
// 工坊发布页 → 发布本地插件：顶部选插件源，筛选本地插件并只读确认资料，生成产物后按完整流程发布并验证。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "@cogx/ui-api";
import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";
import type { WorkshopPublishPrepareResult } from "@cogx/shared/types/WorkshopPublishPrepareResult";
import type { WorkshopPublishVerifyResult } from "@cogx/shared/types/WorkshopPublishVerifyResult";
import type { WorkshopPublishViewResult } from "@cogx/shared/types/WorkshopPublishViewResult";
import type { WorkshopSourceOption } from "@cogx/shared/types/WorkshopSourceOption";
import { useControlStore } from "@src/control/context";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";
import SectionCard from "@src/components/common/SectionCard.vue";

const emit = defineEmits<{
  (event: "go-source"): void;
  (event: "go-develop"): void;
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const selectedSourceId = useDraft("workshopPublish.selectedSourceId", "");
const selectedCandidateKey = useDraft("workshopPublish.selectedCandidateKey", "");
const filterKey = useDraft("workshopPublish.filterKey", "all");
const loading = ref(false);
const view = ref<WorkshopPublishViewResult | null>(null);
const preparing = ref(false);
const verifying = ref(false);
const prepareResult = ref<WorkshopPublishPrepareResult | null>(null);
const verifyResult = ref<WorkshopPublishVerifyResult | null>(null);

const sources = computed<WorkshopSourceOption[]>(() => view.value?.sources ?? []);
const candidates = computed<WorkshopPublishCandidate[]>(() => view.value?.candidates ?? []);
const filterOptions = computed(() => {
  const seen = new Map<string, string>();
  for (const candidate of candidates.value) {
    const key = filterValueOf(candidate);
    if (!seen.has(key)) {
      seen.set(key, candidate.source_title);
    }
  }
  const options: Array<{ value: string; label: string }> = [
    { value: "all", label: t("workshopPublish.filterAll") },
  ];
  for (const [value, label] of seen) {
    options.push({ value, label });
  }
  return options;
});
const filteredCandidates = computed(() => {
  if (filterKey.value === "all") {
    return candidates.value;
  }
  return candidates.value.filter((candidate) => filterValueOf(candidate) === filterKey.value);
});
const selectedSource = computed(
  () => sources.value.find((item) => item.source_id === selectedSourceId.value) ?? null,
);
const selectedCandidate = computed(
  () =>
    candidates.value.find((item) => candidateKeyOf(item) === selectedCandidateKey.value) ?? null,
);
// Reka UI Select 将空字符串当作已选值而不显示 placeholder，这里把空值映射为 undefined。
const sourceSelectModel = computed<string | undefined>({
  get: () => (selectedSourceId.value.length > 0 ? selectedSourceId.value : undefined),
  set: (value) => {
    selectedSourceId.value = typeof value === "string" ? value : "";
  },
});
const canPrepare = computed(
  () =>
    selectedSource.value?.eligible === true &&
    selectedCandidate.value?.publishable === true &&
    !preparing.value,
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

function candidateKeyOf(candidate: WorkshopPublishCandidate): string {
  return `${candidate.workspace_id ?? ""}|${candidate.plugin_id}`;
}

function filterValueOf(candidate: WorkshopPublishCandidate): string {
  if (candidate.workspace_id !== null && candidate.workspace_id !== undefined) {
    return `workspace:${candidate.workspace_id}`;
  }
  return `source:${candidate.source_id}`;
}

function sourceOptionLabel(source: WorkshopSourceOption): string {
  return `${source.title} (${source.repo ?? source.source_id})`;
}

function lineText(line: number | null | undefined): string {
  if (line === null || line === undefined) {
    return "";
  }
  return t("workshopPublish.fieldLineHint", { line });
}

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

function errorDetail(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) {
    return error.message;
  }
  return errorMessage(error);
}

// 读取发布视图：包含全部已登记 GitHub 插件源与所有工作区/挂载源的可发布本地插件。
async function loadView(): Promise<void> {
  loading.value = true;
  try {
    const result = await api.workshop.publish_view({});
    view.value = result;
    if (!result.sources.some((item) => item.source_id === selectedSourceId.value)) {
      selectedSourceId.value = result.sources.find((item) => item.eligible)?.source_id ?? "";
    }
    if (!result.candidates.some((item) => candidateKeyOf(item) === selectedCandidateKey.value)) {
      selectedCandidateKey.value = "";
    }
    if (
      filterKey.value !== "all" &&
      !result.candidates.some((item) => filterValueOf(item) === filterKey.value)
    ) {
      filterKey.value = "all";
    }
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    loading.value = false;
  }
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast(t("workshopPublish.copied"), "success");
  } catch {
    showToast(t("workshopPublish.noticeCopyFailed"), "error");
  }
}

async function openPluginCodeDir(candidate: WorkshopPublishCandidate): Promise<void> {
  try {
    await api.workshop.open_plugin_code_dir({
      workspace_id: candidate.workspace_id ?? null,
      plugin_id: candidate.plugin_id,
    });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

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
      workspace_id: candidate.workspace_id ?? null,
      plugin_id: candidate.plugin_id,
      source_id: source.source_id,
    });
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    preparing.value = false;
  }
}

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
    showToast(errorDetail(error), "error");
  }
}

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
    showToast(errorDetail(error), "error");
  } finally {
    verifying.value = false;
  }
}

onMounted(() => {
  void loadView();
});

watch(filterKey, () => {
  if (
    selectedCandidate.value !== null &&
    !filteredCandidates.value.some((item) => candidateKeyOf(item) === selectedCandidateKey.value)
  ) {
    selectedCandidateKey.value = "";
  }
});
watch([selectedSourceId, selectedCandidateKey], () => {
  prepareResult.value = null;
  verifyResult.value = null;
});
</script>

<template>
  <div class="cogx-workshop-publish-plugin flex flex-col gap-4">
    <SectionCard block="cogx-workshop-publish-plugin__setup-card">
      <div class="cogx-workshop-publish-plugin__source-row flex flex-col gap-1">
        <span class="cogx-workshop-publish-plugin__label text-xs font-medium text-muted-foreground">
          {{ t("workshopPublish.sourceSelectTitle") }}
        </span>
        <Select v-model="sourceSelectModel">
          <SelectTrigger class="cogx-workshop-publish-plugin__source-select w-full sm:max-w-sm">
            <SelectValue :placeholder="t('workshopPublish.sourcePlaceholder')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-if="sources.length === 0" value="__empty__" disabled>
              {{ t("workshopPublish.sourcePlaceholderEmpty") }}
            </SelectItem>
            <SelectItem v-for="source in sources" :key="source.source_id" :value="source.source_id">
              {{ sourceOptionLabel(source) }}
            </SelectItem>
          </SelectContent>
        </Select>
        <div
          v-if="sources.length === 0"
          class="cogx-workshop-publish-plugin__source-empty-block flex flex-wrap items-center gap-2"
        >
          <span class="text-xs text-muted-foreground">
            {{ t("workshopPublish.sourceEmpty") }}
          </span>
          <Button
            variant="ghost"
            size="sm"
            bem="cogx-workshop-publish-plugin__go-source-button"
            @click="emit('go-source')"
          >
            {{ t("workshopPublish.goCreateSource") }}
          </Button>
        </div>
        <span
          v-else-if="selectedSource !== null && !selectedSource.eligible"
          class="text-xs text-destructive"
        >
          {{ t("workshopPublish.sourceNotEligible") }}
        </span>
      </div>

      <div
        class="cogx-workshop-publish-plugin__pick-row flex flex-wrap items-center justify-between gap-2"
      >
        <span class="text-sm font-medium">{{ t("workshopPublish.pickPluginTitle") }}</span>
        <div v-if="filterOptions.length > 1" class="flex items-center gap-2">
          <span class="text-xs text-muted-foreground">{{ t("workshopPublish.filterLabel") }}</span>
          <Select v-model="filterKey">
            <SelectTrigger class="cogx-workshop-publish-plugin__filter-select h-8 w-44">
              <SelectValue :placeholder="t('workshopPublish.filterAll')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="option in filterOptions" :key="option.value" :value="option.value">
                {{ option.label }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>

      <div
        v-if="loading && view === null"
        class="cogx-workshop-publish-plugin__loading flex min-h-20 items-center justify-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <div
        v-else-if="candidates.length === 0"
        class="cogx-workshop-publish-plugin__empty flex flex-col items-start gap-2 py-3"
      >
        <span class="text-sm text-muted-foreground">{{ t("workshopPublish.candidateEmpty") }}</span>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-workshop-publish-plugin__develop-button"
          @click="emit('go-develop')"
        >
          {{ t("workshopPublish.developPluginAction") }}
        </Button>
      </div>
      <span
        v-else-if="filteredCandidates.length === 0"
        class="cogx-workshop-publish-plugin__filter-empty text-xs text-muted-foreground"
      >
        {{ t("workshopPublish.filterEmpty") }}
      </span>
      <div
        v-else
        class="cogx-workshop-publish-plugin__candidate-list flex flex-col divide-y divide-border/50"
      >
        <button
          v-for="candidate in filteredCandidates"
          :key="candidateKeyOf(candidate)"
          type="button"
          class="cogx-workshop-publish-plugin__candidate-row flex w-full flex-wrap items-center justify-between gap-2 py-2.5 text-left"
          :class="
            candidateKeyOf(candidate) === selectedCandidateKey
              ? 'text-foreground'
              : 'text-muted-foreground'
          "
          @click="selectedCandidateKey = candidateKeyOf(candidate)"
        >
          <span class="flex flex-wrap items-center gap-2">
            <span
              class="cogx-workshop-publish-plugin__radio inline-block size-3 rounded-full border"
              :class="
                candidateKeyOf(candidate) === selectedCandidateKey
                  ? 'border-primary bg-primary'
                  : 'border-muted-foreground/50'
              "
            />
            <span class="text-sm font-medium text-foreground">{{ candidate.title }}</span>
            <Badge variant="secondary">{{ candidate.version }}</Badge>
            <Badge :variant="candidate.publishable ? 'outline' : 'destructive'">
              {{
                candidate.publishable
                  ? t("workshopPublish.candidatePublishable")
                  : t("workshopPublish.candidateProblems", { count: candidate.problems.length })
              }}
            </Badge>
          </span>
          <span class="text-xs text-muted-foreground">
            {{ candidate.plugin_id }} · {{ candidate.source_title }}
          </span>
        </button>
      </div>

      <template v-if="selectedCandidate !== null">
        <div
          class="cogx-workshop-publish-plugin__detail flex flex-col gap-2 border-t border-border/60 pt-3"
        >
          <span class="text-xs font-medium text-muted-foreground">
            {{ t("workshopPublish.detailsTitle") }}
          </span>
          <div class="cogx-workshop-publish-plugin__field-grid grid gap-2 sm:grid-cols-2">
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldPluginName") }}</span>
              </span>
              <Input class="h-8 text-xs" :model-value="selectedCandidate.plugin_name" readonly />
            </div>
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldTitle") }}</span>
                <span v-if="selectedCandidate.lines.title !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.title) }}
                </span>
              </span>
              <Input class="h-8 text-xs" :model-value="selectedCandidate.title" readonly />
            </div>
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldVersion") }}</span>
                <span v-if="selectedCandidate.lines.version !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.version) }}
                </span>
              </span>
              <Input class="h-8 text-xs" :model-value="selectedCandidate.version" readonly />
            </div>
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldAuthor") }}</span>
                <span v-if="selectedCandidate.lines.author !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.author) }}
                </span>
              </span>
              <Input class="h-8 text-xs" :model-value="selectedCandidate.author" readonly />
            </div>
            <div class="flex flex-col gap-1 sm:col-span-2">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldDescription") }}</span>
                <span v-if="selectedCandidate.lines.description !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.description) }}
                </span>
              </span>
              <Input class="h-8 text-xs" :model-value="selectedCandidate.description" readonly />
            </div>
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldKeywords") }}</span>
                <span v-if="selectedCandidate.lines.keywords !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.keywords) }}
                </span>
              </span>
              <Input
                class="h-8 text-xs"
                :model-value="
                  selectedCandidate.keywords.length > 0
                    ? selectedCandidate.keywords.join(' / ')
                    : t('workshopPublish.fieldNotDeclared')
                "
                readonly
              />
            </div>
            <div class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-xs text-muted-foreground">
                <span>{{ t("workshopPublish.fieldIcon") }}</span>
                <span v-if="selectedCandidate.lines.icon !== null" class="opacity-70">
                  {{ lineText(selectedCandidate.lines.icon) }}
                </span>
              </span>
              <Input
                class="h-8 text-xs"
                :model-value="selectedCandidate.icon ?? t('workshopPublish.fieldNotDeclared')"
                readonly
              />
            </div>
          </div>
          <div
            v-if="selectedCandidate.permission_lines.length > 0"
            class="cogx-workshop-publish-plugin__permissions flex flex-col gap-0.5 text-xs text-muted-foreground"
          >
            <span class="font-medium">{{ t("workshopPublish.fieldPermissions") }}</span>
            <span v-for="line in selectedCandidate.permission_lines" :key="line">{{ line }}</span>
          </div>
          <div
            v-if="selectedCandidate.problems.length > 0"
            class="cogx-workshop-publish-plugin__problems flex flex-col gap-0.5 text-xs text-destructive"
          >
            <span class="font-medium">{{ t("workshopPublish.problemsTitle") }}</span>
            <span
              v-for="problem in selectedCandidate.problems"
              :key="`${problem.field}:${problem.code}`"
            >
              {{ problemText(problem) }}
            </span>
          </div>
          <div
            class="cogx-workshop-publish-plugin__detail-actions flex flex-wrap items-center gap-2"
          >
            <Button variant="outline" size="sm" @click="openPluginCodeDir(selectedCandidate)">
              {{ t("workshopPublish.openCodeDir") }}
            </Button>
            <Button variant="ghost" size="sm" :loading="loading" @click="loadView">
              {{ t("workshopPublish.reloadCandidate") }}
            </Button>
            <span class="text-xs text-muted-foreground">{{
              t("workshopPublish.detailsDesc")
            }}</span>
          </div>
        </div>
      </template>
    </SectionCard>

    <SectionCard
      block="cogx-workshop-publish-plugin__prepare-card"
      :title="t('workshopPublish.resultTitle')"
    >
      <div class="cogx-workshop-publish-plugin__prepare-row flex flex-wrap items-center gap-2">
        <Button :loading="preparing" :disabled="!canPrepare" @click="prepare">
          {{ t("workshopPublish.prepareAction") }}
        </Button>
        <Button v-if="prepareResult !== null" variant="outline" size="sm" @click="openPublishDir">
          {{ t("workshopPublish.openStagingDir") }}
        </Button>
      </div>
      <template v-if="prepareResult !== null">
        <div class="cogx-workshop-publish-plugin__result flex flex-col gap-2">
          <span
            class="cogx-workshop-publish-plugin__result-label cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ prepareResult.staging_dir }}
          </span>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div class="flex min-w-56 flex-1 flex-col gap-1">
              <span class="text-xs text-muted-foreground">{{
                t("workshopPublish.releaseTagLabel")
              }}</span>
              <Input class="h-8 text-xs" :model-value="prepareResult.tag" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.tag)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div class="flex min-w-56 flex-1 flex-col gap-1">
              <span class="text-xs text-muted-foreground">{{
                t("workshopPublish.assetNameLabel")
              }}</span>
              <Input class="h-8 text-xs" :model-value="prepareResult.asset_name" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.asset_name)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="cogx-workshop-publish-plugin__copy-row flex flex-wrap items-end gap-2">
            <div class="flex min-w-56 flex-1 flex-col gap-1">
              <span class="text-xs text-muted-foreground">{{
                t("workshopPublish.assetUrlLabel")
              }}</span>
              <Input class="h-8 text-xs" :model-value="prepareResult.asset_url" readonly />
            </div>
            <Button variant="outline" size="sm" @click="copyText(prepareResult.asset_url)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <div class="flex flex-col gap-1">
            <div class="flex items-center justify-between gap-2">
              <span class="cogx-selectable text-xs text-muted-foreground">
                {{ t("workshopPublish.sourceJsonLabel") }}
              </span>
              <Button variant="outline" size="sm" @click="copyText(prepareResult.source_json)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
            <pre
              class="cogx-selectable max-h-48 overflow-auto rounded-md border border-border bg-muted/40 p-2 text-xs"
              >{{ prepareResult.source_json }}</pre>
          </div>
          <div
            class="cogx-workshop-publish-plugin__steps cogx-selectable flex flex-col gap-1 border-t border-border/60 pt-2 text-xs text-muted-foreground"
          >
            <span class="font-medium text-foreground">{{ t("workshopPublish.stepsTitle") }}</span>
            <span>1. {{ t("workshopPublish.stepOne") }}</span>
            <span>2. {{ t("workshopPublish.stepTwo") }}</span>
            <span>3. {{ t("workshopPublish.stepThree") }}</span>
            <span>4. {{ t("workshopPublish.stepFour") }}</span>
            <span>5. {{ t("workshopPublish.stepFive") }}</span>
            <span>6. {{ t("workshopPublish.stepSix") }}</span>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Button :loading="verifying" @click="verify">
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
          <span v-if="verifyResult !== null" class="cogx-selectable text-xs text-muted-foreground">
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
