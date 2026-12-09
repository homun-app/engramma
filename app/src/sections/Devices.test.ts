// SPDX-License-Identifier: Apache-2.0

// Devices, as a person meets them, through the frame and the one fake
// server: the devices of the root, each with the short ids of itself and
// of its transport; the sync of the served cell when it is shared — what
// is caught up and what waits —, and a sentence when it is not; a root
// with no device list says how one starts, with the command of the CLI; a
// read that fails offers «Try again». The names come from the machine:
// they are text.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { apiPath, paths } from '../api/paths';
import type { components } from '../api/schema';
import { setLang } from '../i18n';
import { BIG, DEVICES, EMPTY, HOSTILE, SYNC } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, stubServer } from '../test/server';

type SyncOut = components['schemas']['SyncOut'];

/** The address of the devices — outside the memory. */
const ASKED = (): string => apiPath(paths.devices);

/** A sync with what `of` says different. */
const syncOf = (of: Partial<SyncOut>): SyncOut => ({ ...SYNC, ...of });

/** The devices listed, by name. */
function listed(): (string | null | undefined)[] {
  return Array.from(screen.getByRole('list', { name: 'The devices' }).children).map((row) => row.querySelector('b')?.textContent);
}

describe('Devices', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
  });

  it('the devices of the root are listed, each with the short ids of itself and of its transport', async () => {
    comeIn();
    stubServer(memory({ devices: DEVICES }));
    router.go('/devices');
    render(App);
    await screen.findByRole('list', { name: 'The devices' });

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Devices');
    expect(listed()).toEqual(['laptop', 'phone']);
    const [laptop, phone] = Array.from(screen.getByRole('list', { name: 'The devices' }).children) as HTMLElement[];
    // the ids are the first eight characters, as the engine names them: in code, on the server's side
    expect(within(laptop!).getByText('Device', { selector: 'dt' })).toBeTruthy();
    expect(within(laptop!).getByText('0d0158be').tagName).toBe('CODE');
    expect(within(laptop!).getByText('Transport', { selector: 'dt' })).toBeTruthy();
    expect(within(laptop!).getByText('936aa2f2').tagName).toBe('CODE');
    expect(within(phone!).getByText('c4d5e6f7')).toBeTruthy();
    expect(within(phone!).getByText('1234abcd')).toBeTruthy();
  });

  it('the sync of the served cell says what is caught up and what waits', async () => {
    comeIn();
    stubServer(memory({ devices: DEVICES }));
    router.go('/devices');
    render(App);
    const sync = await screen.findByRole('region', { name: 'The sync of studio' });

    // the six figures the server gives, each under its words
    const facts = Object.fromEntries(
      Array.from(sync.querySelectorAll('dl > div')).map((fact) => [
        fact.querySelector('dt')?.textContent,
        fact.querySelector('dd')?.textContent?.trim(),
      ]),
    );
    expect(facts).toEqual({
      'The last operation the memory holds': '4211',
      'The last operation every device confirmed holding': '4208',
      'Still to reach every device': '3',
      'The newest key this device holds': '2',
      'Events waiting to be sent': '12',
      'Objects waiting for an operation not arrived yet': '0',
    });
    // and what follows from them, in a sentence: what waits, each count in its own words
    expect(sync.querySelector('.stands')?.textContent).toBe(
      '3 operations are still to reach every device. 12 events are not sent yet.',
    );
  });

  it('a memory caught up says so — and a single thing that waits is said in its singular', async () => {
    comeIn();
    stubServer(memory({ devices: { ...DEVICES, sync: syncOf({ pending: 0, unsent: 0, waiting: 1 }) } }));
    router.go('/devices');
    const first = render(App);
    const sync = await screen.findByRole('region', { name: 'The sync of studio' });
    expect(sync.querySelector('.stands')?.textContent).toBe('1 object waits for an operation not arrived yet.');
    first.unmount();

    stubServer(memory({ devices: { ...DEVICES, sync: syncOf({ pending: 0, unsent: 0, waiting: 0 }) } }));
    render(App);
    expect((await screen.findByRole('region', { name: 'The sync of studio' })).querySelector('.stands')?.textContent).toBe(
      'Every device has everything.',
    );
  });

  it('a memory that is not shared says so — with its devices, and without any', async () => {
    // three devices, and a cell nobody shares: no sync is drawn, and the page says why
    comeIn();
    stubServer(memory({ devices: BIG.devices }));
    router.go('/devices');
    const first = render(App);
    await screen.findByRole('list', { name: 'The devices' });
    expect(screen.queryByRole('region', { name: /The sync of/ })).toBeNull();
    expect(screen.getByText('This memory is not shared: nothing syncs with another device.')).toBeTruthy();
    first.unmount();

    stubServer(memory({ devices: EMPTY.devices }));
    render(App);
    expect(await screen.findByText('No device yet')).toBeTruthy();
    expect(screen.getByText('This memory is not shared: nothing syncs with another device.')).toBeTruthy();
    expect(screen.queryByRole('region', { name: /The sync of/ })).toBeNull();
  });

  it('no device yet: the page says how one starts, with the command of the CLI — and nothing is said to be empty before the answer', async () => {
    let release!: () => void;
    const waiting = new Promise<void>((resolve) => {
      release = resolve;
    });
    comeIn();
    const server = stubServer([
      [
        ASKED(),
        async () => {
          await waiting;
          return EMPTY.devices;
        },
      ],
      ...memory(),
    ]);
    router.go('/devices');
    render(App);

    expect(await screen.findByRole('heading', { level: 1 })).toBeTruthy();
    expect(screen.queryByText('No device yet')).toBeNull();
    expect(screen.queryByRole('list', { name: 'The devices' })).toBeNull();

    release();
    expect(await screen.findByText('No device yet')).toBeTruthy();
    expect(screen.getByText('A root without a device list has no devices. To start, run:')).toBeTruthy();
    expect(screen.getByText('engramma devices init').tagName).toBe('CODE');
    expect(screen.queryByRole('list', { name: 'The devices' })).toBeNull();
    expect(server.asked).toEqual([ASKED()]);
  });

  it('the names of the machines are text: nothing is born from them', async () => {
    comeIn();
    stubServer(memory({ devices: { ...DEVICES, devices: [{ name: HOSTILE.tag, device: HOSTILE.braces, transport: HOSTILE.rtl }] } }));
    router.go('/devices');
    const { container } = render(App);
    await screen.findByRole('list', { name: 'The devices' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    expect(screen.getByText(HOSTILE.tag).textContent).toBe(HOSTILE.tag);
    expect(screen.getByText(HOSTILE.braces).tagName).toBe('CODE');
    expect(screen.getByText(HOSTILE.rtl).closest('[dir="auto"]')).toBeTruthy();
    expect(alert).not.toHaveBeenCalled();
    expect(container.querySelector('img, [onerror], [src]')).toBeNull();

    alert.mockRestore();
  });

  it('a failed read offers «Try again»: the same address again, and the focus goes to the title', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [ASKED(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the device list could not be read') : DEVICES)],
      ...memory(),
    ]);
    router.go('/devices');
    render(App);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The devices could not be read.');
    expect(within(said).getByText('the device list could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByText('No device yet')).toBeNull();
    expect(screen.queryByRole('list', { name: 'The devices' })).toBeNull();

    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    expect(await screen.findByRole('list', { name: 'The devices' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(server.asked).toEqual([ASKED(), ASKED()]);
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('in Italian the page speaks Italian, with no reload', async () => {
    comeIn();
    stubServer(memory({ devices: EMPTY.devices }));
    router.go('/devices');
    render(App);
    await screen.findByText('No device yet');

    setLang('it');
    expect(await screen.findByText('Ancora nessun dispositivo')).toBeTruthy();
    expect(screen.getByText('Questa memoria non è condivisa: nulla si sincronizza con un altro dispositivo.')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Dispositivi');
  });
});
