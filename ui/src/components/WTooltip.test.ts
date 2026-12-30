import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, describe, expect, it } from 'vitest';
import type { Tip } from '../tips';
import WTooltip from './WTooltip.vue';

let shown: ReturnType<typeof mount> | null = null;
afterEach(() => shown?.unmount());

/** Its trigger with focus: the tooltip is open. */
async function open(props: { text: string; short?: string; keys?: string; card?: () => Tip | null }) {
  shown = mount(WTooltip, { props, slots: { default: 'Trigger' }, attachTo: document.body });
  const trigger = shown.get('button');
  trigger.element.focus();
  await flushPromises();
  const said = document.getElementById(trigger.attributes('aria-describedby') ?? '')?.textContent;
  return { said, card: document.querySelector('[data-tip-card]'), keys: [...document.querySelectorAll('kbd')] };
}

describe('WTooltip', () => {
  it('is a small label with its shortcut as keys, read out with it', async () => {
    const { said, card, keys } = await open({ text: 'Search', keys: 'Ctrl+F' });
    expect(said).toBe('Search, Ctrl+F');
    expect(keys.map((k) => k.textContent)).toEqual(['Ctrl', 'F']);
    expect(card).toBeNull();
  });

  it('can have fewer words for the eye than for screen readers', async () => {
    const { said } = await open({ text: 'Find a chat, a page or an action', short: 'Find anything', keys: 'Ctrl+K' });
    expect(said).toBe('Find a chat, a page or an action, Ctrl+K');
    expect(document.querySelector('kbd')!.closest('.bg-tip')!.textContent).toContain('Find anything');
  });

  it('closes with Escape', async () => {
    const { card } = await open({ text: 'Text', card: () => ({ title: 'A card' }) });
    expect(card).not.toBeNull();
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await flushPromises();
    expect(document.querySelector('[data-tip-card]')).toBeNull();
  });

  it('draws a card with more to say, while screen readers hear the whole text', async () => {
    const { said, card } = await open({
      text: 'The bill is wrong, Bug 1, Active',
      card: () => ({ over: { kind: 'bug', text: 'Bug 1' }, rows: [{ label: 'State', value: 'Active' }] }),
    });
    expect(said).toBe('The bill is wrong, Bug 1, Active');
    expect(card!.querySelector('dt')!.textContent).toBe('State');
    expect(card!.querySelector('dd')!.textContent!.trim()).toBe('Active');
  });

  it('draws nothing when all is in sight, and still says it to screen readers', async () => {
    const { said, card } = await open({ text: 'The bill is wrong, in Paying together', card: () => null });
    expect(card).toBeNull();
    expect(said).toBe('The bill is wrong, in Paying together');
  });

  it('asks what to say each time it opens', async () => {
    let asked = 0;
    const { card } = await open({ text: 'Text', card: () => ({ title: `Asked ${++asked}` }) });
    expect(card!.textContent).toContain('Asked 1');
    const trigger = shown!.get('button').element;
    trigger.blur();
    await flushPromises();
    expect(document.querySelector('[data-tip-card]')).toBeNull();
    trigger.focus();
    await flushPromises();
    expect(document.querySelector('[data-tip-card]')!.textContent).toContain('Asked 2');
  });
});
