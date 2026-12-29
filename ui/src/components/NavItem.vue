<script setup lang="ts">
// An item in the sidebar or the Settings nav: an icon and a label. The current page's is raised off the canvas, its
// icon in the text colour. With `href` it is a link, otherwise a button; clicks fall through to it. `collapsed` (the
// sidebar) leaves the icon where it is, hides the label (still its name) and says it in the shared tooltip to the
// right.
import type { Component } from 'vue';
import WTooltip from './WTooltip.vue';

defineOptions({ inheritAttrs: false });
const props = defineProps<{ icon: Component; current?: boolean; href?: string; collapsed?: boolean; tip?: string }>();
</script>

<template>
  <WTooltip :text="props.tip ?? ''" :disabled="!props.collapsed || !props.tip" side="right" as-child>
    <component
      :is="props.href === undefined ? 'button' : 'a'"
      v-bind="$attrs"
      :type="props.href === undefined ? 'button' : undefined"
      :href="props.href"
      :aria-current="props.current ? 'page' : undefined"
      :class="[
        'relative flex h-9 w-full min-w-9 cursor-pointer items-center gap-3 overflow-hidden rounded-lg px-2.25 text-left text-14 font-medium focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-indicator',
        props.current
          ? 'bg-active text-text shadow-active hov:bg-active-hover press:bg-press'
          : 'text-secondary hov:bg-chip-off hov:text-text press:bg-press press:text-text',
      ]"
    >
      <component
        :is="props.icon"
        :class="['size-4.5 shrink-0', props.current ? 'text-text' : 'text-icon']"
        aria-hidden="true"
      />
      <span
        :class="[
          'sidebar-label flex min-w-0 flex-auto items-center gap-2 whitespace-nowrap',
          props.collapsed && 'opacity-0',
        ]"
        ><slot
      /></span>
    </component>
  </WTooltip>
</template>
