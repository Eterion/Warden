// Whether the sidebar is collapsed to its icons: toggled by the button at the start of the top strip and Ctrl+B, and
// remembered in this window's own storage (nothing else needs it, so it is not one of Warden's settings).
import { useEventListener } from '@vueuse/core';
import { readonly, ref } from 'vue';

const KEY = 'warden.sidebar';

function remembered(): boolean {
  try {
    return localStorage.getItem(KEY) === 'collapsed';
  } catch {
    return false;
  }
}

const state = ref(remembered());
export const collapsed = readonly(state);

export function toggleSidebar(): void {
  state.value = !state.value;
  try {
    localStorage.setItem(KEY, state.value ? 'collapsed' : 'open');
  } catch {
    // Not remembered, but it still collapses.
  }
}

/** Ctrl+B, except while a dialog is open over the window. */
export function useSidebarKey(): void {
  useEventListener(window, 'keydown', (e: KeyboardEvent) => {
    if (e.key.toLowerCase() !== 'b' || !e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    if (document.querySelector('[role=dialog]')) return;
    e.preventDefault();
    if (!e.repeat) toggleSidebar();
  });
}
