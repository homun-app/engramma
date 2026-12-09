// SPDX-License-Identifier: Apache-2.0

import { expect, it } from 'vitest';
import { homeShort } from './home';

it('the home of every system is said ~, wherever it stands in the text', () => {
  expect(homeShort('/Users/Claudio/.claude.json')).toBe('~/.claude.json');
  expect(homeShort('/home/gaia/.config/opencode/opencode.json')).toBe('~/.config/opencode/opencode.json');
  expect(homeShort('C:\\Users\\Gaia\\AppData\\claude.json')).toBe('~\\AppData\\claude.json');
  // inside a command: the file it quotes
  expect(homeShort('via claude mcp add, user scope /Users/Claudio/.claude.json')).toBe(
    'via claude mcp add, user scope ~/.claude.json',
  );
  expect(homeShort("file '/Users/Claudio/Library/x.json'")).toBe("file '~/Library/x.json'");
  // the home alone
  expect(homeShort('/Users/Claudio')).toBe('~');
});

it('nothing else is touched', () => {
  expect(homeShort('/etc/engramma/config.toml')).toBe('/etc/engramma/config.toml');
  expect(homeShort('/opt/Users/Claudio/x')).toBe('/opt/Users/Claudio/x');
  // the folder every account shares is no one's home
  expect(homeShort('/Users/Shared/engramma')).toBe('/Users/Shared/engramma');
  expect(homeShort('mcp:claude-code')).toBe('mcp:claude-code');
});
