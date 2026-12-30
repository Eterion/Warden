import { mount } from '@vue/test-utils';
import { beforeEach, describe, expect, it } from 'vitest';
import { store } from '../store';
import { NOW } from '../test/state';
import { event } from '../test/work';
import WorkLog from './WorkLog.vue';

beforeEach(() => {
  store.now = NOW;
});
const log = (n: number) =>
  mount(WorkLog, {
    props: { events: Array.from({ length: n }, (_, i) => event({ state: `State ${i + 1}`, stage: 'build' })) },
  });

describe('WorkLog', () => {
  it('shows the last four and the rest on a click', async () => {
    const all = log(7);
    const rows = () => all.findAll('[data-activity] li').length;
    expect(rows()).toBe(4);
    const more = all.get('[data-more]');
    expect(more.text()).toBe('Show 3 more');
    expect(more.attributes('aria-expanded')).toBe('false');
    await more.trigger('click');
    expect(rows()).toBe(7);
    expect(more.text()).toBe('Show less');
    await more.trigger('click');
    expect(rows()).toBe(4);
  });

  it('never hides just one', () => {
    expect(log(5).findAll('[data-activity] li')).toHaveLength(5);
    expect(log(5).find('[data-more]').exists()).toBe(false);
  });

  it('says a time in full in its tooltip', () => {
    expect(log(1).getComponent({ name: 'WTooltip' }).props('text')).toMatch(/^\d+ \w+ at \d\d:\d\d$/);
  });
});
