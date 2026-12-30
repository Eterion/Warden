<script setup lang="ts">
// The shell: a full-height sidebar, and beside it the top strip over the page (the Overview, DevOps, Memory or News; route.ts),
// all on one canvas. The page runs to the window's right and bottom edges and scrolls on
// its own. Settings and first-run setup open as modals on top, and Ctrl+K over any page.
// The sidebar collapses to its icons (shell/sidebar.ts). Its place in the layout changes at once, so the page is laid
// out once, at its new width, and slides from where it was while the sidebar's own width glides over the same time.
// The shell is exactly the window's height and never wraps, and the sidebar and the panel each scroll what does not
// fit, so the page itself never scrolls. The panel is `relative`: what is positioned inside it (screen-reader-only
// text in a long table) is then clipped by its scrolling, instead of reaching below the window and making the page
// taller. The page sits in a box of its own because its tooltips are drawn beside that box into <main>.
// Vue replaces the page within the box, clear of those portals, and the old page fades over the new one's layout.
import { usePreferredReducedMotion } from '@vueuse/core';
import { useTemplateRef, watch } from 'vue';
import DevOpsPage from './pages/DevOpsPage.vue';
import MemoryPage from './pages/MemoryPage.vue';
import NewsPage from './pages/NewsPage.vue';
import OverviewPage from './pages/OverviewPage.vue';
import { route } from './route';
import SettingsModal from './settings/SettingsModal.vue';
import SetupModal from './settings/SetupModal.vue';
import AppSidebar from './shell/AppSidebar.vue';
import CommandPalette from './shell/CommandPalette.vue';
import TopStrip from './shell/TopStrip.vue';
import { collapsed, useSidebarKey } from './shell/sidebar';
import { store } from './store';

const motion = usePreferredReducedMotion();

useSidebarKey();

const GLIDE_MS = 180;
const beside = useTemplateRef<HTMLElement>('beside');
watch(collapsed, () => {
  const from = beside.value?.getBoundingClientRect().left ?? 0;
  if (motion.value === 'reduce') return;
  requestAnimationFrame(() => {
    const el = beside.value;
    if (!el || typeof el.animate !== 'function') return;
    const by = from - el.getBoundingClientRect().left;
    if (by)
      el.animate([{ translate: `${by}px 0` }, { translate: '0 0' }], {
        duration: GLIDE_MS,
        easing: 'cubic-bezier(0.3, 0.7, 0.2, 1)',
      });
  });
});

function leavePage(page: Element): void {
  // Keep the departing page out of the tab order and accessibility tree during the cross-fade.
  page.setAttribute('inert', '');
}
</script>

<template>
  <div class="flex h-dvh items-stretch bg-win text-text">
    <!-- The sidebar's place, which changes at once; the sidebar itself glides over it. -->
    <div :class="['relative h-full shrink-0', collapsed ? 'w-sidebar-collapsed' : 'w-sidebar']"><AppSidebar /></div>
    <div ref="beside" class="flex h-full min-w-0 flex-auto flex-col">
      <TopStrip />
      <main class="relative min-h-0 flex-auto overflow-y-auto px-6 pt-3 pb-6">
        <div class="page-content relative min-h-full">
          <Transition
            :name="motion === 'reduce' ? 'page-fade' : 'page'"
            :css="!store.away && (store.state?.settings.pageTransitions ?? true)"
            @before-leave="leavePage"
          >
            <MemoryPage v-if="route.page.value === 'memory'" />
            <DevOpsPage v-else-if="route.page.value === 'devops'" />
            <NewsPage v-else-if="route.page.value === 'news'" />
            <OverviewPage v-else />
          </Transition>
        </div>
      </main>
    </div>
  </div>
  <SettingsModal />
  <SetupModal />
  <CommandPalette />
</template>
