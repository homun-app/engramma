// Test harness only. Use a fresh Chrome profile and stay on the lab origin.
const { chromium } = require('playwright');
const fs = require('node:fs');

(async () => {
  const browser = await chromium.launch({ channel: 'chrome', args: ['--disable-background-networking'] });
  try {
    const page = await browser.newPage({ locale: 'it-IT' });
    const url = fs.readFileSync(process.argv[2], 'utf8').match(/serve: (http:\/\/127\.0\.0\.1:\S+)/)[1];
    await page.route('**/*', route => new URL(route.request().url()).origin === new URL(url).origin
      ? route.continue() : route.abort());
    await page.goto(url);
    await page.getByRole('link', { name: /Documenti|Documents/ }).first().click();
    await page.getByText('misto.pdf', { exact: true }).first().click();
    await page.locator('canvas').first().waitFor();
    await page.waitForTimeout(1200);
    fs.writeFileSync('ready', '');
    for (let i = 0; i < 600 && !fs.existsSync('done'); i++) await page.waitForTimeout(100);
  } finally {
    await browser.close();
  }
})();
