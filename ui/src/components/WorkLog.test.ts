import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import type { WorkEvent } from '../api';
import { store } from '../store';
import { NOW } from '../test/state';
import { event, pull } from '../test/work';
import WorkLog from './WorkLog.vue';

beforeEach(() => {
  store.now = NOW;
});
const log = (events: WorkEvent[], opens = true) =>
  mount(WorkLog, { props: { events, pulls: [pull({ id: 700, target: 'Staging' })], opens } });
const many = (n: number) =>
  log(Array.from({ length: n }, (_, i) => event({ state: `State ${i + 1}`, stage: 'build' })));

describe('WorkLog', () => {
  it('shows the last six and the rest on a click', async () => {
    const all = many(9);
    const rows = () => all.findAll('[data-activity] li').length;
    expect(rows()).toBe(6);
    const more = all.get('[data-more]');
    expect(more.text()).toBe('Show 3 more');
    expect(more.attributes('aria-expanded')).toBe('false');
    await more.trigger('click');
    expect(rows()).toBe(9);
    expect(more.text()).toBe('Show less');
    await more.trigger('click');
    expect(rows()).toBe(6);
  });

  it('never hides just one', () => {
    expect(many(7).findAll('[data-activity] li')).toHaveLength(7);
    expect(many(7).find('[data-more]').exists()).toBe(false);
  });

  it('says all of a line in its tooltip, the exact time too', () => {
    const said = log([event({ kind: 'pullOpened', pullRequest: 700, by: { name: 'Ada Berg', mine: true } })])
      .getComponent({ name: 'WTooltip' })
      .props('text');
    const lines = said.split('\n');
    expect(lines.slice(0, 3)).toEqual(['Pull request to Staging', 'Split the bill', 'By you']);
    expect(lines[3]).toMatch(/^\d+ \w+ at [\d:]{5}$/);
    expect(lines[4]).toBe('Opens in Azure DevOps');
  });

  it('opens the pull request of a line, where that can be, and nothing from another', async () => {
    const events = [
      event({ kind: 'pullMerged', pullRequest: 700 }),
      // One the item no longer lists.
      event({ kind: 'pullMerged', pullRequest: 600 }),
      event({ state: 'Active', stage: 'build' }),
    ];
    const all = log(events);
    for (const row of all.findAll('[data-activity] button')) await row.trigger('click');
    expect(all.emitted('open')).toEqual([[700]]);
    const browser = log(events, false);
    await browser.get('[data-activity] button').trigger('click');
    expect(browser.emitted('open')).toBeUndefined();
  });
});
