const { test, expect } = require('@playwright/test');
async function gateWasm(page) {
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  await page.route('**/*.wasm', async route => { await gate; await route.continue(); });
  return release;
}
async function ready(page) { await expect(page.locator('html')).toHaveAttribute('data-rex-hydrated', 'true'); }
async function api(page, method, ...args) {
  return page.evaluate(async ({ method, args }) => {
    const module = await import(document.querySelector('link[rel="modulepreload"]').href);
    return module[method](...args);
  }, { method, args });
}

test('HTTP returns usable route and layout HTML with JavaScript disabled', async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  const response = await page.goto('http://127.0.0.1:8082/dashboard?initial=7');
  expect(response.status()).toBe(200);
  await expect(page.locator('#dashboard-home')).toBeVisible();
  await expect(page.locator('#root-count')).toHaveText('7');
  await expect(page.locator('#dashboard-layout')).toBeVisible();
  expect(await page.locator('html').getAttribute('data-rex-hydrated')).toBeNull();
  await page.goto('http://127.0.0.1:8082/blog/hello%20server');
  await expect(page.locator('#slug')).toHaveText('hello server');
  await context.close();
});

test('hydration reuses server DOM, restores state and preserves early user edits/focus', async ({ page }) => {
  page.on('pageerror', error => { throw error; });
  const release = await gateWasm(page);
  await page.goto('/dashboard?initial=7', { waitUntil: 'commit' });
  await expect(page.locator('#root-count')).toHaveText('7');
  await page.locator('#root-input').fill('typed before WASM');
  await page.locator('#root-input').focus();
  await page.evaluate(() => {
    window.serverDOM = { document, root: document.querySelector('#root-layout'), header: document.querySelector('header'), sidebar: document.querySelector('#dashboard-sidebar'), page: document.querySelector('#dashboard-home'), text: [...document.querySelector('#root-count').childNodes].find(n => n.nodeType === 3), input: document.querySelector('#root-input') };
  });
  release(); await ready(page);
  expect(await page.evaluate(() => serverDOM.document === document && serverDOM.root === document.querySelector('#root-layout') && serverDOM.header === document.querySelector('header') && serverDOM.sidebar === document.querySelector('#dashboard-sidebar') && serverDOM.page === document.querySelector('#dashboard-home') && serverDOM.input === document.querySelector('#root-input') && serverDOM.text === [...document.querySelector('#root-count').childNodes].find(n => n.nodeType === 3))).toBe(true);
  await expect(page.locator('html')).toHaveAttribute('data-hydration-replaced', '0');
  await expect(page.locator('#root-input')).toHaveValue('typed before WASM');
  await expect(page.locator('#root-input')).toBeFocused();
  await page.locator('#root-increment').click();
  await expect(page.locator('#root-count')).toHaveText('8');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.locator('#settings')).toBeVisible();
  await expect(page.locator('#root-count')).toHaveText('8');
  expect(await page.evaluate(() => serverDOM.document === document && serverDOM.root === document.querySelector('#root-layout'))).toBe(true);
});

test('request state is isolated and inline payload/text cannot inject scripts', async ({ page, request }) => {
  const message = '</script><script>window.__rexXss=true</script>&\u2028';
  const url = `/?initial=9&message=${encodeURIComponent(message)}`;
  const response = await request.get(url);
  expect(response.headers()['content-type']).toContain('text/html');
  expect(response.headers()['cache-control']).toBe('no-store');
  const html = await response.text();
  expect(html).toContain('\\u003c/script');
  expect(html).not.toContain('<script>window.__rexXss');
  await page.goto(url); await ready(page);
  await expect(page.locator('#root-count')).toHaveText('9');
  await expect(page.locator('#server-message')).toHaveText(message);
  expect(await page.evaluate(() => window.__rexXss)).toBeUndefined();
  await page.goto('/'); await ready(page);
  await expect(page.locator('#root-count')).toHaveText('0');
  await expect(page.locator('#server-message')).toHaveText('Shared Rust state');
});

