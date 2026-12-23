// SPDX-License-Identifier: Apache-2.0

// The signs of the rail: the `d` of one path each, drawn for a 24×24 box
// with a stroke — so a sign is data, never markup, and takes the colour
// of the entry it sits on. No font, no picture, nothing loaded: the
// glyphs of a system font are not the same on every computer, these are.

export const icons = {
  folder: "M3 19V5h7l2 3h9v11Z",
  person: "M8 8a4 4 0 1 1 8 0 4 4 0 1 1-8 0M4 21a8 7 0 0 1 16 0",
  tag: "M3 3h9l9 9-9 9-9-9ZM8 7v1",
  calendar: "M3 5h18v16H3ZM7 3v4m10-4v4M3 10h18",
  cell: "M12 2l9 5v10l-9 5-9-5V7ZM3 7l9 5 9-5M12 12v10",
  home: 'M3.5 11.5 12 4l8.5 7.5M5.5 10v10.5h13V10',
  search: 'M11 4.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M15.8 15.8 20.5 20.5',
  documents: 'M5.5 4.5h9l4 4v11h-13zM14.5 4.5v4h4M8.5 11.5h7M8.5 15h5',
  notes: 'M6 3.5h8l4 4v13H6zM14 3.5v4h4',
  note: 'M6 3.5h8l4 4v13H6zM14 3.5v4h4M9 12.5h6M9 16.5h6',
  decisions: 'M4.5 4.5h15v15h-15zM8 12.5l3 3 5.5-6',
  assistants: 'M9 3.5v3M15 3.5v3M5.5 6.5h13v10h-13zM3 11.5h1.5M19.5 11.5H21M9.5 11v1.5M14.5 11v1.5',
  grants: 'M11.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0M11.5 12h9M17 12v3.5M20.5 12v3.5',
  devices: 'M4.5 5.5h15v9h-15zM3 18h18M4.5 14.5 3 18M19.5 14.5 21 18',
  settings:
    'M6 4v6M6 14v6M12 4v10M12 18v2M18 4v2M18 10v10M8 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0M14 16a2 2 0 1 1-4 0 2 2 0 0 1 4 0M20 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0',
  updates: 'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17M12 16V8M8.5 11.5 12 8l3.5 3.5',
  pencil: 'M4 20h4l10.5-10.5a2.1 2.1 0 0 0-3-3L5 17v3zM13.5 6.5l4 4',
} as const;

export type IconName = keyof typeof icons;
