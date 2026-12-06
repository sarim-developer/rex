// Run after `rex build` and `rex start --port 3092` in a disposable scaffold.
const { chromium } = require('@playwright/test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
(async () => {
  const app = process.env.REX_CLI_APP;
  assert.ok(app, 'set REX_CLI_APP');
  const assets = JSON.parse(fs.readFileSync(path.join(app, 'dist/assets.json')));
  assert.ok(assets.some(a => /-[a-f0-9]+_bg\.wasm$/.test(a.path)));
  assert.ok(assets.some(a => /-[a-f0-9]+\.js$/.test(a.path)));
  assert.ok(assets.every(a => Number.isInteger(a.bytes) && a.bytes > 0));
  const html = await (await fetch('http://127.0.0.1:3092/dashboard?initial=9')).text();
  assert.ok(html.includes('__rex_state'));
  assert.ok(!html.includes('/revision'), 'production must exclude refresh script');
  assert.equal(await (await fetch('http://127.0.0.1:3092/images/proof.txt')).text(), 'REX public asset');
  const browser = await chromium.launch({executablePath:process.env.REX_TEST_BROWSER});
  try {
    const nojs = await browser.newContext({javaScriptEnabled:false});
    const staticPage = await nojs.newPage();
    await staticPage.goto('http://127.0.0.1:3092/dashboard?initial=9');
    assert.equal(await staticPage.locator('#root-count').textContent(), '9');
    await nojs.close();
    const page = await browser.newPage();
    await page.goto('http://127.0.0.1:3092/dashboard?initial=9');
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    assert.equal(await page.locator('html').getAttribute('data-hydration-replaced'), '0');
    await page.locator('#root-increment').click();
    await page.waitForFunction(()=>document.querySelector('#root-count').textContent==='10');
    await page.evaluate(()=>{ window.__cliProductionDocument = 'retained'; });
    await page.locator('a[href="/about"]').first().click();
    await page.waitForURL('**/about');
    assert.equal(await page.evaluate(()=>window.__cliProductionDocument), 'retained');
    console.log('PASS: optimized native SSR, no-JS rendering, hydration, retained SPA document, hashed assets, public assets and production-only document');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
