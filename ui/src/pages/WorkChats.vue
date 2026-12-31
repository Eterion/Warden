<script setup lang="ts">
// The chats for the open work item, a line each, with those they started under them. What waits for the user comes first,
// on amber, with its button in words; then what works. With more than a few, those nothing goes on in fold under one line.
import { ChevronRight, ExternalLink } from '@lucide/vue';
import { computed, ref, useTemplateRef } from 'vue';
import { api, type Session } from '../api';
import AccountIcon from '../components/AccountIcon.vue';
import StateIcon from '../components/StateIcon.vue';
import SubagentsBadge from '../components/SubagentsBadge.vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WTooltip from '../components/WTooltip.vue';
import { nowGroups } from '../now';
import {
  chatsOpen,
  isQuiet,
  runningFor,
  sessionName,
  sessionTree,
  shownState,
  STATE_LABEL,
  waitingFor,
  type TreeRow,
} from '../sessions';
import { accountLabel, act, store } from '../store';
import { chatTip, inFull } from '../tips';
import { chatsText } from '../work';

const props = defineProps<{ chats: Session[] }>();
/** `refused`: why a chat could not be opened. */
const emit = defineEmits<{ refused: [why: string | null] }>();

const FEW = 3;
const list = useTemplateRef<HTMLElement>('list');
const all = ref(false);
const groups = computed(() => nowGroups(sessionTree(props.chats)));
/** What folds: whole trees of chats nothing goes on in. */
const quiet = computed(() =>
  props.chats.length > FEW ? groups.value.filter((g) => g.key === 'idle' || g.key === 'quiet') : [],
);
function line(row: TreeRow) {
  const s = row.session;
  const waits = waitingFor(s, store.now);
  const signedIn = s.signedInAs ? `Signed in as ${s.signedInAs}` : null;
  return {
    ...row,
    s,
    waits: shownState(s) === 'waiting',
    dim: isQuiet(s),
    account: signedIn ?? accountLabel(store.state, s.accountId),
    signedIn,
    time:
      waits === null
        ? { label: 'Running for', value: runningFor(s, store.now) }
        : { label: 'Waits for you for', value: waits },
  };
}
type Row = ReturnType<typeof line>;
const folded = computed(() => quiet.value.flatMap((g) => g.rows));
/** The lines as they stand, the fold's own among them: what it holds comes under it. */
const rows = computed(() => {
  const busy = groups.value.filter((g) => !quiet.value.includes(g)).flatMap((g) => g.rows);
  return [...busy.map(line), ...(folded.value.length ? [null] : []), ...(all.value ? folded.value.map(line) : [])];
});
const shown = computed(() => rows.value.filter((r) => r !== null));

const opens = computed(() => chatsOpen(shown.value, store.state));
/** The column of the button is as wide as its words once one waits, where the other lines have the room. */
const words = computed(() => shown.value.some((r) => r.waits && r.s.inApp));

/** All of a line, for screen readers. */
const whole = (r: Row) =>
  [
    sessionName(r.s),
    r.s.project && `In ${r.s.project}`,
    r.s.doing,
    r.signedIn ?? `On ${r.account}`,
    `${r.time.label} ${r.time.value}`,
    `ID ${r.s.id.slice(-8)}`,
  ]
    .filter(Boolean)
    .join('\n');
/** What the line's time counts, and the account where there is room for its mark alone: the line has the rest. */
const card = (r: Row) =>
  chatTip(
    r.s,
    [],
    { label: r.account, signedIn: r.signedIn },
    {
      name: true,
      item: true,
      doing: true,
      account: inFull(list.value?.querySelector(`[data-item-chat="${CSS.escape(r.s.id)}"] [data-account]`)),
    },
    r.time,
  );

async function open(id: string): Promise<void> {
  emit('refused', await act(() => api.openSession(id)));
}
</script>

<template>
  <ul ref="list" class="-mx-2.5 flex flex-col gap-0.5">
    <template v-for="r in rows" :key="r ? `${r.s.provider}:${r.s.id}` : 'fold'">
      <li
        v-if="r"
        :class="[
          'flex min-h-10 items-center gap-2.5 rounded-lg px-2.5 py-1',
          r.waits && 'bg-attn-soft',
          r.dim && 'icons-faded text-tertiary',
        ]"
        :data-item-chat="r.s.id"
      >
        <span v-for="d in r.depth" :key="d" aria-hidden="true" class="w-4 shrink-0"></span>
        <span
          role="img"
          :aria-label="STATE_LABEL[shownState(r.s)]"
          :title="STATE_LABEL[shownState(r.s)]"
          class="inline-flex shrink-0"
          ><StateIcon :state="shownState(r.s)"
        /></span>
        <span class="flex min-w-0 flex-auto flex-wrap items-baseline gap-x-2">
          <WTooltip :text="whole(r)" :card="() => card(r)" as-child>
            <button
              type="button"
              :class="[
                '-my-1 min-w-6 cursor-default rounded-sm py-1 text-left wrap-anywhere focus-visible:outline-2 focus-visible:outline-indicator',
                r.depth ? !r.dim && 'text-secondary' : 'font-semibold',
              ]"
            >
              {{ sessionName(r.s)
              }}<span v-if="r.parent" class="sr-only">. Started by {{ sessionName(r.parent) }}</span>
            </button>
          </WTooltip>
          <span :class="r.waits ? 'font-medium text-attn' : 'text-tertiary'" data-doing>{{ r.s.doing }}</span>
        </span>
        <SubagentsBadge v-if="r.s.subagents.length" class="shrink-0" :session="r.s" />
        <span :class="['flex shrink-0 items-center gap-2', !r.dim && 'text-secondary']">
          <AccountIcon :account="r.s" />
          <span
            :class="['work-chat-account truncate', r.signedIn && !r.dim && 'font-medium text-attn']"
            :title="r.signedIn ?? undefined"
            data-account
            >{{ r.account }}</span
          >
        </span>
        <span
          :class="[
            'w-14 shrink-0 text-right whitespace-nowrap tabular-nums',
            r.waits ? 'font-medium' : 'text-tertiary',
          ]"
          data-how-long
          ><span class="sr-only">{{ `${r.time.label} ` }}</span
          >{{ r.time.value }}</span
        >
        <span
          v-if="opens"
          :class="['flex shrink-0 justify-end', r.waits && r.s.inApp ? 'w-26' : words ? 'work-chat-open' : 'w-7']"
        >
          <WButton
            v-if="r.waits && r.s.inApp"
            size="sm"
            :icon="ExternalLink"
            :aria-label="`Open chat ${sessionName(r.s)}`"
            data-open-chat
            @click="open(r.s.id)"
            >Open chat</WButton
          >
          <WIconButton
            v-else-if="r.s.inApp"
            size="row"
            :icon="ExternalLink"
            :label="`Open chat ${sessionName(r.s)}`"
            tip="Open chat"
            data-open-chat
            @click="open(r.s.id)"
          />
        </span>
      </li>
      <li v-else>
        <button
          type="button"
          :aria-expanded="all"
          class="flex min-h-8 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-left text-tertiary hov:bg-row-hover hov:text-text press:bg-row-press press:text-text focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
          data-quiet-chats
          @click="all = !all"
        >
          <ChevronRight :class="['size-4 shrink-0 text-icon', all && 'rotate-90']" aria-hidden="true" />
          {{ chatsText(folded.map((r) => r.session)) }}
        </button>
      </li>
    </template>
  </ul>
</template>
