<script setup lang="ts">
// 内容分区卡片：使用 shadcn-vue Card 组合，统一描边、圆角与内边距。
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
}>();
</script>

<template>
  <Card class="gap-4 py-5">
    <CardHeader
      v-if="title !== undefined || description !== undefined || $slots.actions"
      class="gap-1 px-5"
    >
      <div class="flex min-w-0 flex-col gap-1">
        <CardTitle v-if="title !== undefined" class="text-sm font-medium">{{ title }}</CardTitle>
        <CardDescription v-if="description !== undefined && description.length > 0" class="text-xs">
          {{ description }}
        </CardDescription>
      </div>
      <CardAction v-if="$slots.actions" class="flex items-center gap-2">
        <slot name="actions" />
      </CardAction>
    </CardHeader>
    <CardContent class="flex flex-col gap-4 px-5">
      <slot />
    </CardContent>
  </Card>
</template>
