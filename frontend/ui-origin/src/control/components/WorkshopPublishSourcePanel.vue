<script setup lang="ts">
// 工坊发布页 → 创建插件源：五步流程，先校验仓库与是否已有清单，再生成并提交 cogx-source.json，测试通过后弹窗登记。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorDetail } from "@cogx/ui-api";
import type { WorkshopSourcePrepareResult } from "@cogx/shared/types/WorkshopSourcePrepareResult";
import type { WorkshopSourceRepoCheckResult } from "@cogx/shared/types/WorkshopSourceRepoCheckResult";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { useControlStore } from "@src/control/context";
import { useCopyText } from "@src/control/composables/useCopyText";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import GithubSourceRegisterDialog from "@src/control/components/GithubSourceRegisterDialog.vue";

const emit = defineEmits<{ (event: "go-publish"): void }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const activeType = ref("github");
const futureNotice = ref("");
const repo = useDraft("workshopPublish.source.repo", "");
const title = useDraft("workshopPublish.source.title", "");
const description = useDraft("workshopPublish.source.description", "");
const author = useDraft("workshopPublish.source.author", "");
const copyText = useCopyText("workshopPublish.copied", "workshopPublish.noticeCopyFailed");
const repoError = ref("");
const titleError = ref("");
const checking = ref(false);
const preparing = ref(false);
const testing = ref(false);
const checkResult = ref<WorkshopSourceRepoCheckResult | null>(null);
const prepareResult = ref<WorkshopSourcePrepareResult | null>(null);
const testResult = ref<WorkshopSourceTestResult | null>(null);
const checkError = ref("");
const generateError = ref("");
const testError = ref("");
const registerOpen = ref(false);
const registerRepo = ref("");
const openingNewRepo = ref(false);
const openingRepo = ref(false);

const sourceTypes = computed(() => [
  { key: "github", title: t("workshopPublish.sourceTypeGithub") },
  { key: "object", title: t("workshopPublish.sourceTypeObject") },
  { key: "server", title: t("workshopPublish.sourceTypeServer") },
  { key: "cloud", title: t("workshopPublish.sourceTypeCloud") },
]);
// 仓库是否已有 cogx-source.json：仓库校验或生成阶段任一处发现都按已存在处理。
const hasExisting = computed(
  () => checkResult.value?.has_manifest === true || prepareResult.value?.has_existing === true,
);
const existingTitle = computed(() => {
  if (checkResult.value?.has_manifest === true) {
    return checkResult.value.title;
  }
  return prepareResult.value?.title ?? "";
});
const existingEntryCount = computed(() => {
  if (checkResult.value?.has_manifest === true) {
    return checkResult.value.entry_count;
  }
  return prepareResult.value?.entry_count ?? 0;
});
const existingUpdatedAt = computed(() => {
  if (checkResult.value?.has_manifest === true) {
    return (
      checkResult.value.updated_at ??
      store.githubSources.value.find((item) => item.source_id === checkResult.value?.source_id)
        ?.updated_at ??
      null
    );
  }
  return null;
});
const normalizedRepo = computed(() => {
  const fromCheck = checkResult.value?.repo ?? "";
  if (fromCheck.length > 0) {
    return fromCheck;
  }
  return repo.value.trim();
});
const currentSourceId = computed(
  () => testResult.value?.source_id ?? checkResult.value?.source_id ?? "",
);
const alreadyRegistered = computed(() => {
  const sourceId = currentSourceId.value;
  if (sourceId.length === 0) {
    return false;
  }
  return store.githubSources.value.some((item) => item.source_id === sourceId);
});
const repoUrl = computed(() =>
  normalizedRepo.value.length > 0 ? `https://github.com/${normalizedRepo.value}` : "",
);

// 切换源类型：非 GitHub 类型只显示后续支持提示。
function chooseType(key: string): void {
  activeType.value = key;
  futureNotice.value = key === "github" ? "" : t("workshopPublish.sourceTypeFuture");
}

// 打开 GitHub 新建仓库页面，省去用户手抄地址。
async function openGithubNewRepo(): Promise<void> {
  if (openingNewRepo.value) {
    return;
  }
  openingNewRepo.value = true;
  try {
    await api.workshop.open_github_new_repo();
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    openingNewRepo.value = false;
  }
}

// 打开已填写仓库的 GitHub 主页，方便在创建源第 5 步直接去提交清单。
async function openRepo(): Promise<void> {
  if (openingRepo.value || normalizedRepo.value.length === 0) {
    return;
  }
  openingRepo.value = true;
  try {
    await api.workshop.open_github_repo({ repo: normalizedRepo.value });
  } catch (error) {
    showToast(errorDetail(error), "error");
  } finally {
    openingRepo.value = false;
  }
}

