<script setup lang="ts">
// The thin top strip. It starts with the button that collapses the sidebar (Ctrl+B). The status bar names the account
// that gets the work now and why ("Work goes to Claude 2: its week resets in 15 h"), or, in amber, a limit reset to use
// first. On hover and focus: Warden's order of the accounts and what main keeps for the user (and the item itself where
// a narrow window cuts it). Then "Ctrl+K", which opens the palette that finds anything (CommandPalette.vue), and "Usage
// read N min ago", which reads usage again on click. In the desktop app the strip also moves the window (there is no classic title bar) and ends with the window's own controls, Close in red on
// hover.
import { CloudOff, Copy, Hourglass, Minus, PanelLeft, RefreshCw, Search, Square, X } from '@lucide/vue';
import { computed, useTemplateRef } from 'vue';
import AccountIcon from '../components/AccountIcon.vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WTooltip from '../components/WTooltip.vue';
import { closeWindow, desktop, minimize, toggleMaximize } from '../desktop';
import { ago, workGoesTo } from '../format';
import { refreshUsage, store } from '../store';
import { inFull, workTip } from '../tips';
import { commandsOpen } from './commands';
import { collapsed, toggleSidebar } from './sidebar';

const read = computed(() => {
  const at = store.state?.lastRead;
  return at ? `Usage read ${ago(at, store.now)}` : 'Read usage now';
});

const work = computed(() => (store.state ? workGoesTo(store.state, store.now) : null));
/** Its tooltip repeats the item only where the strip cuts it short. */
const said = useTemplateRef<HTMLElement>('said');
const workCard = () => store.state && workTip(store.state, store.now, inFull(said.value));

const caption =
  'inline-flex w-11.5 cursor-default items-center justify-center text-secondary focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator';
const control = `${caption} hov:bg-chip-off press:bg-press`;
// Close turns Windows red with a white X on hover, a darker red when pressed, as in any Windows program.
const closeControl = 'hov:bg-close-hover hov:text-on-close press:bg-close-press press:text-on-close';
</script>

<template>
  <header
    class="top-strip flex h-12 shrink-0 items-center gap-2 pl-4"
    :data-tauri-drag-region="desktop.inApp ? 'deep' : undefined"
  >
    <WIconButton
      size="sm"
      :icon="PanelLeft"
      :label="collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'"
      :tip="collapsed ? 'Expand the sidebar' : 'Collapse the sidebar'"
      keys="Ctrl+B"
      :aria-expanded="!collapsed"
      aria-controls="sidebar"
      aria-keyshortcuts="Control+B"
      data-sidebar-toggle
      @click="toggleSidebar"
    />
    <div role="status" class="flex min-w-0 flex-auto items-center gap-1.5 text-13 text-secondary">
      <template v-if="!store.connected">
        <CloudOff class="size-3.5 text-attn-icon" aria-hidden="true" />
        <span class="text-attn">Warden is not reachable. Showing the last state it sent.</span>
      </template>
      <WTooltip
        v-else-if="work"
        :text="work.tooltip"
        :card="workCard"
        :class="['inline-flex min-w-0 items-center gap-1.5 px-1', work.attn ? 'text-attn' : '']"
        data-work
      >
        <Hourglass v-if="work.attn" class="size-3.5 shrink-0 text-attn-icon" aria-hidden="true" />
        <span class="shrink-0 whitespace-nowrap">{{ `${work.lead} ` }}</span>
        <AccountIcon :account="work.account" />
        <!-- One flex item, so the text after the name stays with it when read out. -->
        <span ref="said" class="min-w-0 truncate"
          ><span :class="['font-medium', work.attn ? '' : 'text-text']">{{ work.account.label }}</span
          >{{ work.rest }}</span
        >
        <span class="sr-only">. {{ work.order }}</span>
      </WTooltip>
    </div>
    <span v-if="store.state?.hooksOff" class="text-12 text-secondary">Hooks are off for this run</span>
    <WTooltip text="Find a work item, a chat, a page or an action" short="Find or do anything" keys="Ctrl+K" as-child>
      <WButton
        variant="quiet"
        size="sm"
        :icon="Search"
        aria-label="Ctrl+K, find or do anything"
        aria-keyshortcuts="Control+K"
        aria-haspopup="dialog"
        data-commands
        @click="commandsOpen = true"
        ><span class="strip-key">Ctrl+K</span></WButton
      >
    </WTooltip>
    <WButton
      variant="quiet"
      size="sm"
      :icon="RefreshCw"
      :busy="store.refreshing"
      :aria-label="`${read}. Read it again`"
      class="mr-1"
      @click="refreshUsage"
    >
      {{ store.refreshing ? 'Reading usage' : read }}
    </WButton>
    <div v-if="desktop.inApp" class="flex shrink-0 self-stretch">
      <button type="button" aria-label="Minimize" title="Minimize" :class="control" @click="minimize">
        <Minus class="size-4" :stroke-width="1.6" aria-hidden="true" />
      </button>
      <button
        type="button"
        :aria-label="desktop.maximized ? 'Restore' : 'Maximize'"
        :title="desktop.maximized ? 'Restore' : 'Maximize'"
        :class="control"
        @click="toggleMaximize"
      >
        <Copy v-if="desktop.maximized" class="size-3.5 -scale-x-100" :stroke-width="1.8" aria-hidden="true" />
        <Square v-else class="size-3.5" :stroke-width="1.8" aria-hidden="true" />
      </button>
      <button type="button" aria-label="Close" title="Close" :class="[caption, closeControl]" @click="closeWindow">
        <X class="size-4" :stroke-width="1.6" aria-hidden="true" />
      </button>
    </div>
  </header>
</template>
