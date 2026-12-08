<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The sign of Engramma — the shape with the closed eyes — as the lockup
     of the brand draws it, alone: the rail is too narrow for the word.
     The colours come from the theme; nothing here is a style of the page. -->

<script lang="ts">
  import { t } from '../i18n';
</script>

<svg class="mark" viewBox="10 10 80 80" role="img" aria-label={t('app.name')}>
  <path
    class="shape"
    d="M50 12C74 10 90 28 88 52C86 76 70 90 48 88C26 86 10 72 12 50C14 28 28 14 50 12Z"
  />
  <path class="eyes" d="M33 50Q39.5 58 46 50M54 50Q60.5 58 67 50" />
</svg>

<style>
  .mark {
    display: block;
    width: 26px;
    height: 26px;
  }
  .shape {
    fill: var(--blue);
  }
  .eyes {
    fill: none;
    stroke: var(--side-bright);
    stroke-width: 5;
    stroke-linecap: round;
  }
</style>
