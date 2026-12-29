<script setup lang="ts">
// A button with text. Primary (the accent) comes first in a group; outline is the everyday one (sm: small, on a list row);
// quiet has no edge until hovered (md, or sm as small as the legends' text); link is underlined text. An icon, when
// given, comes before the text; busy sets aria-busy and turns the icon slowly. One that cannot be used says why
// (`disabledReason`); one usable only sometimes passes `null` while it is, so it stays the same element and keeps focus.
import type { Component } from 'vue';
import { vSyncSpin } from './spin';
import WTooltip from './WTooltip.vue';

defineOptions({ inheritAttrs: false });
const emit = defineEmits<{ click: [event: MouseEvent] }>();

const props = withDefaults(
  defineProps<{
    variant?: 'primary' | 'outline' | 'quiet' | 'link';
    size?: 'md' | 'sm';
    icon?: Component;
    busy?: boolean;
    type?: 'button' | 'submit';
    disabledReason?: string | null;
  }>(),
  {
    variant: 'outline',
    size: 'md',
    icon: undefined,
    busy: false,
    type: 'button',
    disabledReason: undefined,
  },
);

const BASE =
  'inline-flex shrink-0 cursor-pointer items-center whitespace-nowrap focus-visible:outline-2 focus-visible:outline-indicator disabled:cursor-not-allowed disabled:opacity-40';

function look(): string {
  const icon = !!props.icon;
  switch (props.variant) {
    case 'primary':
      return `h-8 rounded-lg bg-primary text-13 font-semibold text-on-primary shadow-button hov:bg-primary-hover press:bg-primary-press focus-visible:outline-offset-2 ${icon ? 'gap-1.5 pr-3 pl-2.5' : 'px-3'}`;
    case 'outline':
      return `${props.size === 'sm' ? 'h-7 text-12' : 'h-8 text-13'} rounded-lg bg-panel font-medium text-text shadow-outline inset-ring-1 inset-ring-outline-border hov:bg-chip-off press:bg-press focus-visible:outline-offset-2 ${icon ? 'gap-1.5 pr-3 pl-2.5' : props.size === 'sm' ? 'px-2.5' : 'px-3'}`;
    case 'quiet':
      return props.size === 'md'
        ? 'h-8 gap-1.5 rounded-lg px-2.5 text-13 font-medium text-secondary hov:bg-chip-off press:bg-press focus-visible:outline-offset-2'
        : 'h-7 gap-1.5 rounded-lg px-2 text-12 text-secondary hov:bg-chip-off press:bg-press';
    case 'link':
      return 'h-6 rounded-sm px-1.5 text-12 font-medium text-secondary underline-offset-2 hov:underline press:bg-press';
  }
}

function iconClass(): string {
  if (props.variant === 'primary') return 'size-3.75';
  if (props.variant === 'quiet') return props.size === 'md' ? 'size-3.5' : 'size-3 text-icon';
  return 'size-3.75 text-icon';
}
</script>

<template>
  <!-- One element whether or not it can be used now (`null`: it can), so focus stays on it as that changes. -->
  <WTooltip
    v-if="props.disabledReason !== undefined"
    :text="props.disabledReason ?? ''"
    :disabled="!props.disabledReason"
    as-child
  >
    <button
      v-bind="$attrs"
      :type="props.disabledReason ? 'button' : props.type"
      :aria-disabled="props.disabledReason ? 'true' : undefined"
      :class="[BASE, look(), props.disabledReason && 'cursor-not-allowed']"
      @click="!props.disabledReason && emit('click', $event)"
    >
      <span :class="['inline-flex items-center gap-1.5', props.disabledReason && 'opacity-40']">
        <component :is="props.icon" v-if="props.icon" :class="iconClass()" aria-hidden="true" />
        <slot />
      </span>
    </button>
  </WTooltip>
  <button
    v-else
    v-bind="$attrs"
    :type="props.type"
    :aria-busy="props.busy || undefined"
    :class="[BASE, look()]"
    @click="emit('click', $event)"
  >
    <span
      v-if="props.icon"
      v-sync-spin
      :class="['inline-flex', iconClass(), props.busy && 'animate-spin-slow']"
      aria-hidden="true"
    >
      <component :is="props.icon" class="size-full" :stroke-width="props.variant === 'primary' ? 2.2 : undefined" />
    </span>
    <slot />
  </button>
</template>
