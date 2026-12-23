<script setup lang="ts">
// News: what is new in Claude and Codex, from their own changelogs. What Claude picked as worth the user's time comes
// first, then what else is new, or, with "Show everything" or while nothing is picked, every entry; beside them the
// installed versions and a few tips. Amber only marks what the user must do by a date.
import { ExternalLink, Hourglass, RefreshCw } from '@lucide/vue';
import { computed, ref } from 'vue';
import { api, type NewsItem, type NewsVersion, type Provider } from '../api';
import CopyChip from '../components/CopyChip.vue';
import PageHeader from '../components/PageHeader.vue';
import ProviderMark from '../components/ProviderMark.vue';
import SegmentedControl from '../components/SegmentedControl.vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WList from '../components/WList.vue';
import WListItem from '../components/WListItem.vue';
import WTag from '../components/WTag.vue';
import WWidget from '../components/WWidget.vue';
import { byText, checkedText, dayText, olderVersion } from '../format';
import { useNews } from '../news';
import { act, store } from '../store';

const { data, error, since } = useNews();

type Show = 'all' | Provider;
const show = ref<Show>('all');
const shown = <T extends { provider: Provider }>(list: T[] | undefined): T[] =>
  (list ?? []).filter((x) => show.value === 'all' || x.provider === show.value);

const picks = computed(() => shown(data.value?.picks));
const also = computed(() => shown(data.value?.also));
const tips = computed(() => shown(data.value?.tips));
const entries = computed(() => shown(data.value?.entries));
/** Nothing was picked yet, or all of it has aged out: the plain changelog takes its place. */
const unpicked = computed(() => !!data.value && !data.value.picks.length && !data.value.also.length);
/** What the user chose, once they did; until then every entry while the last pick failed, since none has them. */
const wantsAll = ref<boolean | null>(null);
const everything = computed(() => unpicked.value || (wantsAll.value ?? data.value?.pickFailed ?? false));

const checking = computed(() => store.state?.news.checking ?? false);
const checked = computed(() => (checking.value ? 'Checking…' : checkedText(data.value?.checkedAt ?? null, store.now)));
const actionError = ref<string | null>(null);
async function run(action: () => ReturnType<typeof api.checkNews>): Promise<void> {
  actionError.value = await act(action);
}

/** What went wrong, if anything: nothing here needs the user, so it is plain grey text. */
const problem = computed(() => actionError.value ?? error.value ?? data.value?.problem ?? null);
const none = computed(() => {
  if (!data.value) return error.value ? 'News could not be read.' : 'Reading the news…';
  if (checking.value && unpicked.value) return 'Reading the changelogs…';
  if (unpicked.value && problem.value) return problem.value;
  if (data.value.checkedAt === null) return 'Warden reads the changelogs once a day.';
  return show.value === 'all'
    ? 'Nothing for you to do or try right now.'
    : `Nothing about ${NAME[show.value]} right now.`;
});

const NAME: Record<Provider, string> = { claude: 'Claude', codex: 'Codex' };
const CLI: Record<Provider, { name: string; update: string }> = {
  claude: { name: 'Claude Code', update: 'claude update' },
  codex: { name: 'Codex CLI', update: 'codex update' },
};
/** Added since News was last opened: everything, the first time. */
const fresh = (item: NewsItem) => since.value === null || item.addedAt > since.value;
const outdated = (v: NewsVersion) => !!v.newest && !!v.installed && olderVersion(v.installed, v.newest);

/** Only the desktop app opens a changelog in the browser. */
const canOpen = computed(() => !!store.state?.desktop);
</script>

