<script setup lang="ts">
// The full-height sidebar: Warden, Overview, DevOps (while it is connected), Memory and News (with how many items are
// new), the accounts in use with
// their weekly bars (and Add account beside their heading), a newer Warden's download or "Install and restart", and
// Settings and the theme button at the bottom. In the desktop app the row around Warden's name moves the window.
// Collapsed (sidebar.ts), it keeps each icon and each account's mark exactly where it was, with a small weekly bar
// under the mark and a dot while the account works; names move to the shared tooltip on the right.
// In a window too short for all of it, the sidebar scrolls on its own (`relative`, so nothing positioned inside reaches
// past it).
import { CircleAlert, LayoutDashboard, MemoryStick, Moon, Newspaper, Plus, Settings, Sun } from '@lucide/vue';
import { computed, ref, watch } from 'vue';
import AccountIcon from '../components/AccountIcon.vue';
import DevOpsIcon from '../components/DevOpsIcon.vue';
import NavItem from '../components/NavItem.vue';
import StateIcon from '../components/StateIcon.vue';
import UsageBar from '../components/UsageBar.vue';
import WIconButton from '../components/WIconButton.vue';
import WTag from '../components/WTag.vue';
import WTooltip from '../components/WTooltip.vue';
import { desktop } from '../desktop';
import { limitView, loginIdle } from '../format';
import { openAddAccount, openSettings, route } from '../route';
import { store, usedAccounts } from '../store';
import { useThemeSwitch } from '../theme';
import { accountTip } from '../tips';
import { needYou } from '../work';
import { collapsed } from './sidebar';
import UpdateItem from './UpdateItem.vue';
// Warden's own mark, the gate: the app icon's own source, so the two never differ.
import mark from '../../../crates/warden-desktop/icons/warden.svg';

const accounts = computed(() =>
  usedAccounts(store.state).map((a) => {
    const week = a.usage?.weekly ? limitView(a.usage.weekly, store.now) : null;
    const busy = (store.state?.sessions ?? []).some(
      (s) => s.accountId === a.id && !s.signedInAs && s.state === 'working' && s.source === 'hook',
    );
    const aria = week ? `Week ${week.percent}% used` : 'Weekly limit not read yet';
    return { account: a, week, busy, aria, level: loginIdle(a) ? ('idle' as const) : (week?.level ?? 'low') };
  }),
);

/** The collapsed week bar's colour. */
const LEVEL = { low: 'bg-bar-low', mid: 'bg-bar-mid', high: 'bg-bar-high', idle: 'bg-bar-idle' } as const;

/** The items picked since News was last opened. */
const unseen = computed(() => store.state?.news.unseen ?? 0);
/** The work items with a chat that waits for the user, as far as the DevOps page has read them. */
const needs = computed(() => needYou(store.state?.sessions ?? []));

const { activeTheme, switchTheme } = useThemeSwitch();
const themeButtons = {
  light: { icon: Sun, label: 'Switch to dark theme' },
  dark: { icon: Moon, label: 'Switch to light theme' },
};
const themeButton = computed(() => themeButtons[activeTheme.value]);
const themeError = ref<string | null>(null);
let savingTheme = false;

watch([() => store.state?.settings.theme, () => store.connected], ([theme, connected], [previousTheme]) => {
  if (theme !== previousTheme || connected) themeError.value = null;
});

async function toggleTheme(): Promise<void> {
  if (savingTheme) return;
  savingTheme = true;
  themeError.value = await switchTheme();
  savingTheme = false;
}
</script>

