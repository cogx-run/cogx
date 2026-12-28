<script setup lang="ts">
// 内容分区卡片：使用 shadcn-vue Card 组合，统一描边、圆角与内边距；block 为卡片 BEM 类名并固定排在 class 最前。
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@src/components/ui/card";

defineProps<{
  title?: string;
  description?: string;
  block?: string;
}>();
</script>

<template>
  <Card :bem="block" class="gap-4 py-5">
    <CardHeader
      v-if="title !== undefined || description !== undefined || $slots.actions"
      bem="cogx-section-card__header"
      class="gap-1 px-5"
    >
      <div class="cogx-section-card__heading flex min-w-0 flex-col gap-1">
        <CardTitle
          v-if="title !== undefined"
          bem="cogx-section-card__title"
          class="text-sm font-medium"
        >
          {{ title }}
        </CardTitle>
        <CardDescription
          v-if="description !== undefined && description.length > 0"
          bem="cogx-section-card__description"
          class="text-xs"
        >
          {{ description }}
        </CardDescription>
      </div>
      <CardAction
        v-if="$slots.actions"
        bem="cogx-section-card__actions"
        class="flex items-center gap-2"
      >
        <slot name="actions" />
      </CardAction>
    </CardHeader>
    <CardContent bem="cogx-section-card__content" class="flex flex-col gap-4 px-5">
      <slot />
    </CardContent>
  </Card>
</template>
