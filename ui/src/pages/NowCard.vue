<script setup lang="ts">
// Now, on the Overview: the sessions in one list, what needs the user first, then what works, what is idle, and, folded
// away (remembered), what has ended or is not known. Each line says the session's name and project, what it does, on
// which account and for how long. A session started by another sits under it, in the same group.
import { Hand, MessageSquare } from '@lucide/vue';
import { computed, ref } from 'vue';
import type { Account, Session } from '../api';
import { api } from '../api';
import AccountIcon from '../components/AccountIcon.vue';
import ListBand from '../components/ListBand.vue';
import RemovableChip from '../components/RemovableChip.vue';
import SessionTreeLines from '../components/SessionTreeLines.vue';
import StateIcon from '../components/StateIcon.vue';
import SubagentsBadge from '../components/SubagentsBadge.vue';
import WButton from '../components/WButton.vue';
import WTooltip from '../components/WTooltip.vue';
import WWidget from '../components/WWidget.vue';
import { nowGroups, type NowKey } from '../now';
import {
  STATE_LABEL,
  isQuiet,
  runningFor,
  sessionName,
  sessionTree,
  shownState,
  subagentsLabel,
  type TreeRow,
} from '../sessions';
import { act, store } from '../store';

/** `chosen`: the accounts picked in the list above; with none, all show. */
const props = defineProps<{ sessions: Session[]; accounts: Map<string, Account>; chosen: string[] }>();
const emit = defineEmits<{ drop: [id: string]; clear: [] }>();

const DONE_SHOWN_MS = 10 * 60_000;
/** Sessions still shown: an ended one for its last 10 minutes, as long as the core keeps it (and its children's links). */
const live = computed(() => props.sessions.filter((s) => s.endedAt === null || store.now - s.endedAt < DONE_SHOWN_MS));
const filtered = computed(() =>
  live.value.filter((s) => props.chosen.length === 0 || props.chosen.includes(s.accountId)),
);
const groups = computed(() => nowGroups(sessionTree(filtered.value, props.chosen.length ? live.value : undefined)));

const showQuiet = computed(() => store.state?.settings.showQuietSessions ?? true);
const folded = ref(new Set<NowKey>());
const error = ref<string | null>(null);
const isFolded = (k: NowKey) => (k === 'quiet' ? !showQuiet.value : folded.value.has(k));
async function fold(k: NowKey, on: boolean): Promise<void> {
  if (k === 'quiet') error.value = await act(() => api.settings({ showQuietSessions: !on }));
  else if (on) folded.value.add(k);
  else folded.value.delete(k);
}

/** Drawn faded: a parent shown only for the sessions under it, or a session that has ended or is not known. */
const dim = (r: TreeRow) => r.faded || isQuiet(r.session);
const tone = (r: TreeRow) =>
  dim(r) ? 'text-tertiary' : r.session.state === 'waiting' ? 'font-medium text-text' : 'text-secondary';
const label = (r: TreeRow) => props.accounts.get(r.session.accountId)?.label ?? '';
const signedIn = (r: TreeRow) => `Signed in as ${r.session.signedInAs}`;
/** The whole of a line whose texts the columns may cut short, for its tooltip. */
const whole = (r: TreeRow) =>
  [
    sessionName(r.session),
    r.session.project && `In ${r.session.project}`,
    r.session.doing,
    r.session.signedInAs ? signedIn(r) : `On ${label(r)}`,
    `ID ${r.session.id.slice(-8)}`,
  ]
    .filter(Boolean)
    .join('\n');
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
        <li
          v-for="r in g.rows"
          :key="`${r.session.provider}:${r.session.id}`"
          :class="[
            'group relative grid min-h-11 grid-cols-now items-center gap-x-4 px-4 text-13',
            dim(r) && 'icons-faded',
          ]"
          :data-now-row="r.session.id"
        >
          <span class="flex min-w-0 items-center self-stretch">
            <SessionTreeLines :depth="r.depth" :rails="r.rails" :last="r.last" />
            <span class="flex min-w-0 items-center gap-2.5">
              <MessageSquare v-if="r.depth === 0" class="size-4 shrink-0 text-icon" aria-hidden="true" />
              <WTooltip :text="whole(r)" as-child>
                <button
                  type="button"
                  :class="[
                    '-my-1 block min-w-6 shrink cursor-default truncate rounded-sm py-1 text-left font-medium focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator',
                    dim(r) && 'text-tertiary',
                  ]"
                  data-session-name
                >
                  {{ sessionName(r.session)
                  }}<span v-if="r.parent" class="sr-only">. Started by {{ sessionName(r.parent) }}</span
                  ><span v-if="r.faded" class="sr-only">. Shown only for the sessions under it</span>
                </button>
              </WTooltip>
              <span v-if="r.session.project && r.depth === 0" class="now-project truncate text-tertiary">{{
                r.session.project
              }}</span>
            </span>
          </span>

          <span class="now-doing flex min-w-0 items-center gap-2">
            <!-- The state stands before what is done, so a glance down the column says it all. -->
            <span
              role="img"
              :aria-label="STATE_LABEL[shownState(r.session)]"
              :title="STATE_LABEL[shownState(r.session)]"
              class="inline-flex shrink-0"
              ><StateIcon :state="shownState(r.session)"
            /></span>
            <span :class="['truncate', tone(r)]" data-doing>{{ r.session.doing }}</span>
            <SubagentsBadge
              v-if="r.session.subagents.length"
              class="relative shrink-0"
              :label="subagentsLabel(r.session)"
              :count="r.session.subagents.length"
            />
          </span>

          <span class="flex min-w-0 items-center gap-2 text-secondary">
            <AccountIcon :account="r.session" />
            <span
              :class="['now-account truncate', r.session.signedInAs && !dim(r) && 'font-medium text-attn']"
              :title="r.session.signedInAs ? signedIn(r) : undefined"
              >{{ r.session.signedInAs ? signedIn(r) : label(r) }}</span
            >
          </span>

          <span class="text-right whitespace-nowrap text-tertiary tabular-nums" title="Running for">{{
            runningFor(r.session, store.now)
          }}</span>
        </li>
      </ListBand>
      <p v-if="!groups.length" class="p-4 text-13 text-tertiary">
        {{ props.chosen.length ? 'No sessions for the chosen accounts' : 'No sessions right now' }}
      </p>
    </div>
  </WWidget>
</template>
