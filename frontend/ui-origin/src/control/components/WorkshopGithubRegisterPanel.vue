<script setup lang="ts">
// 工坊 → 登记 Github 源：输入已建好的 GitHub 仓库地址，拉取校验仓库里的 cogx-source.json 后登记。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorDetail } from "@cogx/ui-api";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { useControlStore } from "@src/control/context";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const repo = useDraft("workshopGithubRegister.repo", "");
const repoError = ref("");
const error = ref("");
const submitting = ref(false);
const result = ref<WorkshopSourceTestResult | null>(null);

// 校验必填项后拉取并登记已建好的源；仓库格式与清单校验由 Rust 边界统一完成。
async function register(): Promise<void> {
  if (submitting.value) {
    return;
  }
  repoError.value = "";
  error.value = "";
  if (repo.value.trim().length === 0) {
    repoError.value = t("workshopGithub.repoRequired");
    return;
  }
  submitting.value = true;
  try {
    result.value = await api.workshop.source_register({ repo: repo.value.trim() });
    await store.refreshGithubSources();
    showToast(t("workshopPublish.sourceRegistered"), "success");
  } catch (caught) {
    error.value = errorDetail(caught);
  } finally {
    submitting.value = false;
  }
}

watch(repo, () => {
  repoError.value = "";
  error.value = "";
});
</script>

<template>
  <div class="cogx-workshop-github-register flex flex-col gap-2">
    <span class="text-sm font-medium text-foreground">{{
      t("workshopGithub.registerCardTitle")
    }}</span>
    <div class="cogx-workshop-github-register__form flex flex-col gap-2">
      <div class="cogx-workshop-github-register__field flex flex-col gap-1">
        <span
          class="cogx-workshop-github-register__label text-xs font-medium text-muted-foreground"
        >
          {{ t("workshopGithub.repoLabel") }}
          <span class="text-destructive">*</span>
        </span>
        <div class="cogx-workshop-github-register__row flex flex-wrap items-center gap-2">
          <Input
            v-model="repo"
            class="cogx-workshop-github-register__repo-input w-full sm:max-w-md"
            :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
            @keyup.enter="register"
          />
          <Button :loading="submitting" @click="register">
            {{ t("workshopGithub.registerSubmit") }}
          </Button>
        </div>
        <span v-if="repoError.length > 0" class="text-xs text-destructive">{{ repoError }}</span>
        <span v-else class="text-xs text-muted-foreground">
          {{ t("workshopGithub.registerHint") }}
        </span>
      </div>
      <pre
        v-if="error.length > 0"
        class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
        >{{ error }}</pre>
      <div
        v-if="result !== null"
        class="cogx-workshop-github-register__result flex flex-wrap items-center gap-2 text-xs"
      >
        <Badge variant="secondary">{{ t("workshopPublish.sourceRegistered") }}</Badge>
        <span class="text-sm font-medium">{{ result.title }}</span>
        <span class="text-muted-foreground">
          {{
            t("workshopGithub.registeredSummary", {
              count: result.entry_count,
              time: result.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
            })
          }}
        </span>
      </div>
    </div>
  </div>
</template>
