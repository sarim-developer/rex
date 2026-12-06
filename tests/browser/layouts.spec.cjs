const { test, expect } = require('@playwright/test');
async function api(page, method, ...args) {
  return page.evaluate(async ({ method, args }) => {
    const module = await import(document.querySelector('link[rel="modulepreload"]').href);
    return module[method](...args);
  }, { method, args });
}
async function go(page, path, visible) {
  await api(page, 'router_push', path);
  await expect(page).toHaveURL(new URL(path, 'http://127.0.0.1:8081').href);
  await expect(page.locator(visible)).toBeVisible();
}
test.beforeEach(async ({ page }) => {
  page.on('pageerror', error => { throw error; });
  await page.goto('/');
  await expect(page.locator('#root-layout')).toBeVisible();
});

test('root and dashboard instances, DOM, inputs and focus survive sibling navigation', async ({ page }) => {
  await go(page, '/dashboard', '#dashboard-home');
  await page.locator('#root-increment').click();
  await expect(page.locator('#root-count')).toHaveText('1');
  await page.locator('#dashboard-increment').click();
  await expect(page.locator('#dashboard-count')).toHaveText('1');
  await page.locator('#root-input').fill('root retained');
  await page.locator('#dashboard-input').fill('sidebar retained');
  await page.locator('#page-input').fill('page only');
  const rootRenders = await page.locator('#root-layout').getAttribute('data-renders');
  const dashboardRenders = await page.locator('#dashboard-layout').getAttribute('data-renders');
  await page.evaluate(() => {
    window.saved = { root: document.querySelector('#root-layout'), dash: document.querySelector('#dashboard-layout'), sidebar: document.querySelector('#dashboard-sidebar'), rootInput: document.querySelector('#root-input'), dashInput: document.querySelector('#dashboard-input') };
    window.sidebarMutations = 0;
    new MutationObserver(records => window.sidebarMutations += records.length).observe(saved.sidebar, { subtree: true, attributes: true, childList: true, characterData: true });
    saved.rootInput.focus();
    document.querySelector('a[href="/dashboard/settings"]').click();
  });
  await expect(page.locator('#settings')).toBeVisible();
  await expect(page.locator('#settings-shared-count')).toHaveText('1');
  await expect(page.locator('#root-input')).toBeFocused();
  await expect(page.locator('#root-input')).toHaveValue('root retained');
  await expect(page.locator('#dashboard-input')).toHaveValue('sidebar retained');
  await expect(page.locator('#page-input')).toHaveValue('settings page');
  expect(await page.evaluate(() => saved.root === document.querySelector('#root-layout') && saved.dash === document.querySelector('#dashboard-layout') && saved.sidebar === document.querySelector('#dashboard-sidebar') && saved.rootInput === document.querySelector('#root-input') && saved.dashInput === document.querySelector('#dashboard-input'))).toBe(true);
  expect(await page.evaluate(() => sidebarMutations)).toBe(0);
  await expect(page.locator('#root-layout')).toHaveAttribute('data-renders', rootRenders);
  await expect(page.locator('#dashboard-layout')).toHaveAttribute('data-renders', dashboardRenders);
  await go(page, '/dashboard', '#dashboard-home');
  await expect(page.locator('#page-input')).toHaveValue('dashboard page');
  await expect(page.locator('#dashboard-count')).toHaveText('1');
});

