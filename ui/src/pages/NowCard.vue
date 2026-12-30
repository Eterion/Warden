<script setup lang="ts">
// Now, on the Overview: the sessions in one list, what needs the user first, then what works, what is idle, and, folded
// away (remembered), what has ended or is not known. Each line says the session's name and project, what it does, on
// which account and for how long. A session started by another sits under it, in the same group. While Warden is connected
// to Azure DevOps, a line also says which work item its session is for and how far that is, and opens it.
import { Hand } from '@lucide/vue';
import { computed, ref } from 'vue';
import type { Account, Session } from '../api';
import { api } from '../api';
import ListBand from '../components/ListBand.vue';
import RemovableChip from '../components/RemovableChip.vue';
import SessionRow from '../components/SessionRow.vue';
import WButton from '../components/WButton.vue';
import WWidget from '../components/WWidget.vue';
import { useDevOps } from '../devops';
import { itemsOf, nowGroups, type NowKey } from '../now';
import { workPath } from '../route';
import { chatsOpen, isQuiet, sessionTree, stillShown, waitsSince, type TreeRow } from '../sessions';
import { act, store } from '../store';
import { listOf } from '../work';

/** `chosen`: the accounts picked in the list above; with none, all show. */
const props = defineProps<{ sessions: Session[]; accounts: Map<string, Account>; chosen: string[] }>();
const emit = defineEmits<{ drop: [id: string]; clear: [] }>();

const live = computed(() => stillShown(props.sessions, store.now));
const filtered = computed(() =>
  live.value.filter((s) => props.chosen.length === 0 || props.chosen.includes(s.accountId)),
);
const groups = computed(() => nowGroups(sessionTree(filtered.value, props.chosen.length ? live.value : undefined)));

// Read only while there is a session to say it of; what goes wrong is said on the DevOps page.
const { data } = useDevOps({ wanted: () => filtered.value.length > 0, older: false });
const items = computed(() => new Map(data.value?.items.map((i) => [i.id, i])));
const waiting = computed(() => new Set(live.value.filter((s) => waitsSince(s) !== null).flatMap((s) => s.workItems)));
/** The items a line names, each with its address in its own list on the DevOps page. */
const workOf = (r: TreeRow) =>
  itemsOf(r, items.value).map((item) => ({
    item,
    href: `#/${workPath(listOf(item, waiting.value.has(item.id), store.now), item.id)}`,
  }));
const showQuiet = computed(() => store.state?.settings.showQuietSessions ?? true);
const folded = ref(new Set<NowKey>());
const error = ref<string | null>(null);
const isFolded = (k: NowKey) => (k === 'quiet' ? !showQuiet.value : folded.value.has(k));
const onScreen = computed(() => groups.value.filter((g) => !isFolded(g.key)).flatMap((g) => g.rows));
/** Whether a line on screen has a stage to say, so the list needs a column for it; and one for opening a chat. */
const stages = computed(() => onScreen.value.some((r) => !r.faded && !isQuiet(r.session) && workOf(r).length === 1));
const opens = computed(() => chatsOpen(onScreen.value, store.state));
async function fold(k: NowKey, on: boolean): Promise<void> {
  if (k === 'quiet') error.value = await act(() => api.settings({ showQuietSessions: !on }));
  else if (on) folded.value.add(k);
  else folded.value.delete(k);
}
</script>

<template>
  <WWidget title="Now" heading-id="now-heading" center-header>
    <template #header>
      <!-- One line for the chosen accounts, there also while none is. Long selections scroll within it. -->
      <div data-session-filters class="-my-1 flex h-9 min-w-32 flex-1 items-center gap-1.5 overflow-x-auto px-1">
        <RemovableChip
          v-for="id in props.chosen"
          :key="id"
          class="shrink-0"
          :label="`Stop showing only the sessions of ${props.accounts.get(id)?.label}`"
          @click="emit('drop', id)"
        >
          {{ props.accounts.get(id)?.label }}
        </RemovableChip>
        <WButton v-if="props.chosen.length" variant="link" @click="emit('clear')">Show all</WButton>
      </div>
    </template>

    <div class="now-list overflow-hidden rounded-b-xl border-t border-divider">
      <p v-if="error" role="alert" class="border-b border-divider px-4 py-2 text-13 font-medium text-attn">
        {{ error }}
      </p>
      <ListBand
        v-for="g in groups"
        :key="g.key"
        :name="g.name"
        :count="g.count"
        :folded="isFolded(g.key)"
        :data-now="g.key"
        @update:folded="fold(g.key, $event)"
      >
        <template v-if="g.key === 'you'" #mark>
          <Hand class="size-4 text-attn-icon" aria-hidden="true" />
        </template>
        <SessionRow
          v-for="r in g.rows"
          :key="`${r.session.provider}:${r.session.id}`"
          :row="r"
          :work="workOf(r)"
          :stages="stages"
          :opens="opens"
          @refused="error = $event"
        />
      </ListBand>
      <p v-if="!groups.length" class="p-4 text-13 text-tertiary">
        {{ props.chosen.length ? 'No sessions for the chosen accounts' : 'No sessions right now' }}
      </p>
    </div>
  </WWidget>
</template>