<template>
  <aside
    id="sidebar"
    :class="[
      'sidebar-glide absolute inset-y-0 left-0 flex flex-col overflow-x-hidden overflow-y-auto px-3 pb-3',
      collapsed ? 'w-sidebar-collapsed' : 'w-sidebar',
    ]"
    :data-collapsed="collapsed || undefined"
  >
    <div
      class="flex h-12 shrink-0 items-center gap-3 px-2"
      :data-tauri-drag-region="desktop.inApp ? 'deep' : undefined"
    >
      <img :src="mark" alt="" class="size-5 shrink-0" />
      <span :class="['sidebar-label text-14 font-semibold', collapsed && 'opacity-0']">Warden</span>
    </div>

    <nav aria-label="Main" class="flex flex-col gap-0.5 pt-2">
      <NavItem
        href="#/overview"
        :icon="LayoutDashboard"
        :current="route.page.value === 'overview'"
        :collapsed="collapsed"
        tip="Overview"
        >Overview</NavItem
      >
      <div v-if="store.state?.devops" class="relative">
        <NavItem
          href="#/devops"
          :icon="DevOpsIcon"
          :current="route.page.value === 'devops'"
          :collapsed="collapsed"
          :tip="needs ? `DevOps, ${needs === 1 ? '1 item needs' : `${needs} items need`} you` : 'DevOps'"
        >
          DevOps
          <WTag v-if="needs" look="attn" class="ml-auto tabular-nums" data-devops-count
            >{{ needs }}<span class="sr-only">{{ needs === 1 ? ' item needs you' : ' items need you' }}</span></WTag
          >
        </NavItem>
        <span
          v-if="needs && collapsed"
          aria-hidden="true"
          class="pointer-events-none absolute top-1 left-5 inline-flex h-4 min-w-4 animate-appear items-center justify-center rounded-full bg-attn px-1 text-10 font-semibold text-on-swatch tabular-nums"
          data-devops-badge
          >{{ needs }}</span
        >
      </div>
      <NavItem
        href="#/memory"
        :icon="MemoryStick"
        :current="route.page.value === 'memory'"
        :collapsed="collapsed"
        tip="Memory"
        >Memory</NavItem
      >
      <div class="relative">
        <NavItem
          href="#/news"
          :icon="Newspaper"
          :current="route.page.value === 'news'"
          :collapsed="collapsed"
          :tip="unseen ? `News, ${unseen} new` : 'News'"
        >
          News
          <WTag v-if="unseen" class="ml-auto tabular-nums" data-news-count
            >{{ unseen }}<span class="sr-only"> new</span></WTag
          >
        </NavItem>
        <span
          v-if="unseen && collapsed"
          aria-hidden="true"
          class="pointer-events-none absolute top-1 left-5 inline-flex h-4 min-w-4 animate-appear items-center justify-center rounded-full bg-primary px-1 text-10 font-semibold text-on-primary tabular-nums"
          data-news-badge
          >{{ unseen }}</span
        >
      </div>
    </nav>

    <div class="relative mt-4 flex h-7 shrink-0 items-center justify-between gap-2 pl-2">
      <h2 :class="['sidebar-label text-12 font-medium whitespace-nowrap text-tertiary', collapsed && 'opacity-0']">
        Accounts
      </h2>
      <WIconButton
        v-if="!collapsed"
        label="Add account"
        tip="Add account"
        :icon="Plus"
        size="xs"
        class="mr-1.5"
        @click="openAddAccount"
      />
      <span v-else aria-hidden="true" class="absolute inset-x-2 top-1/2 h-px animate-appear bg-divider-strong"></span>
    </div>
    <ul class="flex flex-col gap-0.5">
      <li v-for="{ account, week, busy, aria, level } in accounts" :key="account.id">
        <WTooltip
          v-if="collapsed"
          :text="`${account.label}, ${aria}${busy ? ', working' : ''}`"
          :card="() => accountTip(account, week, level === 'idle', busy)"
          side="right"
          as-child
        >
          <button
            type="button"
            :aria-label="`${account.label}, ${aria}${busy ? ', working' : ''}`"
            class="relative flex size-9 cursor-default items-center justify-center rounded-lg hov:bg-chip-off focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-indicator"
            data-collapsed-account
          >
            <AccountIcon :account="account" />
            <span
              v-if="busy"
              class="absolute top-1 right-1 size-2 animate-appear rounded-full border border-win bg-act-working"
              data-busy-dot
            ></span>
            <span class="absolute inset-x-2 bottom-0.5 h-0.75 animate-appear overflow-hidden rounded-full bg-track-win">
              <span
                :class="['block h-full rounded-full', LEVEL[level]]"
                :style="{ width: `${week?.percent ?? 0}%` }"
              ></span>
            </span>
          </button>
        </WTooltip>
        <div v-else class="flex h-9 items-center gap-3 px-2 text-14 text-text">
          <AccountIcon :account="account" />
          <span class="min-w-0 flex-auto truncate">{{ account.label }}</span>
          <span v-if="busy" role="img" aria-label="Working" title="Working" class="inline-flex animate-appear">
            <StateIcon state="working" size="sm" />
          </span>
          <span role="img" :aria-label="aria" :title="aria" class="shrink-0 animate-appear">
            <UsageBar :percent="week?.percent ?? 0" :level="level" track="win" />
          </span>
        </div>
      </li>
    </ul>

    <div class="mt-auto flex flex-col gap-0.5 pt-4">
      <UpdateItem :collapsed="collapsed" />
      <template v-if="themeError">
        <WTooltip v-if="collapsed" :text="themeError" side="right" as-child>
          <span role="alert" class="flex size-9 items-center justify-center">
            <CircleAlert class="size-4.5 text-attn-icon" aria-hidden="true" /><span class="sr-only">{{
              themeError
            }}</span>
          </span>
        </WTooltip>
        <p v-else role="alert" class="mb-2 px-2 text-13 font-medium text-attn">{{ themeError }}</p>
      </template>
      <!-- Settings keeps its place; the theme button is beside it, or above it while collapsed. -->
      <div :class="['flex gap-0.5', collapsed ? 'flex-col-reverse' : 'items-center']">
        <NavItem :icon="Settings" :collapsed="collapsed" tip="Settings" @click="openSettings()">Settings</NavItem>
        <WIconButton
          :label="themeButton.label"
          :tip="themeButton.label"
          :side="collapsed ? 'right' : 'top'"
          :icon="themeButton.icon"
          size="nav"
          @click="toggleTheme"
        />
      </div>
    </div>
  </aside>
</template>
