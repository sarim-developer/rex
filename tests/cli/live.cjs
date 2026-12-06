// Run against a CLI-generated app with `rex dev --port 3090` already running.
const { chromium } = require('@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const app = process.env.REX_CLI_APP;
if (!app) throw new Error('set REX_CLI_APP to the generated application directory');
const pageFile = path.join(app, 'src/app/page.rs');
const routeDir = path.join(app, 'src/app/cli-proof');
const original = fs.readFileSync(pageFile, 'utf8');
(async () => {
  const browser = await chromium.launch({executablePath: process.env.REX_TEST_BROWSER});
  try {
    const page = await browser.newPage();
    let loads = 0;
    page.on('load', () => loads++);
    page.on('requestfailed', r => console.log('request failed', r.url(), r.failure()));
    page.on('pageerror', e => console.log('browser error', e.message));
    for (let attempt=0; attempt<120; attempt++) {
      try { if ((await fetch('http://127.0.0.1:3090/')).ok) break; } catch {}
      await new Promise(resolve => setTimeout(resolve, 1000));
    }
    await page.goto('http://127.0.0.1:3090/dashboard?initial=7');
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    assert.equal(await page.locator('#root-count').textContent(), '7');
    await page.locator('#root-increment').click();
    await page.waitForFunction(() => document.querySelector('#root-count').textContent === '8');
    await page.goto('http://127.0.0.1:3090/');
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    await page.waitForTimeout(1000); // establish refresh revision
    const before = loads;
    fs.writeFileSync(pageFile, original.replace('Files become routes.', 'CLI rebuild verified.'));
    await page.getByText('CLI rebuild verified.', {exact: true}).waitFor({timeout: 120000});
    assert.ok(loads > before, 'source edit must refresh browser');
    fs.mkdirSync(routeDir);
    fs.writeFileSync(path.join(routeDir, 'page.rs'), 'use rex::prelude::*;\n#[page]\npub fn Page() -> Element { view! { <h1>"CLI route discovered"</h1> } }\n');
    await page.waitForTimeout(1000);
    await page.waitForFunction(async () => (await fetch('/cli-proof')).status === 200, null, {timeout:120000});
    await page.goto('http://127.0.0.1:3090/cli-proof');
    await page.getByText('CLI route discovered').waitFor();
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    fs.writeFileSync(pageFile, 'this is intentionally invalid Rust');
    await page.waitForTimeout(8000);
    assert.equal((await page.request.get('http://127.0.0.1:3090/cli-proof')).status(), 200);
    fs.writeFileSync(pageFile, original.replace('Files become routes.', 'CLI recovery verified.'));
    await page.waitForFunction(async () => (await (await fetch('/')).text()).includes('CLI recovery verified.'), null, {timeout:120000});
    await page.goto('http://127.0.0.1:3090/');
    await page.getByText('CLI recovery verified.', {exact:true}).waitFor();
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    console.log('PASS: generated SSR/hydration, interactivity, browser refresh, automatic new-route discovery, failed-build availability and recovery');
  } finally {
    fs.writeFileSync(pageFile, original);
    // Only remove the exact test-created file and empty directory.
    if (fs.existsSync(path.join(routeDir,'page.rs'))) fs.unlinkSync(path.join(routeDir,'page.rs'));
    if (fs.existsSync(routeDir)) fs.rmdirSync(routeDir);
    await browser.close();
  }
})().catch(e => { console.error(e); process.exitCode=1; });
