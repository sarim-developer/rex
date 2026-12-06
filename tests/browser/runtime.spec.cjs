const { test, expect } = require('@playwright/test');

test.beforeEach(async ({ page }) => {
  page.on('pageerror', error => { throw error; });
  await page.addInitScript(() => {
    const add = EventTarget.prototype.addEventListener;
    const remove = EventTarget.prototype.removeEventListener;
    const counts = new WeakMap();
    window.listenerCounts = node => counts.get(node) || { adds: 0, removes: 0 };
    EventTarget.prototype.addEventListener = function (...args) {
      const c = counts.get(this) || { adds: 0, removes: 0 };
      c.adds++; counts.set(this, c);
      return add.apply(this, args);
    };
    EventTarget.prototype.removeEventListener = function (...args) {
      const c = counts.get(this) || { adds: 0, removes: 0 };
      c.removes++; counts.set(this, c);
      return remove.apply(this, args);
    };
  });
  await page.goto('/');
  await expect(page.locator('#counter')).toBeVisible();
});

test('counter updates retain shell, input, text nodes, sibling component and focus', async ({ page }) => {
  await page.locator('#unrelated').fill('preserved');
  await page.locator('#unrelated').focus();
  await page.evaluate(() => {
    window.saved = { doc: document, shell: document.querySelector('#shell'), input: document.querySelector('#unrelated'), count: document.querySelector('#count').firstChild, lab: document.querySelector('#lab') };
    window.mutations = [];
    new MutationObserver(records => window.mutations.push(...records.map(r => ({ type: r.type, id: r.target.parentElement?.id })))).observe(document.querySelector('#app'), { subtree: true, childList: true, characterData: true, attributes: true });
    // Programmatic click leaves focus on the unrelated input.
    document.querySelector('#increment').click();
  });
  await expect(page.locator('#count')).toHaveText('1');
  await expect(page.locator('#counter')).toHaveAttribute('data-renders', '2');
  await expect(page.locator('#lab')).toHaveAttribute('data-renders', '1');
  await expect(page.locator('#unrelated')).toBeFocused();
  expect(await page.evaluate(() => saved.doc === document && saved.shell === document.querySelector('#shell') && saved.input === document.querySelector('#unrelated') && saved.count === document.querySelector('#count').firstChild && saved.lab === document.querySelector('#lab'))).toBe(true);
  expect(await page.evaluate(() => mutations.filter(m => m.type === 'childList'))).toEqual([]);
  await expect(page.locator('#unrelated')).toHaveValue('preserved');
});

test('keyed component ranges move without replacing their inputs or trailing nodes', async ({ page }) => {
  await page.getByLabel('Item alpha').fill('typed state');
  await page.evaluate(() => {
    window.alpha = document.querySelector('[data-key="alpha"]');
    window.alphaInput = alpha.querySelector('input');
    window.alphaTail = document.querySelector('[data-tail="alpha"]');
  });
  await page.locator('#rotate').click();
  await expect(page.locator('[data-key]')).toHaveText(['beta', 'gamma', 'alpha']);
  expect(await page.evaluate(() => alpha === document.querySelector('[data-key="alpha"]') && alphaInput === document.querySelector('[data-key="alpha"] input') && alphaTail === document.querySelector('[data-tail="alpha"]'))).toBe(true);
  await expect(page.getByLabel('Item alpha')).toHaveValue('typed state');
  await page.locator('#insert').click();
  await expect(page.locator('[data-key]')).toHaveText(['beta', 'item-0', 'gamma', 'alpha']);
  await page.locator('#toggle-extra').click();
  await expect(page.locator('#extra-a')).toBeVisible();
  await expect(page.locator('#extra-b')).toBeVisible();
  await page.locator('#toggle-extra').click();
  await expect(page.locator('#fragment')).toBeEmpty();
  // Keep a removed DOM node alive in JavaScript, then prove its Rust listener is detached.
  await page.evaluate(() => alpha.dispatchEvent(new Event('rex-probe')));
  await expect(page.locator('#probes')).toHaveText('1');
  await page.locator('#remove').click();
  await expect(page.locator('[data-key="alpha"]')).toHaveCount(0);
  await page.evaluate(() => alpha.dispatchEvent(new Event('rex-probe')));
  await expect(page.locator('#probes')).toHaveText('1');
  expect(await page.evaluate(() => listenerCounts(alpha))).toEqual({ adds: 1, removes: 1 });
});

