// SPDX-License-Identifier: Apache-2.0

// Assistants, as a person meets them, through the frame and the one fake
// server: the clients of the computer in three groups — connected to this
// memory, connected to another one, found and not connected —, each row
// with its state, its identity, where its entry is, what it carries apart
// and the command to copy. Without verified launches only diagnostics are available. The
// app never touches the files of a client, which hold the secrets of other
// services. A computer with no assistant says how to start; a read that
// fails offers «Try again», and the focus goes to the title of the page.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { apiPath, paths } from '../api/paths';
import type { components } from '../api/schema';
import { setLang } from '../i18n';
import { CLIENTS, HOSTILE } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, stubServer } from '../test/server';

type StatusRow = components['schemas']['StatusRow'];

/** The address of the assistants — outside the memory. */
const ASKED = (): string => apiPath(paths.assistants);

/** The groups of the page, by the words of their headings. */
const GROUPS = ['Connected to this memory', 'Connected to another memory', 'Found, not connected'] as const;

/** A group of the page. */
function group(name: (typeof GROUPS)[number]): HTMLElement {
  return screen.getByRole('region', { name });
}

/** The rows of a group: the clients, in the order the server lists them. */
function rows(of: HTMLElement): HTMLElement[] {
  return Array.from(of.querySelector('ul')?.children ?? []) as HTMLElement[];
}

/** What a row is named by: its client. */
const named = (of: HTMLElement): (string | null | undefined)[] => rows(of).map((row) => row.querySelector('b')?.textContent);

