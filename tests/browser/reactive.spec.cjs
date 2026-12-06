const { test, expect }=require('@playwright/test');
test('reactive SSR hydrates; signal updates preserve sibling renders, DOM, input and effects',async({page,request})=>{
  const response=await request.get('/reactivity');
  expect(response.status()).toBe(200);expect(await response.text()).toContain('Reactive Rust');
  await page.goto('/reactivity');await expect(page.locator('html')).toHaveAttribute('data-rex-hydrated','true');
  await expect(page.locator('html')).toHaveAttribute('data-hydration-replaced','0');
  await page.locator('#reactive-input').fill('preserve me');
  await page.evaluate(()=>{window.reactiveNode=document.querySelector('#reactive-input');window.siblingNode=document.querySelector('#reactive-sibling');});
  const renders=await page.locator('#reactive-sibling').getAttribute('data-renders');
  await page.locator('#reactive-increment').click();await expect(page.locator('#reactive-count')).toHaveText('1');await expect(page.locator('#reactive-double')).toHaveText('2');
  await expect(page.locator('#reactive-input')).toHaveValue('preserve me');
  expect(await page.evaluate(()=>window.reactiveNode===document.querySelector('#reactive-input')&&window.siblingNode===document.querySelector('#reactive-sibling'))).toBe(true);
  await expect(page.locator('#reactive-sibling')).toHaveAttribute('data-renders',renders);
  await expect(page.locator('#reactive-counter')).toHaveAttribute('data-effect-saw',/^1:12/);
});
test('typed error boundary retries without resetting sibling state',async({page})=>{
  await page.goto('/reactivity');await page.locator('#reactive-increment').click();await expect(page.locator('#reactive-count')).toHaveText('1');
  await page.locator('#reactive-fail').click();await expect(page.locator('#reactive-error')).toBeVisible();
  await expect(page.locator('#reactive-count')).toHaveText('1');
  await page.locator('#reactive-retry').click();await expect(page.locator('#reactive-success')).toBeVisible();await expect(page.locator('#reactive-count')).toHaveText('1');
});
test('resource loading, failure, retry and latest-result isolation',async({page})=>{
  await page.goto('/reactivity');
  await page.locator('#resource-load').click();await expect(page.locator('#resource-state')).toHaveText('Loading…');await expect(page.locator('#resource-state')).toHaveText('Loaded');
  await page.locator('#resource-fail').click();await expect(page.locator('#resource-state')).toHaveText('Request failed; retry available');
  await page.locator('#resource-load').click();await expect(page.locator('#resource-state')).toHaveText('Loaded');
  await page.locator('#resource-fail').click();await page.locator('#resource-load').click();await expect(page.locator('#resource-state')).toHaveText('Loaded');
});
test('conditional components and route exits dispose state; reentry starts fresh',async({page})=>{
  await page.goto('/reactivity');await page.locator('#reactive-increment').click();await expect(page.locator('#reactive-count')).toHaveText('1');
  await page.locator('#toggle-reactive').click();await expect(page.locator('#reactive-counter')).toHaveCount(0);
  await page.locator('#toggle-reactive').click();await expect(page.locator('#reactive-count')).toHaveText('0');
  await page.locator('#resource-load').click();await page.locator('nav a[href="/about"]').click();await expect(page.locator('#about')).toBeVisible();
  await page.waitForTimeout(250);await page.locator('nav a[href="/reactivity"]').click();await expect(page.locator('#reactive-count')).toHaveText('0');await expect(page.locator('#resource-state')).toHaveText('Idle');
});
test('navigation failure preserves current UI and exposes a working retry',async({page})=>{
  await page.goto('/dashboard');await page.locator('#root-increment').click();await expect(page.locator('#root-count')).toHaveText('1');
  await page.evaluate(()=>{window.savedPush=history.pushState;history.pushState=()=>{throw new Error('simulated browser history failure');};});
  await page.locator('nav a[href="/about"]').click();await expect(page.locator('#rex-navigation-retry')).toBeVisible();await expect(page.locator('#dashboard-home')).toBeVisible();
  await page.evaluate(()=>history.pushState=window.savedPush);
  await page.locator('#rex-navigation-retry').click();await expect(page.locator('#about')).toBeVisible();await expect(page.locator('#root-count')).toHaveText('1');await expect(page.locator('#rex-navigation-retry')).toHaveCount(0);
});