// 校验仓库可访问且检查默认分支根目录是否已有 cogx-source.json。
async function checkRepo(): Promise<void> {
  if (checking.value) {
    return;
  }
  repoError.value = repo.value.trim().length === 0 ? t("workshopPublish.sourceRepoRequired") : "";
  checkError.value = "";
  checkResult.value = null;
  prepareResult.value = null;
  testResult.value = null;
  generateError.value = "";
  testError.value = "";
  if (repoError.value.length > 0) {
    return;
  }
  checking.value = true;
  try {
    const result = await api.workshop.source_check_repo({ repo: repo.value.trim() });
    checkResult.value = result;
    if (result.has_manifest) {
      showToast(t("workshopPublish.sourceCheckExisting"), "success");
    } else {
      showToast(t("workshopPublish.sourceCheckReady"), "success");
    }
  } catch (error) {
    checkError.value = errorDetail(error);
  } finally {
    checking.value = false;
  }
}

// 校验必填项后生成初始 cogx-source.json；内容只在第 5 步展示。
function validateSourceForm(): boolean {
  repoError.value = repo.value.trim().length === 0 ? t("workshopPublish.sourceRepoRequired") : "";
  titleError.value =
    title.value.trim().length === 0 ? t("workshopPublish.sourceTitleRequired") : "";
  return repoError.value.length === 0 && titleError.value.length === 0;
}

async function generate(): Promise<void> {
  if (preparing.value || !validateSourceForm()) {
    return;
  }
  preparing.value = true;
  generateError.value = "";
  testError.value = "";
  testResult.value = null;
  try {
    const result = await api.workshop.source_prepare({
      repo: repo.value.trim(),
      title: title.value.trim(),
      description: description.value.trim(),
      author: author.value.trim(),
    });
    prepareResult.value = result;
    // 生成阶段才发现仓库已存在清单时，切到“该源已存在”分支，直接提供登记入口。
    if (result.has_existing) {
      checkResult.value = {
        source_id: result.source_id,
        repo: result.repo,
        has_manifest: true,
        title: result.title,
        description: result.description,
        author: result.author,
        entry_count: result.entry_count,
        updated_at:
          store.githubSources.value.find((item) => item.source_id === result.source_id)
            ?.updated_at ?? null,
        source_json: result.source_json,
      };
    }
  } catch (error) {
    generateError.value = errorDetail(error);
  } finally {
    preparing.value = false;
  }
}

// 测试源：校验仓库默认分支的清单与条目；通过后展示登记入口。
async function testSource(): Promise<void> {
  if (testing.value) {
    return;
  }
  testing.value = true;
  testError.value = "";
  try {
    testResult.value = await api.workshop.source_test({ repo: repo.value.trim() });
    showToast(t("workshopPublish.sourceTestPassedUnregistered"), "success");
  } catch (error) {
    testResult.value = null;
    testError.value = errorDetail(error);
    showToast(t("workshopPublish.sourceTestFailedToast"), "error");
  } finally {
    testing.value = false;
  }
}

// 打开登记弹窗：已有源在仓库校验后进入，新源在测试通过后进入。
function openRegisterDialog(): void {
  registerRepo.value = testResult.value?.repo ?? checkResult.value?.repo ?? repo.value.trim();
  registerOpen.value = true;
}

// 登记弹窗成功后刷新源列表状态，用于切换为已登记提示。
function handleRegistered(result: WorkshopSourceTestResult): void {
  testResult.value = result;
  registerOpen.value = false;
}

watch(repo, () => {
  repoError.value = "";
  checkResult.value = null;
  prepareResult.value = null;
  testResult.value = null;
  checkError.value = "";
  generateError.value = "";
  testError.value = "";
});
watch(title, () => {
  titleError.value = "";
});
</script>

