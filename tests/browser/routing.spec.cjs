const { test, expect } = require('@playwright/test');

test.beforeEach(async ({ page }) => {
  page.on('pageerror', error => { throw error; });
  await page.goto('/');
  await expect(page.locator('#home')).toBeVisible();
});
async function api(page, method, ...args) {
  return page.evaluate(async ({ method, args }) => {
    const module = document.querySelector('link[rel="modulepreload"]').href;
    const bindings = await import(module);
    return bindings[method](...args);
  }, { method, args });
}

test('internal anchors navigate without replacing the document or reloading WASM', async ({ page }) => {
  let documents = 0;
  page.on('request', request => { if (request.resourceType() === 'document') documents++; });
  await page.evaluate(() => { window.originalDocument = document; window.originalHeader = document.querySelector('header'); });
  await page.getByRole('link', { name: 'Dynamic route →' }).click();
  await expect(page).toHaveURL(/\/blog\/hello-rex$/);
  await expect(page.locator('#slug')).toHaveText('hello-rex');
  await page.getByRole('link', { name: 'About', exact: true }).click();
  await expect(page.locator('#about')).toBeVisible();
  expect(await page.evaluate(() => originalDocument === document && originalHeader === document.querySelector('header'))).toBe(true);
  expect(documents).toBe(0);
  await page.goBack();
  await expect(page.locator('#slug')).toHaveText('hello-rex');
  await page.goForward();
  await expect(page.locator('#about')).toBeVisible();
});

test('generated routes support deep links, refresh, decoded params, query and hash', async ({ page }) => {
  await page.goto('/blog/hello%20rex?q=rust#note');
  await expect(page.locator('#slug')).toHaveText('hello rex');
  await expect(page.locator('#search')).toHaveText('?q=rust');
  await expect(page.locator('#hash')).toHaveText('#note');
  await page.reload();
  await expect(page.locator('#slug')).toHaveText('hello rex');
  await api(page, 'router_push', '/blog/a%2Fb?x=1');
  await expect(page.locator('#slug')).toHaveText('a/b');
  await api(page, 'router_push', '/blog/%E2%9C%93');
  await expect(page.locator('#slug')).toHaveText('✓');
  await api(page, 'router_push', '/blog/%3Cscript%3E');
  await expect(page.locator('#slug')).toHaveText('<script>');
  await expect(page.locator('#slug script')).toHaveCount(0);
});

test('static precedence, nested params, route groups and both catch-all modes work', async ({ page }) => {
  for (const [path, selector, text] of [
    ['/blog/new', '#new h1', 'Static wins.'],
    ['/dashboard/users/42', '#user-id', '42'],
    ['/docs/guide/install', '#segments', 'guide/install'],
    ['/docs', '#not-found h1', '404'],
    ['/files', '#segments', ''],
    ['/files/a/b', '#segments', 'a/b'],
    ['/pricing', '#pricing h1', 'Route groups.'],
    ['/(marketing)/pricing', '#not-found h1', '404'],
  ]) {
    await api(page, 'router_push', path);
    await expect(page.locator(selector)).toHaveText(text);
  }
});

test('push, replace, same-URL no-op, router back and router forward preserve history semantics', async ({ page }) => {
  const initial = await page.evaluate(() => history.length);
  await page.locator('#push-about').click();
  await expect(page.locator('#about')).toBeVisible();
  expect(await page.evaluate(() => history.length)).toBe(initial + 1);
  await api(page, 'router_replace', '/blog/replaced');
  await expect(page.locator('#slug')).toHaveText('replaced');
  expect(await page.evaluate(() => history.length)).toBe(initial + 1);
  await api(page, 'router_push', '/blog/replaced');
  await page.waitForTimeout(50);
  expect(await page.evaluate(() => history.length)).toBe(initial + 1);
  await api(page, 'router_back');
  await expect(page.locator('#home')).toBeVisible();
  await api(page, 'router_forward');
  await expect(page.locator('#slug')).toHaveText('replaced');
});