test('callback replacement reuses registration; removal and re-addition work exactly once', async ({ page }) => {
  await page.evaluate(() => window.action = document.querySelector('#action'));
  await page.locator('#action').click();
  await expect(page.locator('#hits')).toHaveText('1');
  for (let i = 0; i < 4; i++) await page.locator('#version').click();
  await page.locator('#action').click();
  await expect(page.locator('#hits')).toHaveText('6');
  expect(await page.evaluate(() => listenerCounts(action))).toEqual({ adds: 1, removes: 0 });
  await page.locator('#listening').click();
  await page.locator('#action').click();
  await expect(page.locator('#hits')).toHaveText('6');
  expect(await page.evaluate(() => listenerCounts(action))).toEqual({ adds: 1, removes: 1 });
  await page.locator('#listening').click();
  await page.locator('#action').click();
  await expect(page.locator('#hits')).toHaveText('11');
  expect(await page.evaluate(() => listenerCounts(action))).toEqual({ adds: 2, removes: 1 });
});

test('input payloads update text and removed properties restore native defaults', async ({ page }) => {
  await page.locator('#event-input').fill('Rust input event');
  await expect(page.locator('#echo')).toHaveText('Rust input event');
  await page.locator('#properties').click();
  await expect(page.locator('#property-field')).toHaveValue('property-value');
  await expect(page.locator('#property-field')).toBeDisabled();
  await page.locator('#properties').click();
  await expect(page.locator('#property-field')).toHaveValue('attribute-default');
  await expect(page.locator('#property-field')).toBeEnabled();
});

test('unmount detaches all callbacks; remount starts with fresh state', async ({ page }) => {
  await page.locator('#increment').click();
  await page.evaluate(() => window.oldButton = document.querySelector('#increment'));
  await page.locator('#dispose').click();
  await expect(page.locator('#app')).toBeEmpty();
  expect(await page.evaluate(() => listenerCounts(oldButton))).toEqual({ adds: 1, removes: 1 });
  await page.evaluate(() => oldButton.click());
  await expect(page.locator('#app')).toBeEmpty();
  await page.locator('#remount').click();
  await expect(page.locator('#count')).toHaveText('0');
});

test('empty keyed lists accept rotation and insertion', async ({ page }) => {
  for (let i = 0; i < 3; i++) await page.locator('#remove').click();
  await expect(page.locator('[data-key]')).toHaveCount(0);
  await page.locator('#rotate').click();
  await page.locator('#insert').click();
  await expect(page.locator('[data-key]')).toHaveText(['item-0']);
});

async function runCheck(page, method) {
  return page.evaluate(async method => {
    const module = document.querySelector('link[rel="modulepreload"]').href;
    const bindings = await import(module);
    return bindings[method]();
  }, method);
}

test('real DOM patch contract and exhaustive keyed ranges pass Rust browser checks', async ({ page }) => {
  expect(await runCheck(page, 'run_dom_checks')).toContain('256 real DOM keyed transformations');
});

test('queued local updates coalesce, reject overlaps, recover and cancel after disposal', async ({ page }) => {
  expect(await runCheck(page, 'run_client_checks')).toContain('disposal passed');
});

test('browser event payloads and cancellation controls reach Rust callbacks', async ({ page }) => {
  expect(await runCheck(page, 'run_event_checks')).toContain('stopPropagation passed');
});

test('standalone ReactiveApp batches updates, runs post-DOM effects and disposes queued work',async({page})=>{
  expect(await page.evaluate(()=>window.wasmBindings.reactive_app_checks())).toBe('reactive-app-pass');
});
