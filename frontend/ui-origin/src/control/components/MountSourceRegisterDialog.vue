<script setup lang="ts">
// 登记挂载源弹窗：选择目录或粘贴路径，首次登记时确定不可再修改的源名称。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import { errorDetail } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { showToast } from "@src/control/toast";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{
  (event: "update:open", value: boolean): void;
  (event: "registered", source: MountSourceView): void;
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const pathValue = ref("");
const titleValue = ref("");
const pathError = ref("");
const titleError = ref("");
const submitError = ref("");
const picking = ref(false);
const submitting = ref(false);

// 弹窗每次打开都重置表单与旧错误，避免残留上一次输入。
function resetForm(): void {
  pathValue.value = "";
  titleValue.value = "";
  pathError.value = "";
  titleError.value = "";
  submitError.value = "";
}

function closeDialog(): void {
  if (submitting.value) {
    return;
  }
  resetForm();
  emit("update:open", false);
}

// 打开系统目录选择器，选中后回填路径输入框。
async function pickDirectory(): Promise<void> {
  if (picking.value) {
    return;
  }
  picking.value = true;
  try {
    const result = await api.dialog.pick_directory({ title: t("workshopMount.pickDirTitle") });
    const selected = result.path;
    if (selected !== null && selected.length > 0) {
      pathValue.value = selected;
      pathError.value = "";
    }
  } catch (error) {
    submitError.value = errorDetail(error);
  } finally {
    picking.value = false;
  }
}

// 校验必填项后调用宿主登记挂载源；成功后通知父级定位到新标签。
async function submit(): Promise<void> {
  if (submitting.value) {
    return;
  }
  pathError.value = pathValue.value.trim().length === 0 ? t("workshopMount.pathRequired") : "";
  titleError.value = titleValue.value.trim().length === 0 ? t("workshopMount.titleRequired") : "";
  submitError.value = "";
  if (pathError.value.length > 0 || titleError.value.length > 0) {
    return;
  }
  submitting.value = true;
  try {
    const source = await api.source.register({
      path: pathValue.value.trim(),
      title: titleValue.value.trim(),
    });
    await store.refreshMountSources();
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
    showToast(t("workshopMount.registerToast", { title: source.title }), "success");
    emit("registered", source);
    resetForm();
    emit("update:open", false);
  } catch (error) {
    submitError.value = errorDetail(error);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <Dialog
    :open="props.open"
    @update:open="
      (value: boolean) => {
        if (!value) {
          closeDialog();
        } else {
          emit('update:open', true);
        }
      }
    "
  >
    <DialogContent class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ t("workshopMount.registerTitle") }}</DialogTitle>
        <DialogDescription>{{ t("workshopMount.registerDialogDesc") }}</DialogDescription>
      </DialogHeader>
      <div class="cogx-mount-register-dialog__form flex flex-col gap-3">
        <div class="cogx-mount-register-dialog__field flex flex-col gap-1">
          <span class="cogx-mount-register-dialog__label text-xs font-medium text-muted-foreground">
            {{ t("workshopMount.diskPathLabel") }}
            <span class="text-destructive">*</span>
          </span>
          <div class="cogx-mount-register-dialog__path-row flex flex-wrap items-center gap-2">
            <Input
              v-model="pathValue"
              class="cogx-mount-register-dialog__path-input min-w-56 flex-1"
              :placeholder="t('workshopMount.pathPlaceholder')"
              :disabled="submitting"
              @update:model-value="pathError = ''"
            />
            <Button
              variant="outline"
              bem="cogx-mount-register-dialog__choose-dir-button"
              :loading="picking"
              :disabled="submitting"
              @click="pickDirectory"
            >
              {{ t("workshopMount.chooseDir") }}
            </Button>
          </div>
          <span v-if="pathError.length > 0" class="text-xs text-destructive">{{ pathError }}</span>
        </div>
        <div class="cogx-mount-register-dialog__field flex flex-col gap-1">
          <span class="cogx-mount-register-dialog__label text-xs font-medium text-muted-foreground">
            {{ t("workshopMount.titleLabel") }}
            <span class="text-destructive">*</span>
          </span>
          <Input
            v-model="titleValue"
            maxlength="80"
            :placeholder="t('workshopMount.titlePlaceholder')"
            :disabled="submitting"
            @update:model-value="titleError = ''"
          />
          <span v-if="titleError.length > 0" class="text-xs text-destructive">{{
            titleError
          }}</span>
          <span v-else class="text-xs text-muted-foreground">{{
            t("workshopMount.titleImmutableHint")
          }}</span>
        </div>
        <pre
          v-if="submitError.length > 0"
          class="cogx-mount-register-dialog__error cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
          >{{ submitError }}</pre>
      </div>
      <DialogFooter class="gap-2">
        <Button
          variant="outline"
          bem="cogx-mount-register-dialog__cancel-button"
          :disabled="submitting"
          @click="closeDialog"
        >
          {{ t("common.cancel") }}
        </Button>
        <Button
          bem="cogx-mount-register-dialog__confirm-button"
          :loading="submitting"
          @click="submit"
        >
          {{ t("workshopMount.registerConfirm") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
