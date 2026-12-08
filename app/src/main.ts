// SPDX-License-Identifier: Apache-2.0

// The entry: the language, the theme, the frame — then the way in. The
// session is read once, here: the client comes in and reads what the
// server serves. A failure that is not the end of the session (the
// server gone, an answer that is not the API's) is left on the console:
// the frame keeps its skeleton, and nothing pretends all is well.

import { mount } from 'svelte';
import App from './App.svelte';
import './i18n/lang.svelte'; // the page says its language as soon as it loads
import './theme.css';
import { session } from './session.svelte';

const target = document.getElementById('app');
if (target) mount(App, { target });

session.load().catch((error: unknown) => {
  console.error('the session could not be read', error);
});
