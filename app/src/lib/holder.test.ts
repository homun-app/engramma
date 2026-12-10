// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { holderOf, subjectInBrief, titled } from './holder';

describe('the holder of a grant', () => {
  const tools = [{ id: 'tool:7c65aa0d3801c1a069c8961f15e6f176', label: 'claude-code' }];

  it('a tool is said by its label, in title case', () => {
    expect(holderOf('tool:7c65aa0d3801c1a069c8961f15e6f176', tools)).toEqual({ kind: 'named', name: 'Claude Code' });
    expect(titled('cursor')).toBe('Cursor');
    expect(titled('claude_desktop')).toBe('Claude Desktop');
  });

  it('host:* is everyone; mcp: is its label; what is not known stays as the registry writes it', () => {
    expect(holderOf('host:*', tools)).toEqual({ kind: 'everyone' });
    expect(holderOf('mcp:grok', tools)).toEqual({ kind: 'named', name: 'Grok' });
    expect(holderOf('tool:ffff', tools)).toEqual({ kind: 'named', name: 'tool:ffff' });
    expect(holderOf('homun:story', tools)).toEqual({ kind: 'named', name: 'homun:story' });
  });

  it('the id of a tool is cut under its name; a short subject is whole', () => {
    expect(subjectInBrief('tool:7c65aa0d3801c1a069c8961f15e6f176')).toBe('tool:7c65aa0d3801…');
    expect(subjectInBrief('host:*')).toBe('host:*');
  });
});