test('four levels persist between parent and child routes and clean up only the exited suffix', async ({ page }) => {
  await go(page, '/dashboard/users/42', '#user');
  for (const id of ['dashboard', 'users', 'user']) await page.locator(`#${id}-increment`).click();
  await expect(page.locator('#user-count')).toHaveText('1');
  const ids = await page.evaluate(() => Object.fromEntries(['root', 'dashboard', 'users', 'user'].map(id => [id, document.querySelector(`#${id}-layout`).getAttribute('data-instance')])));
  await api(page, 'save_layout_state', 'dashboard/users/[id]/layout.rs');
  await page.evaluate(() => window.oldUserButton = document.querySelector('#user-increment'));
  await go(page, '/dashboard/users/42/activity', '#activity');
  for (const [id, instance] of Object.entries(ids)) await expect(page.locator(`#${id}-layout`)).toHaveAttribute('data-instance', instance);
  await expect(page.locator('#user-count')).toHaveText('1');
  await go(page, '/dashboard/settings', '#settings');
  await expect(page.locator('#dashboard-layout')).toHaveAttribute('data-instance', ids.dashboard);
  await expect(page.locator('#dashboard-count')).toHaveText('1');
  expect(await api(page, 'layout_cleanup_count', 'users')).toBe(1);
  expect(await api(page, 'layout_cleanup_count', 'user')).toBe(1);
  expect(await api(page, 'layout_cleanup_count', 'dashboard')).toBe(0);
  expect(await api(page, 'saved_state_alive')).toBe(false);
  expect(await api(page, 'set_saved_state', 99)).toBe(false);
  await page.evaluate(() => oldUserButton.click());
  await expect(page.locator('#dashboard-count')).toHaveText('1');
});

test('changing a dynamic segment remounts only that layout; Back creates fresh exited state', async ({ page }) => {
  await go(page, '/dashboard/users/42', '#user');
  await page.locator('#users-increment').click();
  await page.locator('#user-increment').click();
  await expect(page.locator('#user-count')).toHaveText('1');
  const originalUser = await page.locator('#user-layout').getAttribute('data-instance');
  const users = await page.locator('#users-layout').getAttribute('data-instance');
  await go(page, '/dashboard/users/43', '#user');
  await expect(page.locator('#user-layout')).toHaveAttribute('data-user', '43');
  await expect(page.locator('#user-layout')).not.toHaveAttribute('data-instance', originalUser);
  await expect(page.locator('#users-layout')).toHaveAttribute('data-instance', users);
  await expect(page.locator('#users-count')).toHaveText('1');
  await expect(page.locator('#user-count')).toHaveText('0');
  expect(await api(page, 'layout_cleanup_count', 'user')).toBe(1);
  await page.goBack();
  await expect(page.locator('#user-layout')).toHaveAttribute('data-user', '42');
  await expect(page.locator('#user-count')).toHaveText('0');
  await expect(page.locator('#user-layout')).not.toHaveAttribute('data-instance', originalUser);
});

test('shared state updates refresh its layout and consuming page without resetting local DOM', async ({ page }) => {
  await go(page, '/dashboard', '#dashboard-home');
  await page.locator('#page-input').fill('keep this');
  const rootRenders = await page.locator('#root-layout').getAttribute('data-renders');
  await page.evaluate(() => window.pageNode = document.querySelector('#dashboard-home'));
  await page.locator('#page-increment').click();
  await expect(page.locator('#dashboard-count')).toHaveText('1');
  await expect(page.locator('#page-shared-count')).toHaveText('1');
  await expect(page.locator('#page-input')).toHaveValue('keep this');
  await expect(page.locator('#root-layout')).toHaveAttribute('data-renders', rootRenders);
  expect(await page.evaluate(() => pageNode === document.querySelector('#dashboard-home'))).toBe(true);
  await page.locator('#root-increment').click();
  await expect(page.locator('#sidebar-root-count')).toHaveText('1');
  await expect(page.locator('#page-shared-count')).toHaveText('1');
});

test('non-reading pages and child layouts do not render on unrelated ancestor state updates', async ({ page }) => {
  await go(page, '/dashboard/users/42/activity', '#activity');
  const activity = await page.locator('#activity').getAttribute('data-renders');
  const user = await page.locator('#user-layout').getAttribute('data-renders');
  const dashboard = await page.locator('#dashboard-layout').getAttribute('data-renders');
  await page.locator('#users-increment').click();
  await expect(page.locator('#users-count')).toHaveText('1');
  await expect(page.locator('#activity')).toHaveAttribute('data-renders', activity);
  await expect(page.locator('#user-layout')).toHaveAttribute('data-renders', user);
  await expect(page.locator('#dashboard-layout')).toHaveAttribute('data-renders', dashboard);
  await page.locator('#root-increment').click();
  await expect(page.locator('#sidebar-root-count')).toHaveText('1');
  await expect(page.locator('#activity')).toHaveAttribute('data-renders', activity);
  await expect(page.locator('#user-layout')).toHaveAttribute('data-renders', user);
});

