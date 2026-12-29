import { describe, expect, it } from 'vitest';
import type { Session } from './api';
import { nowGroups } from './now';
import { sessionTree } from './sessions';

const session = (id: string, over: Partial<Session> = {}): Session => ({
  parentId: null,
  id,
  provider: 'claude',
  accountId: 'main',
  signedInAs: null,
  state: 'working',
  doing: '',
  project: 'shop',
  name: id,
  startedAt: 0,
  lastEventAt: 0,
  endedAt: null,
  subagents: [],
  source: 'hook',
  waitingSince: null,
  workItems: [],
  ...over,
});
const shape = (sessions: Session[]) =>
  nowGroups(sessionTree(sessions)).map((g) => [g.key, g.count, g.rows.map((r) => r.session.id)]);

describe('nowGroups', () => {
  it('puts each session under what is most urgent in its tree, the whole tree in one group', () => {
    expect(
      shape([
        session('a'),
        session('b', { parentId: 'a', state: 'waiting' }),
        session('c'),
        session('d', { state: 'idle' }),
        session('e', { state: 'done', endedAt: 5 }),
      ]),
    ).toEqual([
      ['you', 1, ['a', 'b']],
      ['working', 1, ['c']],
      ['idle', 1, ['d']],
      ['quiet', 1, ['e']],
    ]);
  });

  it('does not count a faded parent as urgent: it is there only for the sessions under it', () => {
    const all = [session('a', { state: 'waiting' }), session('b', { parentId: 'a', accountId: 's' })];
    const rows = sessionTree([all[1]!], all);
    expect(rows.map((r) => [r.session.id, r.faded])).toEqual([
      ['a', true],
      ['b', false],
    ]);
    expect(nowGroups(rows).map((g) => g.key)).toEqual(['working']);
  });

  it('is empty with nothing to show', () => {
    expect(shape([])).toEqual([]);
  });
});
