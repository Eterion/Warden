// The work items opened last, for Ctrl+K: their numbers only, in this window's own storage.
import { useLocalStorage } from '@vueuse/core';

const MOST = 6;

export const recent = useLocalStorage<number[]>('warden.recent', [], { writeDefaults: false });

export function remember(id: number): void {
  recent.value = [id, ...recent.value.filter((i) => i !== id)].slice(0, MOST);
}