<template>
  <div class="cogx-workshop-publish-source flex flex-col gap-4">
    <section class="cogx-workshop-publish-source__type flex flex-col gap-2">
      <span class="text-sm font-medium text-foreground">{{
        t("workshopPublish.createStepTypeTitle")
      }}</span>
      <div class="cogx-workshop-publish-source__types flex flex-wrap gap-2">
        <Button
          v-for="item in sourceTypes"
          :key="item.key"
          size="sm"
          :variant="activeType === item.key ? 'default' : 'outline'"
          @click="chooseType(item.key)"
        >
          {{ item.title }}
        </Button>
      </div>
      <p
        v-if="futureNotice.length > 0"
        class="cogx-workshop-publish-source__future-notice text-xs text-muted-foreground"
      >
        {{ futureNotice }}
      </p>
    </section>

    <template v-if="activeType === 'github'">
      <section
        class="cogx-workshop-publish-source__new-repo flex flex-col gap-2 border-t border-border/50 pt-4"
      >
        <span class="text-sm font-medium text-foreground">{{
          t("workshopPublish.createStepRepoTitle")
        }}</span>
        <span class="cogx-workshop-publish-source__new-repo-desc text-xs text-muted-foreground">
          {{ t("workshopPublish.sourceRepoHint") }}
        </span>
        <span class="text-xs text-muted-foreground">
          {{ t("workshopPublish.createStepRepoLinkPrefix") }}
          <button
            type="button"
            class="cogx-workshop-publish-source__new-repo-link font-medium text-primary underline underline-offset-2 hover:opacity-80 disabled:cursor-not-allowed disabled:text-muted-foreground disabled:no-underline"
            :disabled="openingNewRepo"
            @click="openGithubNewRepo"
          >
            https://github.com/new
          </button>
        </span>
      </section>

      <section
        class="cogx-workshop-publish-source__check flex flex-col gap-3 border-t border-border/50 pt-4"
      >
        <span class="text-sm font-medium text-foreground">{{
          t("workshopPublish.createStepCheckTitle")
        }}</span>
        <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
          <span
            class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
          >
            {{ t("workshopPublish.sourceRepoLabel") }}
            <span class="text-destructive">*</span>
          </span>
          <div class="cogx-workshop-publish-source__repo-row flex flex-wrap items-center gap-2">
            <Input
              v-model="repo"
              class="cogx-workshop-publish-source__repo-input min-w-64 flex-1"
              :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
              :disabled="checking"
            />
            <Button
              bem="cogx-workshop-publish-source__check-button"
              :loading="checking"
              :disabled="repo.trim().length === 0"
              @click="checkRepo"
            >
              {{ t("workshopPublish.sourceCheckAction") }}
            </Button>
          </div>
          <span v-if="repoError.length > 0" class="text-xs text-destructive">{{ repoError }}</span>
          <span v-else class="text-xs text-muted-foreground">{{
            t("workshopPublish.sourceCheckHint")
          }}</span>
        </div>
        <div v-if="checkError.length > 0" class="flex flex-col gap-1">
          <span class="text-xs font-medium text-destructive">
            {{ t("workshopPublish.sourceCheckErrorTitle") }}
          </span>
          <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
            checkError
          }}</pre>
        </div>
        <div
          v-if="checkResult !== null && checkResult.has_manifest"
          class="cogx-workshop-publish-source__existing flex flex-col gap-2 rounded-md border border-border/60 bg-muted/30 p-3"
        >
          <div class="flex flex-wrap items-center gap-2">
            <Badge variant="secondary">{{ t("workshopPublish.sourceCheckExistingBadge") }}</Badge>
            <span class="text-sm font-medium text-foreground">
              {{ existingTitle || normalizedRepo }}
            </span>
            <span class="text-xs text-muted-foreground">
              {{
                t("workshopPublish.sourceTestDetail", {
                  count: existingEntryCount,
                  time: existingUpdatedAt ?? t("workshopPublish.sourceUpdatedUnknown"),
                })
              }}
            </span>
          </div>
          <span class="text-xs text-muted-foreground">
            {{ t("workshopPublish.sourceCheckExistingDesc") }}
          </span>
          <div class="flex flex-wrap items-center gap-2">
            <Button
              v-if="!alreadyRegistered"
              bem="cogx-workshop-publish-source__register-existing-button"
              @click="openRegisterDialog"
            >
              {{ t("workshopPublish.sourceRegisterExistingAction") }}
            </Button>
            <template v-else>
              <Badge variant="secondary">{{ t("workshopPublish.sourceRegistered") }}</Badge>
              <Button variant="outline" @click="emit('go-publish')">
                {{ t("workshopPublish.goPublishPlugin") }}
              </Button>
            </template>
          </div>
        </div>
      </section>

      <section
        v-if="checkResult !== null && !hasExisting"
        class="cogx-workshop-publish-source__info flex flex-col gap-3 border-t border-border/50 pt-4"
      >
        <span class="text-sm font-medium text-foreground">{{
          t("workshopPublish.createStepInfoTitle")
        }}</span>
        <p
          class="cogx-workshop-publish-source__intro-text cogx-selectable text-xs text-muted-foreground"
        >
          {{ t("workshopPublish.sourceJsonExplain") }}
        </p>
        <div class="cogx-workshop-publish-source__form flex flex-col gap-3">
          <div class="cogx-workshop-publish-source__field-grid grid gap-3 sm:grid-cols-2">
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceTitleLabel") }}
                <span class="text-destructive">*</span>
              </span>
              <Input v-model="title" :placeholder="t('workshopPublish.sourceTitlePlaceholder')" />
              <span v-if="titleError.length > 0" class="text-xs text-destructive">
                {{ titleError }}
              </span>
            </div>
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceAuthorLabel") }}
              </span>
              <Input v-model="author" :placeholder="t('workshopPublish.sourceAuthorPlaceholder')" />
            </div>
          </div>
          <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
            <span
              class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
            >
              {{ t("workshopPublish.sourceDescriptionLabel") }}
            </span>
            <Input
              v-model="description"
              :placeholder="t('workshopPublish.sourceDescriptionPlaceholder')"
            />
          </div>
          <div class="cogx-workshop-publish-source__actions flex flex-wrap items-center gap-2">
            <Button :loading="preparing" @click="generate">
              {{ t("workshopPublish.sourceGenerateAction") }}
            </Button>
          </div>
          <div v-if="generateError.length > 0" class="flex flex-col gap-1">
            <span class="text-xs font-medium text-destructive">
              {{ t("workshopPublish.sourceGenerateErrorTitle") }}
            </span>
            <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
              generateError
            }}</pre>
          </div>
        </div>
      </section>

      <section
        v-if="prepareResult !== null && !prepareResult.has_existing"
        class="cogx-workshop-publish-source__commit flex flex-col gap-3 border-t border-border/50 pt-4"
      >
        <span class="text-sm font-medium text-foreground">{{
          t("workshopPublish.createStepCommitTitle")
        }}</span>
        <span class="text-xs text-muted-foreground">
          {{ t("workshopPublish.sourceCommitDescPrefix") }}
          <button
            type="button"
            class="cogx-workshop-publish-source__repo-link cogx-selectable break-all font-medium text-primary underline underline-offset-2 hover:opacity-80 disabled:cursor-not-allowed disabled:text-muted-foreground disabled:no-underline"
            :disabled="repoUrl.length === 0 || openingRepo"
            @click="openRepo"
          >
            {{ repoUrl }}
          </button>
        </span>
        <div
          class="cogx-workshop-publish-source__steps cogx-selectable flex flex-col gap-0.5 text-xs text-muted-foreground"
        >
          <span>1. {{ t("workshopPublish.createGuideOne") }}</span>
          <span>2. {{ t("workshopPublish.createGuideTwo") }}</span>
          <span>3. {{ t("workshopPublish.createGuideThree") }}</span>
          <span>4. {{ t("workshopPublish.createGuideFour") }}</span>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <span class="cogx-selectable text-xs text-muted-foreground">
            {{ t("workshopPublish.sourceJsonLabel") }}
          </span>
          <Button variant="outline" size="sm" @click="copyText(prepareResult.source_json)">
            {{ t("workshopPublish.copyAction") }}
          </Button>
        </div>
        <pre class="cogx-selectable max-h-56 overflow-auto rounded-md bg-muted/40 p-2 text-xs">{{
          prepareResult.source_json
        }}</pre>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            bem="cogx-workshop-publish-source__test-button"
            :loading="testing"
            @click="testSource"
          >
            {{ t("workshopPublish.sourceTestAction") }}
          </Button>
          <Button
            v-if="testResult !== null && !alreadyRegistered"
            bem="cogx-workshop-publish-source__register-new-button"
            @click="openRegisterDialog"
          >
            {{ t("workshopPublish.sourceRegisterNewAction") }}
          </Button>
          <template v-if="alreadyRegistered">
            <Badge variant="secondary">{{ t("workshopPublish.sourceRegistered") }}</Badge>
            <Button variant="outline" @click="emit('go-publish')">
              {{ t("workshopPublish.goPublishPlugin") }}
            </Button>
          </template>
        </div>
        <div v-if="testError.length > 0" class="flex flex-col gap-1">
          <span class="text-xs font-medium text-destructive">
            {{ t("workshopPublish.sourceTestErrorTitle") }}
          </span>
          <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
            testError
          }}</pre>
        </div>
        <div
          v-if="testResult !== null"
          class="cogx-workshop-publish-source__test-result flex flex-col gap-1 text-xs"
        >
          <span class="text-sm font-medium">{{ testResult.title }}</span>
          <span class="text-muted-foreground">
            {{
              t("workshopPublish.sourceTestDetail", {
                count: testResult.entry_count,
                time: testResult.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
              })
            }}
          </span>
        </div>
      </section>
    </template>

    <GithubSourceRegisterDialog
      v-model:open="registerOpen"
      :initial-repo="registerRepo"
      @registered="handleRegistered"
    />
  </div>
</template>
