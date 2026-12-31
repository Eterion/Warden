import { describe, expect, it } from 'vitest';
import { resetTime } from './format';
import { paceOf, paceText, weeksText } from './pace';
import { NOW } from './test/state';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

describe('where a limit is heading', () => {
  it('carries what is used so far on to the reset', () => {
    // Four of seven days gone.
    const week = paceOf({ usedPercent: 34, resetsAt: NOW + 3 * DAY }, 'week', NOW)!;
    expect(week.end).toBeCloseTo(59.5);
    expect(week.full).toBeNull();
    expect(paceText(week, 'week', NOW)).toBe("At this week's pace it ends at about 60%.");
    const five = paceOf({ usedPercent: 20, resetsAt: NOW + 2.5 * HOUR }, 'five', NOW)!;
    expect(paceText(five, 'five', NOW)).toBe('At this pace it ends at about 40%.');
  });

  it('tells almost nothing from nothing, and almost full from full', () => {
    const ends = (end: number) => paceText({ end, full: null }, 'five', NOW);
    expect([ends(1), ends(4), ends(96), ends(99)]).toEqual([
      'At this pace it ends under 5%.',
      'At this pace it ends at about 5%.',
      'At this pace it ends at about 95%.',
      'At this pace it ends over 95%.',
    ]);
  });

  it('says when a limit is full before its reset, no closer than a guess can be', () => {
    // 62% in 3 hours: full in 1 h 50 min and 19 s.
    const five = paceOf({ usedPercent: 62, resetsAt: NOW + 2 * HOUR }, 'five', NOW)!;
    expect(five).toEqual({ end: 100, full: NOW + 110 * 60_000 });
    expect(paceText(five, 'five', NOW)).toBe("At this pace it's full by 11:50.");
    const week = paceOf({ usedPercent: 80, resetsAt: NOW + 3 * DAY }, 'week', NOW)!;
    expect(week).toEqual({ end: 100, full: NOW + DAY });
    expect(paceText(week, 'week', NOW)).toBe(`At this week's pace it's full by ${resetTime(NOW + DAY, NOW)}.`);
  });

  it('never rounds the time to one that has passed or to the reset itself', () => {
    const soon = paceOf({ usedPercent: 99.9, resetsAt: NOW + 2 * DAY }, 'week', NOW)!;
    expect(soon.full).toBeGreaterThan(NOW);
    expect(soon.full).toBeLessThan(NOW + HOUR);
  });

  it('says nothing early on, unused, full, after the reset or without one', () => {
    const none = [
      { usedPercent: 5, resetsAt: NOW + 6.5 * DAY },
      { usedPercent: 0, resetsAt: NOW + DAY },
      { usedPercent: 100, resetsAt: NOW + DAY },
      { usedPercent: 40, resetsAt: NOW },
      { usedPercent: 40, resetsAt: null },
      null,
      undefined,
    ];
    for (const limit of none) expect(paceOf(limit, 'week', NOW)).toBeNull();
  });

  it('lists the earlier weeks for screen readers', () => {
    expect(weeksText([72, 91])).toBe('Earlier weeks, oldest first: 72%, 91%.');
    expect(weeksText([])).toBe('');
  });
});