describe('Assistants', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
  });

  it('without an inspection only show diagnostics and the command', async () => {
    comeIn();
    stubServer(memory({ assistants: { clients: CLIENTS } }));
    router.go('/assistants');
    const { container } = render(App);
    await screen.findByRole('region', { name: 'Connected to this memory' });

    // every row has its state and the command to copy: a connected one is disconnected by its id, one found is connected
    for (const name of GROUPS) {
      for (const row of rows(group(name))) {
        expect(within(row).getByText('State', { selector: 'dt' })).toBeTruthy();
        expect(row.querySelector('dl dd')?.textContent?.trim()).not.toBe('');
        const command = row.querySelector('.command code')?.textContent ?? '';
        expect(command.startsWith('engramma connect --client ') || command?.startsWith('engramma disconnect '), command).toBe(true);
      }
    }
    expect(rows(group('Connected to this memory')).map((row) => row.querySelector('.command code')?.textContent)).toEqual([
      'engramma disconnect cursor',
      'engramma disconnect claude-code',
      'engramma disconnect gemini',
      'engramma disconnect vscode',
    ]);
    expect(rows(group('Found, not connected')).map((row) => row.querySelector('.command code')?.textContent)).toEqual([
      'engramma connect --client codex',
      'engramma connect --client zcode',
    ]);
    // the two commands, as the CLI spells them, and the words that say what each is for
    expect(screen.getAllByText('To disconnect it')).toHaveLength(5);
    expect(screen.getAllByText('To connect it')).toHaveLength(2);

    // and nothing writes: no button, no form, no link to an address of the API — on the page; the way to the search is the entry of the rail, a link
    const page = container.querySelector<HTMLElement>('#main')!;
    expect(page.querySelector('button, form, input')).toBeNull();
    expect(within(page).queryByRole('button')).toBeNull();
    expect(screen.getByText(/Launch corrections require separate confirmation/)).toBeTruthy();
  });

  it('the clients are in their groups, each with its state, its identity and where its entry is', async () => {
    comeIn();
    stubServer(memory({ assistants: { clients: CLIENTS } }));
    router.go('/assistants');
    render(App);
    await screen.findByRole('region', { name: 'Connected to this memory' });

    // the groups: four of this memory, one of another, two found — in the order of the server
    expect(named(group('Connected to this memory'))).toEqual(['Cursor', 'Claude Code', 'Gemini CLI', 'VS Code']);
    expect(named(group('Connected to another memory'))).toEqual(['OpenCode']);
    expect(named(group('Found, not connected'))).toEqual(['Codex', 'Z Code']);
    expect(screen.getAllByRole('region')).toHaveLength(3);

    // a client of this memory: its state, the identity it signs with, and where its entry is — in the server's words, and the file
    const [cursor] = rows(group('Connected to this memory'));
    expect(within(cursor!).getByText('Connected to this memory')).toBeTruthy();
    expect(within(cursor!).getByText('Identity', { selector: 'dt' })).toBeTruthy();
    expect(within(cursor!).getByText('mcp:cursor').tagName).toBe('CODE');
    expect(within(cursor!).getByText('Where the entry is', { selector: 'dt' })).toBeTruthy();
    expect(within(cursor!).getByText('~/.cursor/mcp.json', { selector: '[lang="en"]' })).toBeTruthy();
    // the file, its home said ~: the folder is named after a person, and the page is filmed and shown
    expect(within(cursor!).getByText('~/.cursor/mcp.json', { selector: 'code' })).toBeTruthy();
    expect(within(cursor!).queryByText(/\/home\/gaia/)).toBeNull();

    // a client of another memory says so: it IS connected, to another root of the same computer
    const opencode = rows(group('Connected to another memory'))[0]!;
    expect(within(opencode).getByText('Connected to another memory')).toBeTruthy();
    expect(within(opencode).getByText('mcp:opencode')).toBeTruthy();
    expect(within(opencode).queryByText('Connected to this memory')).toBeNull();

    // one found with no entry has no identity and no file: nothing is invented
    const [codex] = rows(group('Found, not connected'));
    expect(within(codex!).getByText('No entry yet')).toBeTruthy();
    expect(within(codex!).queryByText('Identity', { selector: 'dt' })).toBeNull();
    expect(within(codex!).queryByText('Where the entry is', { selector: 'dt' })).toBeNull();
  });

  it('what a row carries apart is said: an entry of before the identities, a binary that is gone, an entry that hides it, a file that cannot be read', async () => {
    comeIn();
    stubServer(memory({ assistants: { clients: CLIENTS } }));
    router.go('/assistants');
    render(App);
    await screen.findByRole('region', { name: 'Connected to this memory' });
    const [cursor, claudeCode, gemini, vscode] = rows(group('Connected to this memory'));
    const [zcode] = rows(group('Found, not connected')).slice(1);

    // an entry of before 0.7.0: no identity, and said
    expect(within(gemini!).getByText('none')).toBeTruthy();
    expect(
      within(gemini!).getByText('An entry of before the identities: it carries no actor, and what it holds is not its own.'),
    ).toBeTruthy();
    // the binary the entry starts is gone: said, with the command that writes it again
    expect(within(vscode!).getByText('The binary the entry starts is gone. To write the entry again:')).toBeTruthy();
    expect(within(vscode!).getByText('engramma connect').tagName).toBe('CODE');
    // another entry hides it, in a project of its own
    expect(within(claudeCode!).getByText('Another entry hides it, in:')).toBeTruthy();
    expect(within(claudeCode!).getByText('~/studio/site').tagName).toBe('CODE');
    // a file connect cannot read: not connected, and the server's words, in English
    expect(within(zcode!).getByText('Not connected: the file cannot be read')).toBeTruthy();
    const why = CLIENTS[6]!.error!;
    expect(within(zcode!).getByText(why).closest('[lang="en"]')).toBeTruthy();

    // and a row with nothing apart says nothing of it
    expect(cursor!.querySelector('.apart')).toBeNull();
  });

  it('a row that holds an entry the server cannot root is not said to be connected to this memory', async () => {
    // something else sits under the name — a remote server: `connected`, with no root the server can name
    const remote: StatusRow = { ...CLIENTS[0]!, id: 'gemini', name: 'Gemini CLI', identity: null, root: null, file: '/home/gaia/.gemini/settings.json' };
    comeIn();
    stubServer(memory({ assistants: { clients: [remote, { ...CLIENTS[5]! }] } }));
    router.go('/assistants');
    render(App);
    await screen.findByRole('region', { name: 'Connected to another memory' });

    // it is connected — so it is not among the found —, but to no memory this server can name
    expect(screen.queryByRole('region', { name: 'Connected to this memory' })).toBeNull();
    expect(named(group('Connected to another memory'))).toEqual(['Gemini CLI']);
    expect(within(rows(group('Connected to another memory'))[0]!).getByText('Connected, to a memory this server cannot name')).toBeTruthy();
    expect(named(group('Found, not connected'))).toEqual(['Codex']);
  });

  it('hostile names and files are text, and nothing is born from them', async () => {
    comeIn();
    stubServer(
      memory({
        assistants: {
          clients: [{ ...CLIENTS[0]!, name: HOSTILE.tag, how: `via ${HOSTILE.braces}`, also_in: [HOSTILE.rtl] }],
        },
      }),
    );
    router.go('/assistants');
    const { container } = render(App);
    await screen.findByRole('region', { name: 'Connected to this memory' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    const [row] = rows(group('Connected to this memory'));
    expect(within(row!).getByText(HOSTILE.tag).textContent).toBe(HOSTILE.tag);
    expect(within(row!).getByText(`via ${HOSTILE.braces}`)).toBeTruthy();
    expect(within(row!).getByText(HOSTILE.rtl).closest('[dir="auto"]')).toBeTruthy();
    expect(alert).not.toHaveBeenCalled();
    expect(container.querySelector('img, [onerror], [src]')).toBeNull();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Assistants');

    alert.mockRestore();
  });

  it('assistants with nothing say how to start — and nothing is said to be empty before the answer', async () => {
    let release!: () => void;
    const waiting = new Promise<void>((resolve) => {
      release = resolve;
    });
    comeIn();
    const server = stubServer([
      [ASKED(), async () => {
        await waiting;
        return { clients: [] };
      }],
      ...memory(),
    ]);
    router.go('/assistants');
    render(App);

    // on its way: the title and the words of the page, and no empty state
    expect(await screen.findByRole('heading', { level: 1 })).toBeTruthy();
    expect(screen.queryByText('No assistant on this computer')).toBeNull();

    release();
    expect(await screen.findByText('No assistant on this computer')).toBeTruthy();
    expect(screen.getByText('Run this in a terminal: it finds the clients and connects them to this memory.')).toBeTruthy();
    expect(screen.getByText('engramma connect').tagName).toBe('CODE');
    expect(screen.queryAllByRole('region')).toHaveLength(0);
    expect(server.asked).toEqual([ASKED()]);
  });

  it('a failed read offers «Try again»: the same address again, and the focus goes to the title', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      // fails once, then answers
      [ASKED(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the clients could not be read') : { clients: CLIENTS })],
      ...memory(),
    ]);
    router.go('/assistants');
    render(App);

    // the alert alone: the page's words, the server's in English —, and the way out in it
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The assistants could not be read.');
    expect(within(said).getByText('the clients could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByText('No assistant on this computer')).toBeNull();
    expect(screen.queryByRole('region')).toBeNull();

    // the focus reaches the way out, and presses it
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    // the same address, once more, and nothing else; the answer lands: the alert goes, the clients are there
    expect(await screen.findByRole('region', { name: 'Connected to this memory' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(server.asked).toEqual([ASKED(), ASKED(), apiPath(paths.grants)]);
    // and the focus went to the title of the page
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('in Italian the page speaks Italian, with no reload', async () => {
    comeIn();
    stubServer(memory({ assistants: { clients: CLIENTS } }));
    router.go('/assistants');
    render(App);
    await screen.findByRole('region', { name: 'Connected to this memory' });

    setLang('it');
    expect(await screen.findByRole('heading', { level: 1 }).then((heading) => heading.textContent)).toBe('Assistenti');
    expect(screen.getByRole('region', { name: 'Collegato a questa memoria' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Trovato, non collegato' })).toBeTruthy();
    expect(screen.getAllByText('Per scollegarlo')).toHaveLength(5);
    // the commands are the CLI's: English, whatever the language
    expect(screen.getByText('engramma disconnect cursor').textContent).toBe('engramma disconnect cursor');
  });
});
