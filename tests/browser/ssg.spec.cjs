const { test, expect } = require('@playwright/test');

test('exported HTML is readable with JavaScript disabled and no SSR service', async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  const response = await page.goto('http://127.0.0.1:8083/dashboard');
  expect(response.status()).toBe(200);
  await expect(page.locator('#dashboard-home')).toBeVisible();
  await expect(page.locator('#root-count')).toHaveText('0');
  await context.close();
});

test('exported pages hydrate and then navigate using the REX router', async ({ page }) => {
  page.on('pageerror', error => { throw error; });
  await page.goto('/dashboard');
  await expect(page.locator('html')).toHaveAttribute('data-rex-hydrated', 'true');
  await expect(page.locator('html')).toHaveAttribute('data-hydration-replaced', '0');
  await page.locator('#dashboard-increment').click();
  await expect(page.locator('#page-shared-count')).toHaveText('1');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.locator('#settings')).toBeVisible();
  await expect(page.locator('#dashboard-count')).toHaveText('1');
});
