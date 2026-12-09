// SPDX-License-Identifier: Apache-2.0

// The entry: the language, the theme, the frame — then the way in. The
// session is read once, here: the client comes in and reads what the
// server serves. What goes wrong is the store's to say, with its state:
// a session that ended, a server that does not answer — the frame shows
// each of them, and nothing pretends all is well. What reaches the
// console is what is nobody's: a mistake of the app.

import { mount } from 'svelte';
import App from './App.svelte';
import './i18n/lang.svelte'; // the page says its language as soon as it loads
import './theme.css';
import './theme.svelte'; // …and wears its theme
import { session } from './session.svelte';

const target = document.getElementById('app');
if (target) mount(App, { target });

session.load().catch((error: unknown) => {
  console.error('the session could not be read', error);
});