<template>
  <div class="flex flex-col">
    <PageHeader>
      <h1 class="text-20 font-semibold">News</h1>
      <div class="flex min-w-0 items-center gap-3">
        <WButton
          variant="quiet"
          size="sm"
          on="panel"
          :icon="RefreshCw"
          :busy="checking"
          :aria-label="checking ? undefined : `${checked}. Check now`"
          data-news-check
          @click="!checking && run(api.checkNews)"
          >{{ checked }}</WButton
        >
        <!-- One pixel out each way, so the header stays as high as on the other pages. -->
        <SegmentedControl
          v-model="show"
          label="Show news about"
          class="-my-px"
          :options="[
            { value: 'all', label: 'All' },
            { value: 'claude', label: 'Claude' },
            { value: 'codex', label: 'Codex' },
          ]"
        />
      </div>
    </PageHeader>

    <div class="flex flex-wrap items-start gap-4">
      <div class="flex min-w-0 grow-999 basis-120 flex-col gap-4">
        <WWidget title="Worth your time" heading-id="picks-heading">
          <WList v-if="picks.length" bare>
            <WListItem v-for="p in picks" :key="p.entry + p.title" plain class="flex items-start gap-3 px-4 py-3.5">
              <span class="inline-flex size-5.5 shrink-0 items-center justify-center">
                <ProviderMark :provider="p.provider" size="md" :label="NAME[p.provider]" />
              </span>
              <div class="flex min-w-0 flex-1 flex-col items-start gap-1">
                <div class="flex max-w-full flex-wrap items-center gap-x-2 gap-y-1">
                  <h3 class="max-w-full text-14 font-semibold wrap-anywhere">{{ p.title }}</h3>
                  <span v-if="p.by" class="flex items-center gap-1 text-12 font-medium text-attn" data-news-by>
                    <Hourglass aria-hidden="true" class="size-3.5 shrink-0 text-attn-icon" />{{
                      byText(p.by, store.now)
                    }}
                  </span>
                  <WTag v-if="fresh(p)">New</WTag>
                </div>
                <p v-if="p.text" class="max-w-full text-13 wrap-break-word text-secondary">{{ p.text }}</p>
                <CopyChip v-if="p.command" :text="p.command" class="mt-1" />
              </div>
              <div class="-my-1.5 flex min-h-8 shrink-0 items-center gap-1">
                <span class="text-12 text-tertiary tabular-nums">{{ dayText(p.at, store.now) }}</span>
                <WIconButton
                  v-if="canOpen"
                  :label="`Read more about: ${p.title}`"
                  :icon="ExternalLink"
                  size="sm"
                  @click="run(() => api.openNews(p.entry))"
                />
              </div>
            </WListItem>
          </WList>
          <template v-if="!picks.length" #body>
            <p role="status" class="text-13 text-tertiary" data-news-none>{{ none }}</p>
          </template>
          <template v-if="problem && problem !== none" #footer>
            <p role="status" class="text-12 text-tertiary" data-news-problem>{{ problem }}</p>
          </template>
        </WWidget>

        <WWidget
          v-if="also.length || entries.length"
          :title="everything ? 'Everything' : 'Also new'"
          heading-id="also-heading"
        >
          <WList v-if="everything" bare>
            <WListItem v-for="e in entries" :key="e.id" plain class="flex items-center gap-3 px-4 py-1.5">
              <span class="inline-flex size-5.5 shrink-0 items-center justify-center">
                <ProviderMark :provider="e.provider" size="sm" :label="NAME[e.provider]" />
              </span>
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="text-13 wrap-break-word">{{ e.title }}</span>
                <span v-if="e.summary" class="text-12 wrap-break-word text-tertiary">{{ e.summary }}</span>
              </span>
              <span class="flex min-h-8 shrink-0 items-center gap-1">
                <span class="text-12 text-tertiary tabular-nums">{{ dayText(e.at, store.now) }}</span>
                <WIconButton
                  v-if="canOpen"
                  :label="`Read more about: ${e.title}`"
                  :icon="ExternalLink"
                  size="sm"
                  @click="run(() => api.openNews(e.id))"
                />
              </span>
            </WListItem>
          </WList>
          <WList v-else-if="also.length" bare>
            <WListItem v-for="p in also" :key="p.entry + p.title" plain class="flex items-center gap-3 px-4 py-1">
              <span class="inline-flex size-5.5 shrink-0 items-center justify-center">
                <ProviderMark :provider="p.provider" size="sm" :label="NAME[p.provider]" />
              </span>
              <span class="flex min-w-0 flex-1 items-center gap-2">
                <span class="min-w-0 text-13 wrap-break-word">{{ p.title }}</span>
                <WTag v-if="fresh(p)">New</WTag>
              </span>
              <span class="flex min-h-8 shrink-0 items-center gap-1">
                <span class="text-12 text-tertiary tabular-nums">{{ dayText(p.at, store.now) }}</span>
                <WIconButton
                  v-if="canOpen"
                  :label="`Read more about: ${p.title}`"
                  :icon="ExternalLink"
                  size="sm"
                  @click="run(() => api.openNews(p.entry))"
                />
              </span>
            </WListItem>
          </WList>
          <p v-else class="px-4 pb-3 text-13 text-tertiary" data-news-no-more>
            {{ show === 'all' ? 'Nothing else right now.' : `Nothing else about ${NAME[show]} right now.` }}
          </p>
          <!-- Its own row rather than the footer slot: the small button keeps the row as low as the list's. -->
          <div v-if="!unpicked" class="flex items-center justify-between gap-3 border-t border-divider py-2 pr-2 pl-4">
            <span class="text-12 text-tertiary">{{
              everything ? 'Every changelog entry of the last 30 days' : "Left out: API, admin and other apps' news"
            }}</span>
            <WButton variant="quiet" size="sm" on="panel" data-news-everything @click="wantsAll = !everything">{{
              everything ? 'Show the picks only' : 'Show everything'
            }}</WButton>
          </div>
        </WWidget>
      </div>

      <div v-if="data" class="flex min-w-0 grow basis-84 flex-col gap-4">
        <WWidget v-if="data.versions.length" title="Your versions" heading-id="versions-heading">
          <WList bare>
            <WListItem
              v-for="v in data.versions"
              :key="v.provider"
              plain
              class="flex items-center gap-3 px-4 py-2.5"
              :data-version="v.provider"
            >
              <span class="inline-flex size-5.5 shrink-0 items-center justify-center">
                <ProviderMark :provider="v.provider" size="md" />
              </span>
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="text-13 font-semibold">{{ CLI[v.provider].name }}</span>
                <span class="text-12 text-secondary tabular-nums">
                  {{ v.installed ?? 'Version not known' }}{{ v.lastRun ? ' at its last run' : ''
                  }}<template v-if="outdated(v)"
                    ><span aria-hidden="true"> → </span><span class="sr-only">, newest </span>{{ v.newest }}</template
                  ><template v-else-if="v.newest">{{
                    v.installed ? ', up to date' : `, the newest is ${v.newest}`
                  }}</template>
                </span>
              </span>
              <CopyChip v-if="outdated(v)" :text="CLI[v.provider].update" class="shrink-0" />
            </WListItem>
          </WList>
        </WWidget>

        <WWidget v-if="tips.length" title="Tips" heading-id="tips-heading">
          <WList bare>
            <WListItem
              v-for="t in tips"
              :key="t.entry + t.title"
              plain
              class="flex flex-col items-start gap-0.5 px-4 py-2.5"
            >
              <span class="flex max-w-full items-center gap-2">
                <!-- A tip that is the command itself is what a click copies. -->
                <CopyChip v-if="t.command === t.title" :text="t.title" />
                <span v-else class="text-13 font-semibold wrap-break-word">{{ t.title }}</span>
                <WTag v-if="fresh(t)">New</WTag>
              </span>
              <span v-if="t.text" class="max-w-full text-12 wrap-break-word text-secondary">{{ t.text }}</span>
              <CopyChip v-if="t.command && t.command !== t.title" :text="t.command" class="mt-1" />
            </WListItem>
          </WList>
        </WWidget>
      </div>
    </div>
  </div>
</template>
