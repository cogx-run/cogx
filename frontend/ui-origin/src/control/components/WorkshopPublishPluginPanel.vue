<script setup lang="ts">
// 工坊发布页 → 发布插件：四步一体化流程，步骤说明与操作控件、生成信息融合在同一页面。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorDetail } from "@cogx/ui-api";
import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";
import type { WorkshopPublishPrepareResult } from "@cogx/shared/types/WorkshopPublishPrepareResult";
import type { WorkshopPublishVerifyResult } from "@cogx/shared/types/WorkshopPublishVerifyResult";
import type { WorkshopPublishViewResult } from "@cogx/shared/types/WorkshopPublishViewResult";
import type { WorkshopSourceOption } from "@cogx/shared/types/WorkshopSourceOption";
import { useControlStore } from "@src/control/context";
import { useCopyText } from "@src/control/composables/useCopyText";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { candidateKeyOf, categoryKeyOf } from "@src/control/workshop-candidate";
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
import WorkshopPluginPicker from "@src/control/components/WorkshopPluginPicker.vue";

const emit = defineEmits<{
  (event: "go-source"): void;
  (event: "go-develop"): void;
}>();

interface PackageState {
  workspace_id: string | null;
  plugin_id: string;
  plugin_name: string;
  title: string;
  version: string;
  asset_name: string;
  asset_url: string;
  zip_path: string;
  zip_size: number;
  sha256: string;
  url: string;
  checkState: "idle" | "checking" | "ok" | "failed";
  checkError: string;
  verifying: boolean;
  verifyResult: WorkshopPublishVerifyResult | null;
  verifyError: string;
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const selectedSourceId = useDraft("workshopPublish.selectedSourceId", "");
const filterKey = useDraft("workshopPublish.filterKey", "");
const copyText = useCopyText("workshopPublish.copied", "workshopPublish.noticeCopyFailed");
const loading = ref(false);
const view = ref<WorkshopPublishViewResult | null>(null);
const selectedCandidateKeys = ref<string[]>([]);
const expandedKeys = ref<string[]>([]);
const iconDataUrls = ref<Record<string, string | null>>({});
const preparing = ref(false);
const prepared = ref<WorkshopPublishPrepareResult | null>(null);
const packages = ref<PackageState[]>([]);
const checkingAll = ref(false);
const manifestLoading = ref(false);
const manifestError = ref("");
const manifestResult = ref<{ source_json: string; entry_count: number } | null>(null);
const verifying = ref(false);
let iconRequestId = 0;
let manifestRequestId = 0;

const sources = computed<WorkshopSourceOption[]>(() => view.value?.sources ?? []);
const candidates = computed<WorkshopPublishCandidate[]>(() => view.value?.candidates ?? []);
const categoryOptions = computed(() => {
  const options: Array<{ value: string; label: string }> = [];
  const seen = new Set<string>();
  for (const candidate of candidates.value) {
    const key = categoryKeyOf(candidate);
    if (!seen.has(key)) {
      seen.add(key);
      options.push({ value: key, label: candidate.source_title });
    }
  }
  return options;
});
const filteredCandidates = computed(() => {
  if (filterKey.value.length === 0) {
    return [];
  }
  return candidates.value.filter((candidate) => categoryKeyOf(candidate) === filterKey.value);
});
const selectedCandidates = computed(() => {
  const selected = new Set(selectedCandidateKeys.value);
  return filteredCandidates.value.filter((candidate) => selected.has(candidateKeyOf(candidate)));
});
const selectedSource = computed(
  () => sources.value.find((item) => item.source_id === selectedSourceId.value) ?? null,
);
// Reka UI Select 将空字符串当作已选值而不显示 placeholder，这里把空值映射为 undefined。
const sourceSelectModel = computed<string | undefined>({
  get: () => (selectedSourceId.value.length > 0 ? selectedSourceId.value : undefined),
  set: (value) => {
    selectedSourceId.value = typeof value === "string" ? value : "";
  },
});
const filterSelectModel = computed<string | undefined>({
  get: () => (filterKey.value.length > 0 ? filterKey.value : undefined),
  set: (value) => {
    filterKey.value = typeof value === "string" ? value : "";
  },
});
const pickerPlaceholder = computed(() => {
  if (filterKey.value.length === 0) {
    return t("workshopPublish.pickCategoryFirst");
  }
  return t("workshopPublish.pluginPickerPlaceholder");
});
const submitRepoUrl = computed(() => {
  const source = selectedSource.value;
  if (source === null || source.repo.trim().length === 0) {
    return "-";
  }
  return `https://github.com/${source.repo}`;
});
const canGenerate = computed(
  () =>
    selectedSource.value !== null &&
    selectedCandidates.value.length > 0 &&
    selectedCandidates.value.every((item) => item.publishable) &&
    !preparing.value,
);
const allChecked = computed(
  () => packages.value.length > 0 && packages.value.every((item) => item.checkState === "ok"),
);
const manifestSignature = computed(() => {
  if (prepared.value === null || !allChecked.value) {
    return "";
  }
  const rows: string[] = [];
  for (const pkg of packages.value) {
    rows.push(`${pkg.workspace_id ?? ""}|${pkg.plugin_id}|${pkg.url.trim()}`);
  }
  return rows.join("\n");
});
const allVerified = computed(
  () =>
    packages.value.length > 0 &&
    packages.value.every((item) => item.verifyResult !== null && verifyPassed(item.verifyResult)),
);

function verifyPassed(result: WorkshopPublishVerifyResult): boolean {
  return (
    result.entry_found && result.version_matches && result.sha256_matches && result.asset_reachable
  );
}

// 把验证结果拆成可读的失败原因列表：分别指出清单缺失、版本、sha256 与资产地址问题。
function verifyFailureReasons(result: WorkshopPublishVerifyResult): string[] {
  const reasons: string[] = [];
  if (!result.entry_found) {
    reasons.push(t("workshopPublish.verifyReasonMissing"));
  } else {
    if (!result.version_matches) {
      reasons.push(t("workshopPublish.verifyReasonVersion"));
    }
    if (!result.sha256_matches) {
      reasons.push(t("workshopPublish.verifyReasonHash"));
    }
  }
  if (!result.asset_reachable) {
    reasons.push(t("workshopPublish.verifyReasonAsset"));
  }
  return reasons;
}

function isExpanded(candidate: WorkshopPublishCandidate): boolean {
  return expandedKeys.value.includes(candidateKeyOf(candidate));
}

function toggleExpanded(candidate: WorkshopPublishCandidate): void {
  const key = candidateKeyOf(candidate);
  if (expandedKeys.value.includes(key)) {
    expandedKeys.value = expandedKeys.value.filter((item) => item !== key);
    return;
  }
  expandedKeys.value = [...expandedKeys.value, key];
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

function fieldProblemText(candidate: WorkshopPublishCandidate, field: string): string {
  for (const problem of candidate.problems) {
    if (problem.field === field) {
      return problemText(problem);
    }
  }
  return "";
}

function resetPrepared(): void {
  prepared.value = null;
  packages.value = [];
  manifestResult.value = null;
  manifestError.value = "";
  manifestRequestId += 1;
}

// 读取发布视图：包含全部已登记 GitHub 插件源与所有工作区/挂载源的可发布本地插件。
async function loadView(): Promise<void> {
  loading.value = true;
  try {
    const result = await api.workshop.publish_view();
    view.value = result;
    if (!result.sources.some((item) => item.source_id === selectedSourceId.value)) {
      selectedSourceId.value = "";
    }
    if (
      filterKey.value.length > 0 &&
      !result.candidates.some((item) => categoryKeyOf(item) === filterKey.value)
    ) {
      filterKey.value = "";
    }
    const validKeys = new Set<string>();
    for (const item of result.candidates) {
      if (categoryKeyOf(item) === filterKey.value) {
        validKeys.add(candidateKeyOf(item));
      }
    }
    const kept = selectedCandidateKeys.value.filter((key) => validKeys.has(key));
    if (kept.length !== selectedCandidateKeys.value.length) {
      selectedCandidateKeys.value = kept;
    }
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    loading.value = false;
  }
}

// 读取已选插件的图标缩略图；切换选择后旧请求返回时丢弃，避免串图。
async function loadSelectedIcons(): Promise<void> {
  const requestId = ++iconRequestId;
  const current = selectedCandidates.value;
  const initial: Record<string, string | null> = {};
  for (const candidate of current) {
    initial[candidateKeyOf(candidate)] = null;
  }
  iconDataUrls.value = initial;
  const next: Record<string, string | null> = { ...initial };
  for (const candidate of current) {
    const key = candidateKeyOf(candidate);
    try {
      const result = await api.workshop.plugin_icon({
        workspace_id: candidate.workspace_id ?? null,
        plugin_id: candidate.plugin_id,
      });
      next[key] = result.data_url ?? null;
    } catch {
      next[key] = null;
    }
  }
  if (requestId === iconRequestId) {
    iconDataUrls.value = { ...next };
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

async function openPluginIndex(candidate: WorkshopPublishCandidate): Promise<void> {
  try {
    await api.workshop.open_plugin_index({
      workspace_id: candidate.workspace_id ?? null,
      plugin_id: candidate.plugin_id,
    });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

async function openReleases(): Promise<void> {
  const source = selectedSource.value;
  if (source === null) {
    return;
  }
  try {
    await api.workshop.open_source_releases({ source_id: source.source_id });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

async function openRepo(): Promise<void> {
  const source = selectedSource.value;
  if (source === null) {
    return;
  }
  try {
    await api.workshop.open_source_repo({ source_id: source.source_id });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

async function generate(): Promise<void> {
  const source = selectedSource.value;
  if (source === null || !canGenerate.value) {
    return;
  }
  preparing.value = true;
  resetPrepared();
  try {
    const result = await api.workshop.publish_prepare({
      source_id: source.source_id,
      plugins: selectedCandidates.value.map((candidate) => ({
        workspace_id: candidate.workspace_id ?? null,
        plugin_id: candidate.plugin_id,
      })),
    });
    prepared.value = result;
    const nextPackages: PackageState[] = [];
    for (const pkg of result.packages) {
      nextPackages.push({
        workspace_id: pkg.workspace_id,
        plugin_id: pkg.plugin_id,
        plugin_name: pkg.plugin_name,
        title: pkg.title,
        version: pkg.version,
        asset_name: pkg.asset_name,
        asset_url: pkg.asset_url,
        zip_path: pkg.zip_path,
        zip_size: pkg.zip_size,
        sha256: pkg.sha256,
        url: pkg.asset_url,
        checkState: "idle",
        checkError: "",
        verifying: false,
        verifyResult: null,
        verifyError: "",
      });
    }
    packages.value = nextPackages;
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    preparing.value = false;
  }
}

async function openBatchDir(): Promise<void> {
  const current = prepared.value;
  if (current === null) {
    return;
  }
  try {
    await api.workshop.open_publish_dir({ source_id: current.source_id });
  } catch (error) {
    showToast(errorDetail(error), "error");
  }
}

function onPackageUrlChange(pkg: PackageState): void {
  pkg.checkState = "idle";
  pkg.checkError = "";
  pkg.verifyResult = null;
  pkg.verifyError = "";
}

async function checkPackage(pkg: PackageState): Promise<void> {
  const url = pkg.url.trim();
  pkg.verifyResult = null;
  pkg.verifyError = "";
  if (url.length === 0) {
    pkg.checkState = "failed";
    pkg.checkError = t("workshopPublish.urlRequired");
    return;
  }
  pkg.checkState = "checking";
  pkg.checkError = "";
  try {
    const result = await api.workshop.publish_check_asset({ url });
    if (result.reachable) {
      pkg.checkState = "ok";
      pkg.checkError = "";
    } else {
      pkg.checkState = "failed";
      pkg.checkError = t("workshopPublish.assetCheckUnreachable");
    }
  } catch (error) {
    pkg.checkState = "failed";
    pkg.checkError = errorDetail(error);
  }
}

// 一个按钮统一检测全部插件包下载地址。
async function checkAllAssets(): Promise<void> {
  if (checkingAll.value || packages.value.length === 0) {
    return;
  }
  checkingAll.value = true;
  try {
    for (const pkg of packages.value) {
      await checkPackage(pkg);
    }
  } finally {
    checkingAll.value = false;
  }
}

// 所有插件包地址检测通过后自动用最终下载地址刷新 cogx-source.json（不落盘）。
async function buildManifest(): Promise<void> {
  const current = prepared.value;
  if (current === null) {
    return;
  }
  const requestId = ++manifestRequestId;
  manifestLoading.value = true;
  manifestError.value = "";
  manifestResult.value = null;
  try {
    const result = await api.workshop.publish_manifest({
      source_id: current.source_id,
      packages: packages.value.map((pkg) => ({
        workspace_id: pkg.workspace_id,
        plugin_id: pkg.plugin_id,
        asset_url: pkg.url.trim(),
      })),
    });
    if (requestId === manifestRequestId) {
      manifestResult.value = { source_json: result.source_json, entry_count: result.entry_count };
    }
  } catch (error) {
    if (requestId === manifestRequestId) {
      manifestError.value = errorDetail(error);
    }
  } finally {
    if (requestId === manifestRequestId) {
      manifestLoading.value = false;
    }
  }
}

async function verifyAll(): Promise<void> {
  const current = prepared.value;
  if (current === null || verifying.value) {
    return;
  }
  verifying.value = true;
  try {
    for (const pkg of packages.value) {
      pkg.verifying = true;
      pkg.verifyError = "";
      try {
        pkg.verifyResult = await api.workshop.publish_verify({
          source_id: current.source_id,
          plugin_id: pkg.plugin_id,
          version: pkg.version,
          sha256: pkg.sha256,
        });
      } catch (error) {
        pkg.verifyResult = null;
        pkg.verifyError = errorDetail(error);
      } finally {
        pkg.verifying = false;
      }
    }
    const ok = allVerified.value;
    showToast(
      t(ok ? "workshopPublish.verifySuccess" : "workshopPublish.verifyIncomplete"),
      ok ? "success" : "error",
    );
    if (ok) {
      await store.refreshGithubSources();
    }
  } finally {
    verifying.value = false;
  }
}

onMounted(() => {
  void loadView();
});

watch(filterKey, () => {
  const allowed = new Set<string>();
  for (const candidate of filteredCandidates.value) {
    allowed.add(candidateKeyOf(candidate));
  }
  const kept = selectedCandidateKeys.value.filter((key) => allowed.has(key));
  if (kept.length !== selectedCandidateKeys.value.length) {
    selectedCandidateKeys.value = kept;
  }
});
watch(selectedSourceId, () => {
  resetPrepared();
});
watch(selectedCandidateKeys, (keys) => {
  expandedKeys.value = expandedKeys.value.filter((key) => keys.includes(key));
  resetPrepared();
  void loadSelectedIcons();
});
watch(manifestSignature, (signature) => {
  if (signature.length === 0) {
    manifestRequestId += 1;
    manifestLoading.value = false;
    manifestResult.value = null;
    manifestError.value = "";
    return;
  }
  void buildManifest();
});
</script>

<template>
  <div class="cogx-workshop-publish-plugin flex flex-col gap-5">
    <section class="cogx-workshop-publish-plugin__select flex flex-col gap-3">
      <span class="text-sm font-medium text-foreground">{{
        t("workshopPublish.stepSelectTitle")
      }}</span>
      <div class="cogx-workshop-publish-plugin__select-grid grid gap-3 md:grid-cols-3">
        <div class="flex flex-col gap-1">
          <span class="text-xs text-muted-foreground">{{
            t("workshopPublish.sourceSelectTitle")
          }}</span>
          <Select v-model="sourceSelectModel">
            <SelectTrigger class="cogx-workshop-publish-plugin__source-select w-full">
              <SelectValue :placeholder="t('workshopPublish.sourcePlaceholder')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-if="sources.length === 0" value="__empty__" disabled>
                {{ t("workshopPublish.sourcePlaceholderEmpty") }}
              </SelectItem>
              <SelectItem
                v-for="source in sources"
                :key="source.source_id"
                :value="source.source_id"
              >
                {{ source.title }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="flex flex-col gap-1">
          <span class="text-xs text-muted-foreground">{{ t("workshopPublish.filterLabel") }}</span>
          <Select v-model="filterSelectModel">
            <SelectTrigger class="cogx-workshop-publish-plugin__filter-select w-full">
              <SelectValue :placeholder="t('workshopPublish.filterPlaceholder')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-if="categoryOptions.length === 0" value="__empty__" disabled>
                {{ t("workshopPublish.filterEmptyOptions") }}
              </SelectItem>
              <SelectItem
                v-for="option in categoryOptions"
                :key="option.value"
                :value="option.value"
              >
                {{ option.label }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="flex flex-col gap-1">
          <span class="text-xs text-muted-foreground">{{
            t("workshopPublish.pickPluginTitle")
          }}</span>
          <WorkshopPluginPicker
            :candidates="filteredCandidates"
            :model-value="selectedCandidateKeys"
            :disabled="filteredCandidates.length === 0"
            :placeholder="pickerPlaceholder"
            @update:model-value="selectedCandidateKeys = $event"
          />
        </div>
      </div>

      <div
        v-if="sources.length === 0"
        class="cogx-workshop-publish-plugin__source-empty-block flex flex-wrap items-center gap-2"
      >
        <span class="text-xs text-muted-foreground">{{ t("workshopPublish.sourceEmpty") }}</span>
        <Button
          variant="ghost"
          size="sm"
          bem="cogx-workshop-publish-plugin__go-source-button"
          @click="emit('go-source')"
        >
          {{ t("workshopPublish.goCreateSource") }}
        </Button>
      </div>
      <div
        v-if="loading && view === null"
        class="cogx-workshop-publish-plugin__loading flex min-h-16 items-center"
      >
        <Spinner class="size-5 text-muted-foreground" />
      </div>
      <div
        v-else-if="candidates.length === 0"
        class="cogx-workshop-publish-plugin__empty flex flex-wrap items-center gap-2"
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

      <div
        v-if="selectedCandidates.length > 0"
        class="cogx-workshop-publish-plugin__details flex flex-col gap-1 border-t border-border/60 pt-3"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-medium text-muted-foreground">
            {{ t("workshopPublish.detailsTitle") }}
          </span>
          <Button variant="ghost" size="sm" :loading="loading" @click="loadView">
            {{ t("workshopPublish.reloadCandidate") }}
          </Button>
        </div>
        <div
          class="cogx-workshop-publish-plugin__detail-list flex flex-col divide-y divide-border/50"
        >
          <div
            v-for="candidate in selectedCandidates"
            :key="candidateKeyOf(candidate)"
            class="cogx-workshop-publish-plugin__detail-item flex flex-col gap-2 py-2"
          >
            <div class="flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                class="cogx-workshop-publish-plugin__detail-toggle flex min-w-0 flex-wrap items-center gap-2 text-left"
                :aria-expanded="isExpanded(candidate)"
                @click="toggleExpanded(candidate)"
              >
                <span class="text-sm font-medium text-foreground">
                  {{ candidate.title || candidate.plugin_name }}
                </span>
                <Badge variant="secondary">{{ candidate.version }}</Badge>
                <Badge :variant="candidate.publishable ? 'outline' : 'destructive'">
                  {{
                    candidate.publishable
                      ? t("workshopPublish.candidatePublishable")
                      : t("workshopPublish.candidateProblems", { count: candidate.problems.length })
                  }}
                </Badge>
                <span class="text-xs text-muted-foreground">
                  {{
                    isExpanded(candidate)
                      ? t("workshopPublish.collapseDetails")
                      : t("workshopPublish.expandDetails")
                  }}
                </span>
              </button>
              <div class="flex flex-wrap items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-workshop-publish-plugin__view-index-button"
                  @click="openPluginIndex(candidate)"
                >
                  {{ t("workshopPublish.viewIndexAction") }}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-workshop-publish-plugin__open-code-button"
                  @click="openPluginCodeDir(candidate)"
                >
                  {{ t("workshopPublish.openCodeDir") }}
                </Button>
              </div>
            </div>
            <table
              v-if="isExpanded(candidate)"
              class="cogx-workshop-publish-plugin__info-table w-full table-fixed border-collapse text-sm"
            >
              <tbody>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium"
                    :class="
                      fieldProblemText(candidate, 'title').length > 0
                        ? 'text-destructive'
                        : 'text-muted-foreground'
                    "
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldTitle") }}</span>
                      <span v-if="candidate.lines.title !== null" class="font-normal opacity-70">
                        {{ lineText(candidate.lines.title) }}
                      </span>
                    </span>
                  </th>
                  <td
                    class="cogx-selectable px-2 py-1.5 align-top break-words"
                    :class="
                      fieldProblemText(candidate, 'title').length > 0 ? 'text-destructive' : ''
                    "
                  >
                    <span class="block">
                      {{ candidate.title || t("workshopPublish.fieldNotDeclared") }}
                    </span>
                    <span
                      v-if="fieldProblemText(candidate, 'title').length > 0"
                      class="block text-xs text-destructive"
                    >
                      {{ fieldProblemText(candidate, "title") }}
                    </span>
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    {{ t("workshopPublish.fieldPluginId") }}
                  </th>
                  <td class="cogx-selectable px-2 py-1.5 align-top break-all">
                    <span class="block">{{ candidate.plugin_id }}</span>
                    <span class="block text-xs text-muted-foreground">
                      {{ candidate.code_directory }}
                    </span>
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium"
                    :class="
                      fieldProblemText(candidate, 'version').length > 0
                        ? 'text-destructive'
                        : 'text-muted-foreground'
                    "
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldVersion") }}</span>
                      <span v-if="candidate.lines.version !== null" class="font-normal opacity-70">
                        {{ lineText(candidate.lines.version) }}
                      </span>
                    </span>
                  </th>
                  <td
                    class="cogx-selectable px-2 py-1.5 align-top"
                    :class="
                      fieldProblemText(candidate, 'version').length > 0 ? 'text-destructive' : ''
                    "
                  >
                    <span class="block">
                      {{ candidate.version || t("workshopPublish.fieldNotDeclared") }}
                    </span>
                    <span
                      v-if="fieldProblemText(candidate, 'version').length > 0"
                      class="block text-xs text-destructive"
                    >
                      {{ fieldProblemText(candidate, "version") }}
                    </span>
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldAuthor") }}</span>
                      <span v-if="candidate.lines.author !== null" class="font-normal opacity-70">
                        {{ lineText(candidate.lines.author) }}
                      </span>
                    </span>
                  </th>
                  <td class="cogx-selectable px-2 py-1.5 align-top">
                    {{ candidate.author || t("workshopPublish.fieldNotDeclared") }}
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldDescription") }}</span>
                      <span
                        v-if="candidate.lines.description !== null"
                        class="font-normal opacity-70"
                      >
                        {{ lineText(candidate.lines.description) }}
                      </span>
                    </span>
                  </th>
                  <td class="cogx-selectable px-2 py-1.5 align-top break-words">
                    {{ candidate.description || t("workshopPublish.fieldNotDeclared") }}
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldKeywords") }}</span>
                      <span v-if="candidate.lines.keywords !== null" class="font-normal opacity-70">
                        {{ lineText(candidate.lines.keywords) }}
                      </span>
                    </span>
                  </th>
                  <td class="cogx-selectable px-2 py-1.5 align-top break-words">
                    {{
                      candidate.keywords.length > 0
                        ? candidate.keywords.join(", ")
                        : t("workshopPublish.fieldNotDeclared")
                    }}
                  </td>
                </tr>
                <tr>
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    <span class="flex flex-col gap-0.5">
                      <span>{{ t("workshopPublish.fieldIcon") }}</span>
                      <span v-if="candidate.lines.icon !== null" class="font-normal opacity-70">
                        {{ lineText(candidate.lines.icon) }}
                      </span>
                    </span>
                  </th>
                  <td class="px-2 py-1.5 align-top">
                    <div class="flex items-center gap-2">
                      <div
                        class="cogx-workshop-publish-plugin__icon-preview flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-md bg-muted/30"
                      >
                        <img
                          v-if="iconDataUrls[candidateKeyOf(candidate)]"
                          :src="iconDataUrls[candidateKeyOf(candidate)] ?? undefined"
                          :alt="candidate.title"
                          class="size-full object-cover"
                        />
                        <span v-else class="text-[10px] text-muted-foreground">
                          {{
                            candidate.icon === null
                              ? t("workshopPublish.fieldNotDeclared")
                              : t("workshopPublish.iconPreviewUnavailable")
                          }}
                        </span>
                      </div>
                      <span class="cogx-selectable break-all text-xs">
                        {{ candidate.icon ?? t("workshopPublish.fieldNotDeclared") }}
                      </span>
                    </div>
                  </td>
                </tr>
                <tr v-if="candidate.permission_lines.length > 0">
                  <th
                    class="cogx-workshop-publish-plugin__info-label w-36 px-0 py-1.5 text-left align-top text-xs font-medium text-muted-foreground"
                  >
                    {{ t("workshopPublish.fieldPermissions") }}
                  </th>
                  <td class="px-2 py-1.5 align-top">
                    <div class="flex flex-col gap-0.5 text-xs text-muted-foreground">
                      <span v-for="line in candidate.permission_lines" :key="line">{{ line }}</span>
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </section>

    <section
      class="cogx-workshop-publish-plugin__generate flex flex-col gap-3 border-t border-border/60 pt-4"
    >
      <span class="text-sm font-medium text-foreground">{{
        t("workshopPublish.stepGenerateTitle")
      }}</span>
      <div class="flex flex-wrap items-center gap-2">
        <Button :loading="preparing" :disabled="!canGenerate" @click="generate">
          {{ t("workshopPublish.prepareAction") }}
        </Button>
        <span class="text-xs text-muted-foreground">{{ t("workshopPublish.generateHint") }}</span>
      </div>
      <template v-if="prepared !== null">
        <span class="text-xs text-muted-foreground">
          {{ t("workshopPublish.stepGenerateLinkPrefix") }}
          <button
            type="button"
            class="cogx-workshop-publish-plugin__releases-link font-medium text-primary underline underline-offset-2 hover:opacity-80 disabled:cursor-not-allowed disabled:text-muted-foreground disabled:no-underline"
            :disabled="selectedSource === null"
            @click="openReleases"
          >
            {{ t("workshopPublish.stepGenerateLinkText") }}
          </button>
          {{ t("workshopPublish.stepGenerateLinkSuffix") }}
        </span>
        <div class="flex flex-col gap-2">
          <div class="flex flex-col gap-0.5">
            <span class="text-xs text-muted-foreground">{{
              t("workshopPublish.releaseTagLabel")
            }}</span>
            <div class="flex flex-wrap items-center gap-2">
              <code class="cogx-selectable break-all text-sm">{{ prepared.release_tag }}</code>
              <Button variant="outline" size="sm" @click="copyText(prepared.release_tag)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
          </div>
          <div class="flex flex-col gap-0.5">
            <span class="text-xs text-muted-foreground">{{
              t("workshopPublish.releaseTitleLabel")
            }}</span>
            <div class="flex flex-wrap items-center gap-2">
              <code class="cogx-selectable break-all text-sm">{{ prepared.release_title }}</code>
              <Button variant="outline" size="sm" @click="copyText(prepared.release_title)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-xs text-muted-foreground">{{
              t("workshopPublish.packageDirLabel")
            }}</span>
            <Button variant="outline" size="sm" @click="openBatchDir">
              {{ t("workshopPublish.openStagingDir") }}
            </Button>
            <span class="cogx-selectable break-all text-xs text-muted-foreground">
              {{ prepared.staging_dir }}
            </span>
          </div>
        </div>
      </template>
    </section>

    <section
      class="cogx-workshop-publish-plugin__check flex flex-col gap-3 border-t border-border/60 pt-4"
    >
      <span class="text-sm font-medium text-foreground">{{
        t("workshopPublish.stepCheckTitle")
      }}</span>
      <span class="text-xs text-muted-foreground">{{ t("workshopPublish.stepCheckDesc") }}</span>
      <template v-if="prepared !== null">
        <div class="cogx-workshop-publish-plugin__packages flex flex-col gap-3">
          <div
            v-for="pkg in packages"
            :key="pkg.plugin_id"
            class="cogx-workshop-publish-plugin__package flex flex-col gap-1"
          >
            <div class="flex flex-wrap items-center gap-2 text-xs">
              <span class="text-sm font-medium text-foreground">{{ pkg.title }}</span>
              <Badge variant="secondary">{{ pkg.version }}</Badge>
              <span class="cogx-selectable break-all text-muted-foreground">{{
                pkg.asset_name
              }}</span>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <Input
                v-model="pkg.url"
                class="cogx-workshop-publish-plugin__url-input h-8 min-w-56 flex-1 text-xs"
                :placeholder="t('workshopPublish.uploadUrlPlaceholder')"
                @input="onPackageUrlChange(pkg)"
              />
              <Badge v-if="pkg.checkState === 'ok'" variant="secondary">
                {{ t("workshopPublish.assetCheckOk") }}
              </Badge>
            </div>
            <span v-if="pkg.checkError.length > 0" class="text-xs text-destructive">
              {{ pkg.checkError }}
            </span>
          </div>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            :loading="checkingAll"
            :disabled="packages.length === 0"
            @click="checkAllAssets"
          >
            {{ t("workshopPublish.checkAssetAction") }}
          </Button>
          <Badge v-if="allChecked" variant="secondary">
            {{ t("workshopPublish.assetCheckOk") }}
          </Badge>
        </div>
      </template>
      <span v-else class="text-xs text-muted-foreground">
        {{ t("workshopPublish.stepWaitingPrev") }}
      </span>
    </section>

    <section
      class="cogx-workshop-publish-plugin__submit flex flex-col gap-3 border-t border-border/60 pt-4"
    >
      <span class="text-sm font-medium text-foreground">{{
        t("workshopPublish.stepSubmitTitle")
      }}</span>
      <span class="text-xs text-muted-foreground">
        {{ t("workshopPublish.stepSubmitDescPrefix") }}
        <button
          type="button"
          class="cogx-workshop-publish-plugin__repo-link font-medium text-primary underline underline-offset-2 hover:opacity-80 disabled:cursor-not-allowed disabled:text-muted-foreground disabled:no-underline"
          :disabled="selectedSource === null"
          @click="openRepo"
        >
          {{ submitRepoUrl }}
        </button>
        {{ t("workshopPublish.stepSubmitDescSuffix") }}
      </span>
      <div
        class="cogx-workshop-publish-plugin__submit-steps cogx-selectable flex flex-col gap-0.5 text-xs text-muted-foreground"
      >
        <span>1. {{ t("workshopPublish.submitGuideOne") }}</span>
        <span>2. {{ t("workshopPublish.submitGuideTwo") }}</span>
        <span>3. {{ t("workshopPublish.submitGuideThree") }}</span>
        <span>4. {{ t("workshopPublish.submitGuideFour") }}</span>
        <span>5. {{ t("workshopPublish.submitGuideFive") }}</span>
      </div>
      <span class="cogx-workshop-publish-plugin__permission-hint text-xs text-muted-foreground">
        {{ t("workshopPublish.submitPermissionHint") }}
      </span>
      <span v-if="prepared === null" class="text-xs text-muted-foreground">
        {{ t("workshopPublish.stepWaitingPrev") }}
      </span>
      <template v-else>
        <span v-if="!allChecked" class="text-xs text-muted-foreground">
          {{ t("workshopPublish.manifestWaitingHint") }}
        </span>
        <div v-else-if="manifestLoading" class="flex min-h-8 items-center">
          <Spinner class="size-4 text-muted-foreground" />
        </div>
        <pre
          v-else-if="manifestError.length > 0"
          class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
          >{{ manifestError }}</pre>
        <template v-else-if="manifestResult !== null">
          <div class="flex flex-wrap items-center gap-2">
            <span class="cogx-selectable text-xs text-muted-foreground">
              {{ t("workshopPublish.sourceJsonLabel") }}
            </span>
            <Button variant="outline" size="sm" @click="copyText(manifestResult.source_json)">
              {{ t("workshopPublish.copyAction") }}
            </Button>
          </div>
          <pre class="cogx-selectable max-h-56 overflow-auto rounded-md bg-muted/40 p-2 text-xs">{{
            manifestResult.source_json
          }}</pre>
        </template>
      </template>
      <div class="flex flex-wrap items-center gap-2">
        <Button :loading="verifying" :disabled="manifestResult === null" @click="verifyAll">
          {{ t("workshopPublish.verifyAction") }}
        </Button>
        <Badge v-if="allVerified" variant="secondary">
          {{ t("workshopPublish.verifySuccess") }}
        </Badge>
      </div>
      <div class="cogx-workshop-publish-plugin__verify-list flex flex-col gap-1 text-xs">
        <div
          v-for="pkg in packages"
          v-show="pkg.verifyResult !== null || pkg.verifyError.length > 0"
          :key="`${pkg.plugin_id}:verify`"
          class="cogx-workshop-publish-plugin__verify-row flex flex-col gap-0.5"
        >
          <span class="text-muted-foreground">{{ pkg.title }} ({{ pkg.version }})</span>
          <span v-if="pkg.verifyError.length > 0" class="text-destructive">
            {{ pkg.verifyError }}
          </span>
          <template v-else-if="pkg.verifyResult !== null">
            <span class="cogx-selectable text-muted-foreground">
              {{
                t("workshopPublish.verifyDetails", {
                  found: pkg.verifyResult.entry_found
                    ? t("workshopPublish.yes")
                    : t("workshopPublish.no"),
                  version: pkg.verifyResult.version_matches
                    ? t("workshopPublish.yes")
                    : t("workshopPublish.no"),
                  hash: pkg.verifyResult.sha256_matches
                    ? t("workshopPublish.yes")
                    : t("workshopPublish.no"),
                  asset: pkg.verifyResult.asset_reachable
                    ? t("workshopPublish.yes")
                    : t("workshopPublish.no"),
                })
              }}
            </span>
            <span
              v-for="reason in verifyFailureReasons(pkg.verifyResult)"
              :key="reason"
              class="text-destructive"
            >
              {{ reason }}
            </span>
            <span v-if="!verifyPassed(pkg.verifyResult)" class="text-muted-foreground">
              {{ t("workshopPublish.verifyWaitMerge") }}
            </span>
          </template>
        </div>
      </div>
    </section>
  </div>
</template>
