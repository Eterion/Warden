<script setup lang="ts">
// A row in Settings: what it is and one line of help, its control on the right (under them when there is no room), and
// anything more below, across the row (the `below` slot). `for` names the control the title is the label of, `label-id`
// the id a control names itself by; `mono` writes the help as a path. `even` lets a wide control (a slider) share the
// row's width.
const props = defineProps<{ title: string; for?: string; labelId?: string; mono?: boolean; even?: boolean }>();
</script>

<template>
  <div class="flex flex-col gap-3 py-3.5">
    <div class="flex min-h-8 flex-wrap items-center justify-between gap-x-6 gap-y-3">
      <div class="flex min-w-0 flex-1 basis-65 flex-col gap-0.5">
        <label v-if="props.for" :for="props.for" class="cursor-pointer self-start text-14 font-medium">{{
          props.title
        }}</label>
        <span v-else :id="props.labelId" class="cursor-default text-14 font-medium">{{ props.title }}</span>
        <span :class="props.mono ? 'font-mono text-12 wrap-anywhere text-tertiary' : 'text-13 text-tertiary'"
          ><slot name="help"
        /></span>
      </div>
      <div :class="props.even ? 'flex w-64 max-w-full shrink-0 items-center gap-3' : 'flex shrink-0 items-center'">
        <slot />
      </div>
    </div>
    <slot name="below" />
  </div>
</template>
