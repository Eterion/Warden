// A work item for tests: the user's own bug being built, with only what a test cares about given.
import type { WorkItem } from '../api';
import { NOW } from './state';

export const workItem = (over: Partial<WorkItem> = {}): WorkItem => ({
  id: 1,
  kind: 'bug',
  typeName: 'Bug',
  title: 'The bill is wrong',
  state: 'Active',
  stage: 'build',
  assignee: over.mine === false ? 'Tess Lund' : 'Ada Berg',
  mine: true,
  since: NOW - 60_000,
  changedAt: NOW - 60_000,
  tasks: 0,
  ...over,
});