test('groups and not-found transitions preserve root state while leaving branch state behind', async ({ page }) => {
  await page.locator('#root-increment').click();
  await expect(page.locator('#root-count')).toHaveText('1');
  const root = await page.locator('#root-layout').getAttribute('data-instance');
  await go(page, '/pricing', '#pricing');
  await page.locator('#marketing-increment').click();
  await expect(page.locator('#marketing-count')).toHaveText('1');
  await go(page, '/missing', '#not-found');
  await expect(page.locator('#root-layout')).toHaveAttribute('data-instance', root);
  await expect(page.locator('#root-count')).toHaveText('1');
  expect(await api(page, 'layout_cleanup_count', 'marketing')).toBe(1);
  await go(page, '/pricing', '#pricing');
  await expect(page.locator('#marketing-count')).toHaveText('0');
});

test('query/hash and equivalent decoded params keep layout identity', async ({ page }) => {
  await go(page, '/dashboard/users/42', '#user');
  await page.locator('#user-increment').click();
  await expect(page.locator('#user-count')).toHaveText('1');
  const identity = await page.locator('#user-layout').getAttribute('data-instance');
  await page.locator('#user-page-input').fill('same page');
  await go(page, '/dashboard/users/42?tab=a#none', '#user');
  await expect(page.locator('#user-page-input')).toHaveValue('same page');
  await expect(page.locator('#user-layout')).toHaveAttribute('data-instance', identity);
  await go(page, '/dashboard/users/%34%32', '#user');
  await expect(page.locator('#user-layout')).toHaveAttribute('data-instance', identity);
  await expect(page.locator('#user-count')).toHaveText('1');
  await expect(page.locator('#user-page-input')).toHaveValue('user page');
});

test('failed navigation does not dispose active shared scopes', async ({ page }) => {
  await go(page, '/dashboard', '#dashboard-home');
  await page.locator('#dashboard-increment').click();
  await expect(page.locator('#dashboard-count')).toHaveText('1');
  const identity = await page.locator('#dashboard-layout').getAttribute('data-instance');
  await page.evaluate(() => { window.push = history.pushState; history.pushState = () => { throw new Error('blocked layout transition'); }; });
  await api(page, 'router_push', '/pricing');
  await expect.poll(() => api(page, 'router_error')).toContain('blocked layout transition');
  await expect(page.locator('#dashboard-layout')).toHaveAttribute('data-instance', identity);
  expect(await api(page, 'layout_cleanup_count', 'dashboard')).toBe(0);
  expect(await api(page, 'layout_cleanup_count', 'marketing')).toBe(1);
  await page.evaluate(() => history.pushState = window.push);
  await go(page, '/dashboard/settings', '#settings');
  await expect(page.locator('#dashboard-count')).toHaveText('1');
});

test('router disposal releases the entire layout tree exactly once', async ({ page }) => {
  await go(page, '/dashboard/users/42/activity', '#activity');
  await api(page, 'save_layout_state', 'layout.rs');
  await page.evaluate(() => window.rootButton = document.querySelector('#root-increment'));
  await api(page, 'router_dispose');
  await expect(page.locator('#outlet')).toBeEmpty();
  for (const name of ['root', 'dashboard', 'users', 'user']) expect(await api(page, 'layout_cleanup_count', name)).toBe(1);
  expect(await api(page, 'saved_state_alive')).toBe(false);
  await page.evaluate(() => rootButton.click());
  await api(page, 'router_restart');
  await expect(page.locator('#activity')).toBeVisible();
  await expect(page.locator('#root-count')).toHaveText('0');
});
