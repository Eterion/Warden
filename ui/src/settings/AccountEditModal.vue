<script setup lang="ts">
// Editing an account (its name) or removing it, as a second modal on top of Settings.
import { ref, watch } from 'vue';
import { api, type Account } from '../api';
import AccountIcon from '../components/AccountIcon.vue';
import AppModal from '../components/AppModal.vue';
import { keptWhileClosing } from '../components/kept';
import WButton from '../components/WButton.vue';
import WTextField from '../components/WTextField.vue';
import { act } from '../store';

const open = defineModel<boolean>('open', { required: true });
const props = defineProps<{ account: Account | null; mode: 'edit' | 'remove' }>();
/** While the change is sent (true), and once it has been answered (false). */
const emit = defineEmits<{ busy: [boolean] }>();
const name = ref('');
/** What the modal draws: closing clears the account, but the closing animation still shows it. */
const shown = keptWhileClosing(
  () => open.value,
  () => ({ account: props.account, mode: props.mode }),
);
const error = ref<string | null>(null);

watch(open, (o) => {
  if (o) {
    name.value = props.account?.label ?? '';
    error.value = null;
  }
});

async function confirm(): Promise<void> {
  const a = props.account;
  if (!a) return;
  emit('busy', true);
  const patch = { label: name.value };
  error.value = await act(() =>
    props.mode === 'remove'
      ? api.remove(a.id)
      : a.id === 'main'
        ? api.renameMain(patch.label)
        : api.update(a.id, patch),
  );
  emit('busy', false);
  if (!error.value) open.value = false;
}
</script>

<template>
  <AppModal
    v-model:open="open"
    :title="shown.mode === 'edit' ? `Edit ${shown.account?.label ?? ''}` : `Remove ${shown.account?.label ?? ''}`"
    stacked
  >
    <form class="flex w-full max-w-132 flex-col gap-5 rounded-2xl bg-modal p-6 shadow-modal" @submit.prevent="confirm">
      <div class="flex flex-col gap-1">
        <h2 class="flex items-center gap-3 text-16 font-semibold">
          <AccountIcon v-if="shown.mode === 'edit' && shown.account" :account="shown.account" size="lg" />
          {{ shown.mode === 'edit' ? `Edit ${shown.account?.label}` : `Remove ${shown.account?.label}?` }}
        </h2>
        <span v-if="shown.mode === 'remove'" class="text-13 text-secondary">
          Warden forgets the account and its readings. The folder and its login stay as they are; add it again any time.
        </span>
      </div>
      <div class="flex flex-col gap-3">
        <div v-if="shown.mode === 'edit'" class="flex items-center gap-3">
          <label for="edit-name" class="w-16 shrink-0 text-13 text-secondary">Name</label>
          <WTextField id="edit-name" v-model="name" maxlength="60" class="min-w-0 flex-auto" />
        </div>
        <!-- The folder, which the Accounts table shows only on hover. -->
        <div class="flex items-center gap-3">
          <span class="w-16 shrink-0 text-13 text-secondary">Folder</span>
          <span class="min-w-0 flex-auto font-mono text-12 wrap-anywhere text-secondary">{{
            shown.account?.folder
          }}</span>
        </div>
      </div>
      <p v-if="error" role="alert" class="text-13 font-medium text-attn">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <WButton variant="primary" type="submit">{{ shown.mode === 'edit' ? 'Save' : 'Remove' }}</WButton>
        <WButton @click="open = false">Cancel</WButton>
      </div>
    </form>
  </AppModal>
</template>