test('hash navigation scrolls after patching; back and forward restore saved positions', async ({ page }) => {
  await page.getByRole('link', { name: 'Jump to details ↗' }).click();
  await expect(page).toHaveURL(/\/about#details$/);
  await expect(page.locator('#details')).toBeInViewport();
  await page.evaluate(() => window.scrollTo(0, 800));
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(800);
  await api(page, 'router_push', '/');
  await expect(page.locator('#home')).toBeVisible();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  await page.goBack();
  await expect(page.locator('#about')).toBeVisible();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(800);
  await page.goForward();
  await expect(page.locator('#home')).toBeVisible();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
});

test('external, modified, download, non-self, opt-out and unsupported links remain native', async ({ page }) => {
  const outcomes = await page.evaluate(() => {
    const cases = [
      { href: 'https://example.org/' }, { href: 'mailto:hello@example.org' },
      { href: 'tel:123' }, { href: '/about', target: '_blank' },
      { href: '/about', target: '_parent' }, { href: '/about', download: '' },
      { href: '/about', 'data-rex-reload': '' }, { href: '/about', rel: 'external' },
      { href: '/about', ctrlKey: true }, { href: '/about', metaKey: true },
      { href: '/about', shiftKey: true }, { href: '/about', altKey: true },
      { href: '/about', button: 1 },
    ];
    return cases.map(options => {
      const a = document.createElement('a');
      for (const [key, value] of Object.entries(options)) if (!['ctrlKey', 'metaKey', 'shiftKey', 'altKey', 'button'].includes(key)) a.setAttribute(key, value);
      a.textContent = 'native'; document.body.append(a);
      let prevented;
      window.addEventListener('click', e => { prevented = e.defaultPrevented; e.preventDefault(); }, { once: true });
      a.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...options }));
      a.remove(); return prevented;
    });
  });
  expect(outcomes).toEqual(Array(13).fill(false));
  await expect(page.locator('#home')).toBeVisible();
});

test('already prevented clicks do not trigger routing', async ({ page }) => {
  await page.evaluate(() => {
    const link = document.querySelector('nav a[href="/about"]');
    link.addEventListener('click', event => event.preventDefault(), { once: true });
    link.click();
  });
  await expect(page.locator('#home')).toBeVisible();
});

test('modified real click opens a separate tab', async ({ page, context }) => {
  const [tab] = await Promise.all([
    context.waitForEvent('page'),
    page.getByRole('link', { name: 'About', exact: true }).click({ modifiers: ['ControlOrMeta'] }),
  ]);
  await expect(tab.locator('#about')).toBeVisible();
  await expect(page.locator('#home')).toBeVisible();
  await tab.close();
});

test('explicit full-page opt-out really creates a new document', async ({ page }) => {
  await page.evaluate(() => {
    window.oldToken = 'before';
    const link = document.createElement('a'); link.href = '/about';
    link.setAttribute('data-rex-reload', ''); link.id = 'reload'; link.textContent = 'Reload';
    document.querySelector('#home').append(link);
  });
  await page.locator('#reload').click();
  await expect(page.locator('#about')).toBeVisible();
  expect(await page.evaluate(() => window.oldToken)).toBeUndefined();
});

test('relative anchors honor document base URLs', async ({ page }) => {
  await page.evaluate(() => {
    const base = document.createElement('base'); base.href = '/blog/'; document.head.append(base);
    const a = document.createElement('a'); a.href = 'relative'; a.textContent = 'relative'; a.id = 'relative'; document.querySelector('#home').append(a);
  });
  await page.locator('#relative').click();
  await expect(page.locator('#slug')).toHaveText('relative');
});

test('pending navigation coalesces and cannot revive a disposed router; listeners clean up', async ({ page }) => {
  await page.evaluate(async () => {
    const module = await import(document.querySelector('link[rel="modulepreload"]').href);
    module.router_push('/about'); module.router_push('/blog/latest');
  });
  await expect(page.locator('#slug')).toHaveText('latest');
  await page.evaluate(async () => {
    const module = await import(document.querySelector('link[rel="modulepreload"]').href);
    module.router_push('/about'); module.router_dispose();
  });
  await expect(page.locator('#outlet')).toBeEmpty();
  await page.evaluate(() => {
    const link = document.createElement('a'); link.href='/about'; document.body.append(link);
    window.addEventListener('click', e => { window.interceptedAfterDispose = e.defaultPrevented; e.preventDefault(); }, { once: true });
    link.click();
  });
  expect(await page.evaluate(() => window.interceptedAfterDispose)).toBe(false);
  await api(page, 'router_restart');
  await expect(page.locator('#slug')).toHaveText('latest');
  await page.getByRole('link', { name: 'About', exact: true }).click();
  await expect(page.locator('#about')).toBeVisible();
});

test('invalid URLs and History API failure leave the current page intact', async ({ page }) => {
  await expect(api(page, 'router_push', 'https://example.org/')).rejects.toThrow(/ExternalNavigation/);
  await page.evaluate(() => { window.originalPush = history.pushState; history.pushState = () => { throw new Error('blocked'); }; });
  await api(page, 'router_push', '/about');
  await expect.poll(() => api(page, 'router_error')).toContain('blocked');
  await expect(page.locator('#home')).toBeVisible();
  await expect(page).toHaveURL(/\/$/);
  await page.evaluate(() => { history.pushState = window.originalPush; });
  await api(page, 'router_push', '/about');
  await expect(page.locator('#about')).toBeVisible();
});
