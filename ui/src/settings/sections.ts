// The labels, icons and subtitles for the sections in Settings.
import { AppWindow, CircleUserRound, Palette } from '@lucide/vue';
import type { Section } from '../route';

export const sections = {
  app: {
    label: 'App',
    icon: AppWindow,
    subtitle: "Usage reading, the reset warning, running in the background, Warden's own files and quitting.",
  },
  appearance: {
    label: 'Appearance',
    icon: Palette,
    subtitle: 'Light or dark, the accent colour, and how pages change.',
  },
  accounts: {
    label: 'Accounts',
    icon: CircleUserRound,
    subtitle: 'Main and the accounts that take delegated work.',
  },
} satisfies Record<Section, { label: string; icon: typeof AppWindow; subtitle: string }>;