test('tag mismatch recovers only the incompatible subtree', async ({ page }) => {
  const release = await gateWasm(page);
  await page.goto('/dashboard', { waitUntil: 'commit' });
  await expect(page.locator('#dashboard-home')).toBeVisible();
  await page.evaluate(() => {
    window.serverRoot = document.querySelector('#root-layout');
    window.serverSidebar = document.querySelector('#dashboard-sidebar');
    const title = document.querySelector('#dashboard-home h1');
    const wrong = document.createElement('h2'); wrong.innerHTML = title.innerHTML; title.replaceWith(wrong);
    window.wrongTitle = wrong;
  });
  release(); await ready(page);
  await expect(page.locator('#dashboard-home h1')).toHaveText('State stays. Pages change.');
  await expect(page.locator('html')).toHaveAttribute('data-hydration-replaced', '1');
  expect(await page.evaluate(() => serverRoot === document.querySelector('#root-layout') && serverSidebar === document.querySelector('#dashboard-sidebar') && !wrongTitle.isConnected)).toBe(true);
  await page.locator('#dashboard-increment').click();
  await expect(page.locator('#page-shared-count')).toHaveText('1');
});

test('broken protocol boundaries report root recovery and retain transferred state', async ({ page }) => {
  const release = await gateWasm(page);
  await page.goto('/dashboard?initial=6', { waitUntil: 'commit' });
  await expect(page.locator('#root-count')).toHaveText('6');
  await page.evaluate(() => { window.originalRoot = document.querySelector('#root-layout'); document.querySelector('#outlet').lastChild.remove(); });
  release(); await ready(page);
  await expect(page.locator('html')).toHaveAttribute('data-hydration-root-recovered', 'true');
  expect(await page.evaluate(() => originalRoot === document.querySelector('#root-layout'))).toBe(false);
  await expect(page.locator('#root-count')).toHaveText('6');
  await page.locator('#root-increment').click();
  await expect(page.locator('#root-count')).toHaveText('7');
});

test('invalid state schemas/types are rejected without replacing server content', async ({ page }) => {
  for (const mutation of ['version', 'type']) {
    const release = await gateWasm(page);
    await page.goto('/dashboard?initial=5', { waitUntil: 'commit' });
    await expect(page.locator('#root-count')).toHaveText('5');
    await page.evaluate(mutation => {
      window.originalRoot = document.querySelector('#root-layout');
      const script = document.querySelector('#__rex_state'); const state = JSON.parse(script.textContent);
      if (mutation === 'version') state.version = 99; else state.layouts[0].values.count = 'wrong type';
      script.textContent = JSON.stringify(state);
    }, mutation);
    release();
    await expect(page.locator('html')).toHaveAttribute('data-rex-hydration-error', /.+/);
    expect(await page.evaluate(() => originalRoot === document.querySelector('#root-layout'))).toBe(true);
    await expect(page.locator('#root-count')).toHaveText('5');
    await page.unroute('**/*.wasm');
  }
});

test('HTTP statuses, methods, MIME types and public path boundaries are real', async ({ request }) => {
  const missing = await request.get('/not-a-route'); expect(missing.status()).toBe(404); expect(await missing.text()).toContain('id="not-found"');
  expect((await request.post('/')).status()).toBe(405);
  const head = await request.head('/dashboard'); expect(head.status()).toBe(200); expect((await head.body()).length).toBe(0); expect(+head.headers()['content-length']).toBeGreaterThan(0);
  const root = await request.get('/'); const html = await root.text();
  const wasm = html.match(/module_or_path: '([^']+\.wasm)'/)[1];
  const js = html.match(/rel="modulepreload" href="([^"]+)"/)[1];
  const wasmResponse = await request.get(wasm); expect(wasmResponse.headers()['content-type']).toBe('application/wasm');
  expect((await request.get(js)).headers()['content-type']).toContain('text/javascript');
  expect((await request.get('/missing.wasm')).status()).toBe(404);
  expect((await request.get('/..%2f.env')).status()).toBe(403);
});

test('low-level hydration covers text, forms, ownership, cleanup and subsequent patches', async ({ page }) => {
  await page.goto('/'); await ready(page);
  expect(await api(page, 'run_hydration_checks')).toContain('hydration checks passed');
});

test('startup hydration failure preserves SSR and provides a reload recovery path',async({page})=>{
  const release=await gateWasm(page);
  await page.goto('/dashboard?initial=5',{waitUntil:'commit'});await expect(page.locator('#root-count')).toHaveText('5');
  await page.evaluate(()=>{const seed=document.querySelector('#__rex_state');const state=JSON.parse(seed.textContent);state.version=99;seed.textContent=JSON.stringify(state);});
  release();await expect(page.locator('#rex-startup-error')).toBeVisible();await expect(page.locator('#root-count')).toHaveText('5');
  await page.unroute('**/*.wasm');await page.locator('#rex-startup-error a').click();await expect(page.locator('html')).toHaveAttribute('data-rex-hydrated','true');await expect(page.locator('#root-count')).toHaveText('5');
});
