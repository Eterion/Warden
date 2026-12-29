<script setup lang="ts">
// A provider's plain mark: Claude's orange spark, Codex's in the text colour (black in light, white in dark); `muted` for
// one that is switched off.
import type { Provider } from '../api';

const props = withDefaults(
  defineProps<{ provider: Provider; size?: 'xs' | 'sm' | 'md' | 'lg'; label?: string; muted?: boolean }>(),
  {
    size: 'md',
    label: undefined,
  },
);

// Codex's mark is drawn a little smaller than Claude's so both read the same size.
const sizes = {
  xs: { claude: 'size-3.25', codex: 'size-3' },
  sm: { claude: 'size-3.75', codex: 'size-3.5' },
  md: { claude: 'size-4.5', codex: 'size-4' },
  lg: { claude: 'size-5', codex: 'size-4.5' },
} as const;
</script>

<template>
  <span
    :role="props.label ? 'img' : undefined"
    :aria-label="props.label"
    :aria-hidden="props.label ? undefined : 'true'"
    :data-provider="props.provider"
    :class="[
      'block shrink-0',
      props.provider === 'claude' ? 'claude-mark' : 'codex-mark',
      props.muted ? 'text-icon' : props.provider === 'claude' ? 'text-claude' : 'text-text',
      sizes[props.size][props.provider],
    ]"
  ></span>
</template>
