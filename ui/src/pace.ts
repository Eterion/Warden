// Where a limit is heading: what is used so far, spread over the time gone since its last reset and carried on to the
// next one. A guess, and drawn and worded as one. Pure functions, so they are unit tested.
import type { Limit } from './api';
import { resetTime } from './format';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

export type Window = 'five' | 'week';
/** How long each window is, and how exactly its time is told: no closer than a guess can be. */
const WINDOWS = {
  five: { length: 5 * HOUR, step: 10 * MINUTE },
  week: { length: 7 * 24 * HOUR, step: HOUR },
};
/** The start of a window says too little about the rest of it. */
const EARLY = 0.1;

export interface Pace {
  /** Percent used by the reset, 100 at most. */
  end: number;
  /** When the limit is full, where that is before its reset. */
  full: number | null;
}

/** Null while there is nothing to go by: no reset known or it has passed, an early, an unused or an already full one. */
export function paceOf(limit: Limit | null | undefined, window: Window, now: number): Pace | null {
  if (!limit || limit.resetsAt === null || limit.resetsAt <= now) return null;
  const { length, step } = WINDOWS[window];
  const used = limit.usedPercent;
  const gone = now - (limit.resetsAt - length);
  if (gone < length * EARLY || used <= 0 || used >= 100) return null;
  const end = (used * length) / gone;
  if (end < 100) return { end, full: null };
  const at = now + (gone * (100 - used)) / used;
  const near = Math.round(at / step) * step;
  return { end: 100, full: near > now && near < limit.resetsAt ? near : at };
}

/** "At this week's pace it's full by Sat 16:00.", "At this pace it ends at about 60%.", "… it ends under 5%." */
export function paceText(p: Pace, window: Window, now: number): string {
  const lead = window === 'week' ? "At this week's pace" : 'At this pace';
  if (p.full !== null) return `${lead} it's full by ${resetTime(p.full, now)}.`;
  const end = Math.round(p.end / 5) * 5;
  return `${lead} it ends ${end === 0 ? 'under 5' : end === 100 ? 'over 95' : `at about ${end}`}%.`;
}

/** "Earlier weeks, oldest first: 72%, 91%.", for screen readers; empty while there are none. */
export function weeksText(weeks: number[]): string {
  return weeks.length ? `Earlier weeks, oldest first: ${weeks.map((w) => `${w}%`).join(', ')}.` : '';
}
