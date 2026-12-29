<script setup lang="ts">
// The app's switch: a pill with a white knob that slides, the track grey when off and the accent when on. Hovered (or its
// label hovered) the track goes a step darker, pressed one more. Nothing scales. `sm` is a smaller one for a line of
// small text (the Sessions header's "Ended and not known").
//
// A switch that cannot be changed says why (`disabledReason`): it stays focusable with `aria-disabled`, shows the
// reason in the shared tooltip on hover and keyboard focus, and does nothing when activated. Only the track fades,
// so the focus ring keeps its full contrast. The root is styled by `aria-checked`, not `data-state`, because the
// tooltip trigger sets its own `data-state` on it.
import { SwitchRoot, SwitchThumb } from 'reka-ui';
import { computed } from 'vue';
import { vLabelState } from './labels';
import WTooltip from './WTooltip.vue';

const model = defineModel<boolean>({ required: true });
const props = withDefaults(defineProps<{ label: string; disabledReason?: string; size?: 'md' | 'sm' }>(), {
  disabledReason: undefined,
  size: 'md',
});

const SIZE = {
  md: { root: 'h-5 w-9', thumb: 'size-4 data-[state=checked]:translate-x-4' },
  sm: { root: 'h-4 w-7', thumb: 'size-3 data-[state=checked]:translate-x-3' },
};

const root = computed(
  () =>
    `group relative block shrink-0 cursor-pointer rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator aria-disabled:cursor-not-allowed ${SIZE[props.size].root}`,
);
const track =
  'absolute inset-0 rounded-full bg-control group-hov:bg-control-press group-press:bg-control-press group-aria-checked:bg-primary group-aria-checked:group-hov:bg-primary-hover group-aria-checked:group-press:bg-primary-press group-aria-disabled:opacity-40';
const thumb = computed(
  () => `slides absolute top-0.5 left-0.5 block rounded-full bg-knob shadow-knob ${SIZE[props.size].thumb}`,
);
</script>

<template>
  <WTooltip v-if="props.disabledReason" :text="props.disabledReason" as-child>
    <SwitchRoot :model-value="model" :aria-label="props.label" aria-disabled="true" as-child>
      <button v-label-state type="button" :class="root">
        <span :class="track"><SwitchThumb :class="thumb" /></span>
      </button>
    </SwitchRoot>
  </WTooltip>
  <SwitchRoot v-else v-model="model" :aria-label="props.label" as-child>
    <button v-label-state type="button" :class="root">
      <span :class="track"><SwitchThumb :class="thumb" /></span>
    </button>
  </SwitchRoot>
</template>
