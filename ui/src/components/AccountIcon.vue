<script setup lang="ts">
// An account's mark: its provider's.
import type { Account } from '../api';
import ProviderTile from './ProviderTile.vue';

const props = withDefaults(defineProps<{ account: Pick<Account, 'provider'>; size?: 'sm' | 'lg' }>(), { size: 'sm' });
</script>

<template>
  <ProviderTile
    :provider="props.account.provider"
    :size="props.size"
    :label="props.account.provider === 'claude' ? 'Claude' : 'Codex'"
    data-account-mark
  />
</template>
