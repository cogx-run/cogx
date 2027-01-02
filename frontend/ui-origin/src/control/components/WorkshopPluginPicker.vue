<script setup lang="ts">
// 工坊本地插件选择器：可搜索、可多选的下拉面板，固定定位挂到 body，避免被卡片或滚动容器裁切。

import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretDown, PhMagnifyingGlass } from "@phosphor-icons/vue";
import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import { candidateKeyOf } from "@src/control/workshop-candidate";

const props = defineProps<{
  candidates: WorkshopPublishCandidate[];
  modelValue: string[];
  disabled?: boolean;
  placeholder: string;
}>();
const emit = defineEmits<{ (event: "update:modelValue", value: string[]): void }>();

const { t } = useI18n();
const open = ref(false);
const search = ref("");
const searchInput = ref<{ focus: () => void } | null>(null);
const triggerWrap = ref<HTMLElement | null>(null);
const panelStyle = ref<Record<string, string>>({});

const selectedCandidates = computed(() => {
  const selected = new Set(props.modelValue);
  return props.candidates.filter((candidate) => selected.has(candidateKeyOf(candidate)));
});
const triggerLabel = computed(() => {
  const count = selectedCandidates.value.length;
  if (count === 0) {
    return props.placeholder;
  }
  if (count === 1) {
    const only = selectedCandidates.value[0];
    return `${only.title || only.plugin_name} (${only.version})`;
  }
  return t("workshopPublish.pluginPickerSelectedCount", { count });
});
const filtered = computed(() => {
  const keyword = search.value.trim().toLowerCase();
  if (keyword.length === 0) {
    return props.candidates;
  }
  return props.candidates.filter((candidate) => {
    const haystack = [
      candidate.title,
      candidate.plugin_name,
      candidate.plugin_id,
      candidate.version,
      candidate.source_title,
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(keyword);
  });
});

// 按触发按钮位置计算固定面板坐标，避免随着卡片滚动或溢出被裁切。
function updatePosition(): void {
  const element = triggerWrap.value;
  if (element === null) {
    return;
  }
  const rect = element.getBoundingClientRect();
  const width = Math.max(rect.width, 280);
  const maxLeft = Math.max(8, window.innerWidth - width - 8);
  const left = Math.min(Math.max(8, rect.left), maxLeft);
  const spaceBelow = window.innerHeight - rect.bottom - 8;
  const maxHeight = Math.min(320, Math.max(180, spaceBelow));
  panelStyle.value = {
    top: `${Math.round(rect.bottom + 4)}px`,
    left: `${Math.round(left)}px`,
    width: `${Math.round(width)}px`,
    maxHeight: `${Math.round(maxHeight)}px`,
  };
}

function toggle(): void {
  if (props.disabled === true) {
    return;
  }
  open.value = !open.value;
  if (open.value) {
    search.value = "";
    updatePosition();
    void nextTick(() => {
      searchInput.value?.focus();
    });
  }
}

function close(): void {
  open.value = false;
}

function toggleCandidate(candidate: WorkshopPublishCandidate): void {
  const key = candidateKeyOf(candidate);
  const next = props.modelValue.includes(key)
    ? props.modelValue.filter((item) => item !== key)
    : [...props.modelValue, key];
  emit("update:modelValue", next);
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && open.value) {
    close();
  }
}

watch(open, (value) => {
  if (value) {
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    window.addEventListener("keydown", handleKeydown);
  } else {
    window.removeEventListener("resize", updatePosition);
    window.removeEventListener("scroll", updatePosition, true);
    window.removeEventListener("keydown", handleKeydown);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("resize", updatePosition);
  window.removeEventListener("scroll", updatePosition, true);
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <div ref="triggerWrap" class="cogx-workshop-plugin-picker relative">
    <Button
      variant="outline"
      bem="cogx-workshop-plugin-picker__trigger"
      class="w-full justify-between"
      :disabled="disabled === true"
      :aria-expanded="open"
      @click="toggle"
    >
      <span
        class="cogx-workshop-plugin-picker__value truncate text-left"
        :class="selectedCandidates.length === 0 ? 'text-muted-foreground' : ''"
      >
        {{ triggerLabel }}
      </span>
      <PhCaretDown class="size-4 shrink-0 opacity-60" aria-hidden="true" />
    </Button>
  </div>
  <Teleport to="body">
    <template v-if="open">
      <div class="cogx-workshop-plugin-picker__backdrop fixed inset-0 z-[60]" @click="close" />
      <div
        class="cogx-workshop-plugin-picker__panel fixed z-[61] flex flex-col gap-1 rounded-md border border-border bg-popover p-1 shadow-md"
        :style="panelStyle"
      >
        <div class="cogx-workshop-plugin-picker__search relative px-1 pt-1">
          <PhMagnifyingGlass
            class="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            ref="searchInput"
            v-model="search"
            class="cogx-workshop-plugin-picker__search-input h-8 pl-7 text-xs"
            :placeholder="t('workshopPublish.pluginPickerSearchPlaceholder')"
          />
        </div>
        <div class="cogx-workshop-plugin-picker__list flex min-h-0 flex-1 flex-col overflow-y-auto">
          <span
            v-if="filtered.length === 0"
            class="cogx-workshop-plugin-picker__empty px-2 py-2 text-xs text-muted-foreground"
          >
            {{ t("workshopPublish.pluginPickerNoMatch") }}
          </span>
          <button
            v-for="candidate in filtered"
            :key="candidateKeyOf(candidate)"
            type="button"
            class="cogx-workshop-plugin-picker__option flex w-full flex-col gap-0.5 rounded-sm px-2 py-1.5 text-left hover:bg-accent"
            :class="modelValue.includes(candidateKeyOf(candidate)) ? 'bg-accent' : ''"
            @click="toggleCandidate(candidate)"
          >
            <span class="flex flex-wrap items-center gap-1.5">
              <span
                class="cogx-workshop-plugin-picker__check inline-flex size-3.5 shrink-0 items-center justify-center rounded-sm border text-[10px]"
                :class="
                  modelValue.includes(candidateKeyOf(candidate))
                    ? 'border-primary bg-primary text-primary-foreground'
                    : 'border-muted-foreground/50'
                "
                aria-hidden="true"
              >
                {{ modelValue.includes(candidateKeyOf(candidate)) ? "✓" : "" }}
              </span>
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
            </span>
            <span class="pl-5 text-xs text-muted-foreground">{{ candidate.source_title }}</span>
          </button>
        </div>
      </div>
    </template>
  </Teleport>
</template>
