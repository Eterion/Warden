import { DOMWrapper, enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DevOps, State } from '../api';
import { connectionMade } from '../devops';
import { recent } from '../recent';
import { go } from '../route';
import { apply, store } from '../store';
import { NOW, state } from '../test/state';
import { chat, workItem } from '../test/work';
import CommandPalette from './CommandPalette.vue';
import { commandsOpen } from './commands';

const items: DevOps = {
  readAt: NOW,
  problem: null,
  items: [
    workItem({ id: 10, title: 'The bill is wrong' }),
    workItem({ id: 13, title: 'The tip', stage: 'release', state: 'Tested' }),
  ],
  parents: [workItem({ id: 90, kind: 'release', typeName: 'Release', title: 'January', mine: false })],
  tasks: [workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Round the tip', parent: 13 })],
  older: 'ready',
};

function server(refuse?: string) {
  const calls: { path: string; body: unknown }[] = [];
  vi.stubGlobal('fetch', async (path: string, init: RequestInit = {}) => {
    calls.push({ path, body: typeof init.body === 'string' ? JSON.parse(init.body) : undefined });
    if (path.endsWith('/open') && refuse) return new Response(JSON.stringify({ error: refuse }), { status: 404 });
    return new Response(JSON.stringify(path === '/api/devops' ? items : store.state), { status: 200 });
  });
  return calls;
}
function start(over: Partial<State> = {}): void {
  store.now = NOW;
  apply({
    ...state([]),
    desktop: { startWithWindows: true },
    devops: { organization: 'example', project: 'Example', problem: null },
    ...over,
  });
}

const body = new DOMWrapper(document.body);
const field = () => body.get<HTMLInputElement>('[data-palette] input');
const names = () => body.findAll('[data-command]').map((c) => c.attributes('data-command'));
const picked = () => body.get('[aria-selected=true]').attributes('data-command');
const ctrlK = async () => {
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true }));
  await flushPromises();
};
const key = async (name: string, over: KeyboardEventInit = {}) => {
  await field().trigger('keydown', { key: name, ...over });
  await flushPromises();
};

beforeEach(() => {
  localStorage.clear();
  recent.value = [];
  connectionMade();
  mount(CommandPalette, { attachTo: document.body });
});
afterEach(async () => {
  commandsOpen.value = false;
  await flushPromises();
  store.state = null;
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  go('');
});
enableAutoUnmount(afterEach);

describe('CommandPalette', () => {
  it('opens with Ctrl+K, reads DevOps only then, and starts with what waits, then what was opened', async () => {
    const calls = server();
    recent.value = [13, 77];
    start({ sessions: [chat({ id: 'w', state: 'waiting', name: '10 the bill' }), chat({ id: 'c' })] });
    await flushPromises();
    expect(calls).toEqual([]);
    await ctrlK();
    expect(calls.map((c) => c.path)).toEqual(['/api/devops']);
    expect(document.activeElement).toBe(field().element);
    expect(names().slice(0, 2)).toEqual(['chat:claude:w', 'item:13']);
    expect(body.get('#' + field().attributes('aria-describedby')).text()).toContain('Ctrl+Enter opens a work item');
    expect(body.get('[aria-selected=true]').find('[data-picked]').exists()).toBe(true);
    expect(body.findAll('[data-picked]')).toHaveLength(1);
    expect(names()).toContain('go:memory');
    expect(names().some((n) => /quit|remove|reset/.test(n!))).toBe(false);
    await ctrlK();
    expect(commandsOpen.value).toBe(false);
  });

  it('finds items by title, number or task, and opens each in its own list', async () => {
    server();
    start();
    await ctrlK();
    await field().setValue('tip');
    expect(names()).toEqual(['item:13', 'item:31']);
    await key('ArrowDown');
    expect(picked()).toBe('item:31');
    expect(field().attributes('aria-activedescendant')).toBe(body.get('[aria-selected=true]').attributes('id'));
    await key('ArrowDown');
    expect(picked()).toBe('item:13');
    await key('ArrowUp');
    await key('Enter');
    // A task opens in the list its item is in.
    expect(location.hash).toBe('#/devops/release/31');
    expect(commandsOpen.value).toBe(false);
    await ctrlK();
    expect(field().element.value).toBe('');
    await field().setValue('10');
    expect(names()[0]).toBe('item:10');
    await field().setValue('xylophone');
    expect(body.get('[data-none]').text()).toBe('Nothing matches “xylophone”.');
    await key('Enter');
    expect(commandsOpen.value).toBe(true);
  });

  it('opens an item in DevOps with Ctrl+Enter and a chat in its app, and stays to say why it could not', async () => {
    const calls = server('The Claude app has no such chat.');
    start({ sessions: [chat({ id: 'a', name: 'Weekly report', inApp: true })] });
    await ctrlK();
    await field().setValue('weekly');
    await key('Enter');
    expect(calls.at(-1)).toEqual({ path: '/api/sessions/open', body: { id: 'a' } });
    expect(body.get('[data-palette] [role=alert]').text()).toBe('The Claude app has no such chat.');
    await field().setValue('bill');
    expect(body.find('[data-palette] [role=alert]').exists()).toBe(false);
    await key('Enter', { ctrlKey: true });
    expect(calls.at(-1)).toEqual({ path: '/api/devops/open', body: { item: 10 } });
    expect(commandsOpen.value).toBe(true);
    server();
    await key('Enter', { ctrlKey: true });
    expect(commandsOpen.value).toBe(false);
  });

  it('stays closed over an open modal, and has no items while Warden is not connected', async () => {
    const calls = server();
    start({ devops: null });
    const modal = document.createElement('div');
    modal.setAttribute('role', 'dialog');
    document.body.append(modal);
    await ctrlK();
    expect(commandsOpen.value).toBe(false);
    modal.remove();
    await ctrlK();
    expect(commandsOpen.value).toBe(true);
    expect(calls).toEqual([]);
    expect(names().some((n) => n!.startsWith('item:') || n === 'go:devops')).toBe(false);
  });

  it('gives the focus back before it does what was picked', async () => {
    server();
    start();
    const button = document.createElement('button');
    document.body.append(button);
    button.focus();
    await ctrlK();
    await field().setValue('memory');
    await key('Enter');
    expect(location.hash).toBe('#/memory');
    expect(document.activeElement).toBe(button);
  });
});
