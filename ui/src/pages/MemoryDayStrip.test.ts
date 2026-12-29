import { enableAutoUnmount, flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, describe, expect, it } from 'vitest';
import MemoryDayStrip from './MemoryDayStrip.vue';

enableAutoUnmount(afterEach);

const TODAY = '2026-11-09';
const RECORDED = ['2026-10-05', '2026-10-28', '2026-11-03', '2026-11-05', TODAY];

const open = (day = TODAY, ready = true) =>
  mount(MemoryDayStrip, { props: { day, today: TODAY, recorded: RECORDED, ready }, attachTo: document.body });
const cells = (strip: VueWrapper) => strip.findAll<HTMLButtonElement>('[data-value]');
const cell = (strip: VueWrapper, iso: string) => strip.get<HTMLButtonElement>(`[data-value="${iso}"]`);
const values = (strip: VueWrapper, selector: string) => strip.findAll(selector).map((b) => b.attributes('data-value'));
const at = () => document.activeElement?.getAttribute('data-value');
const said = (b: { attributes: (name: string) => string | undefined }) =>
  document.getElementById(b.attributes('aria-describedby') ?? '')?.textContent;

describe('MemoryDayStrip', () => {
  it('shows the last 30 days, each named in full, the day shown pressed and today marked', () => {
    const strip = open('2026-11-05');
    expect(cells(strip)).toHaveLength(30);
    expect(cells(strip)[0]!.attributes('data-value')).toBe('2026-10-11');
    expect(cells(strip).at(-1)!.attributes('data-value')).toBe(TODAY);
    expect(cell(strip, '2026-11-03').get('.sr-only').text()).toBe('Tuesday, 3 November');
    expect(values(strip, '[aria-pressed=true]')).toEqual(['2026-11-05']);
    expect(values(strip, '[aria-current=date]')).toEqual([TODAY]);
    expect(strip.findAll('[data-today-mark]')).toHaveLength(1);
    expect(cell(strip, TODAY).find('[data-today-mark]').exists()).toBe(true);
  });

  it('picks a recorded day; one without recordings does nothing and says why, once the days are known', async () => {
    const strip = open();
    expect(values(strip, '[data-value]:not([aria-disabled])')).toEqual([
      '2026-10-28',
      '2026-11-03',
      '2026-11-05',
      TODAY,
    ]);
    await cell(strip, '2026-11-03').trigger('click');
    await cell(strip, '2026-11-04').trigger('click');
    expect(strip.emitted('pick')).toEqual([['2026-11-03']]);
    cell(strip, '2026-11-04').element.focus();
    await flushPromises();
    expect(said(cell(strip, '2026-11-04'))).toBe('Wednesday, 4 November\nNothing was recorded on this day.');
    // What it says is faint; the button, with its focus ring, is not.
    expect(cell(strip, '2026-11-04').classes()).not.toContain('opacity-40');
    expect(cell(strip, '2026-11-04').findAll('.opacity-40')).toHaveLength(2);
    expect(cell(strip, '2026-11-03').find('.opacity-40').exists()).toBe(false);
    strip.unmount();
    const early = open(TODAY, false);
    cell(early, '2026-11-04').element.focus();
    await flushPromises();
    expect(said(cell(early, '2026-11-04'))).toBe('Wednesday, 4 November');
  });

  it('moves to put an older day in the middle, the days to come not to be picked', async () => {
    const strip = open('2026-10-05');
    expect(cells(strip)).toHaveLength(30);
    expect(cells(strip).findIndex((c) => c.attributes('data-value') === '2026-10-05')).toBe(14);
    expect(strip.find('[aria-current=date]').exists()).toBe(false);
    await strip.setProps({ day: '2026-11-03', today: '2026-11-04', recorded: ['2025-12-31', '2026-11-03'] });
    expect(cells(strip).at(-1)!.attributes('data-value')).toBe('2026-11-04');
    await strip.setProps({ day: '2025-12-31' });
    expect(cell(strip, '2025-12-31').text()).toContain('Wednesday, 31 December 2025');
  });

  it('is one tab stop: arrows, Home and End move between the days and stop at the ends', async () => {
    const strip = open('2026-11-05');
    expect(values(strip, '[data-value][tabindex="0"]')).toEqual(['2026-11-05']);
    cell(strip, '2026-11-05').element.focus();
    const key = async (k: string) => {
      document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
      await flushPromises();
    };
    await key('ArrowLeft');
    expect(at()).toBe('2026-11-04');
    expect(values(strip, '[data-value][tabindex="0"]')).toEqual(['2026-11-04']);
    await key('End');
    expect(at()).toBe(TODAY);
    await key('ArrowRight');
    expect(at()).toBe(TODAY);
    await key('Home');
    expect(at()).toBe('2026-10-11');
    await key('ArrowLeft');
    expect(at()).toBe('2026-10-11');
    expect(strip.emitted('pick')).toBeUndefined();
    // Arriving at another day, its button is the tab stop again.
    await strip.setProps({ day: '2026-11-03' });
    expect(values(strip, '[data-value][tabindex="0"]')).toEqual(['2026-11-03']);
  });

  it('steps to the nearest recorded days and back to today, each saying why when it cannot', async () => {
    const strip = open('2026-11-05');
    const step = (name: string) =>
      strip.findAll('button').find((b) => (b.attributes('aria-label') ?? b.text()) === name)!;
    await step('Previous day').trigger('click');
    await step('Next day').trigger('click');
    await step('Today').trigger('click');
    expect(strip.emitted('pick')).toEqual([['2026-11-03'], [TODAY], [TODAY]]);
    await strip.setProps({ day: TODAY });
    for (const name of ['Next day', 'Today']) {
      expect(step(name).attributes('aria-disabled')).toBe('true');
      await step(name).trigger('click');
    }
    expect(strip.emitted('pick')).toHaveLength(3);
  });
});
