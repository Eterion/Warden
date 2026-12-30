// What Ctrl+K finds (CommandPalette.vue): whether it is open, what the page under it adds, and how well something fits
// what is typed. Pure where it can be, so it is unit tested.
import { useEventListener } from '@vueuse/core';
import { computed, onScopeDispose, ref, shallowReactive, type Component } from 'vue';
import type { Session, WorkItem } from '../api';

/** Something to find and to do. */
export interface Command {
  key: string;
  name: string;
  /** Said after the name, and looked in too. */
  beside?: string;
  /** Only looked in. */
  words?: string;
  icon?: Component;
  item?: WorkItem;
  chat?: Session;
  /** Its own shortcut. */
  keys?: string[];
  /** What Enter does, for the line at the bottom. */
  does?: string;
  /** Answers with why it could not, when it can say. */
  run: () => void | Promise<string | null>;
  /** What Ctrl+Enter does. */
  inDevOps?: () => Promise<string | null>;
}

export interface CommandGroup {
  name: string;
  commands: Command[];
}

export const commandsOpen = ref(false);

/** Ctrl+K opens and closes it, but never over a modal that is open. */
export function useCommandsKey(): void {
  useEventListener(window, 'keydown', (e: KeyboardEvent) => {
    if (e.key.toLowerCase() !== 'k' || !e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    if (!commandsOpen.value && document.querySelector('[role=dialog]')) return;
    e.preventDefault();
    if (!e.repeat) commandsOpen.value = !commandsOpen.value;
  });
}

const offers = shallowReactive(new Set<() => Command[]>());
/** A page's own actions, there while it is. */
export function offerCommands(commands: () => Command[]): void {
  offers.add(commands);
  onScopeDispose(() => offers.delete(commands));
}
export const offered = computed(() => [...offers].flatMap((o) => o()));

/** Without case and accents, so "creme" finds "Crème". */
const plain = (s: string): string => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

export const wordsOf = (query: string): string[] => plain(query).split(/\s+/).filter(Boolean);

/**
 * How well a command fits, 0 for not at all: every word must be in it somewhere. The start of its name or number counts
 * most, then the start of a word of the name, then anywhere in the name.
 */
export function fit(c: Command, words: string[]): number {
  const name = plain(c.name);
  const more = plain(`${c.words ?? ''} ${c.beside ?? ''}`);
  let sum = 0;
  for (const w of words) {
    if (name.startsWith(w) || more.startsWith(w)) sum += 4;
    else if (` ${name}`.includes(` ${w}`)) sum += 3;
    else if (name.includes(w)) sum += 2;
    else if (more.includes(w)) sum += 1;
    else return 0;
  }
  return sum;
}

/** The groups with what fits, each at most so many and the best first; the group with the best comes first. */
export function found(groups: (CommandGroup & { most: number })[], words: string[]): CommandGroup[] {
  return groups
    .map(({ name, commands, most }) => ({
      name,
      fits: commands
        .map((command) => ({ command, fit: fit(command, words) }))
        .filter((c) => c.fit > 0)
        .sort((a, b) => b.fit - a.fit)
        .slice(0, most),
    }))
    .filter((g) => g.fits.length)
    .sort((a, b) => b.fits[0]!.fit - a.fits[0]!.fit)
    .map((g) => ({ name: g.name, commands: g.fits.map((c) => c.command) }));
}
