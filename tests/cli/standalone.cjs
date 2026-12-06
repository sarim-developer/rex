const { chromium }=require('@playwright/test');
const assert=require('node:assert/strict');
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.REX_TEST_BROWSER});
  try {
    const page=await browser.newPage();
    await page.goto('http://127.0.0.1:3093/dashboard?initial=9');
    await page.locator('html[data-rex-hydrated="true"]').waitFor();
    assert.equal(await page.locator('#root-count').textContent(),'9');
    await page.locator('#root-increment').click();
    await page.waitForFunction(()=>document.querySelector('#root-count').textContent==='10');
    await page.locator('a[href="/about"]').first().click();
    await page.waitForURL('**/about');
    assert.equal(await page.locator('#root-count').textContent(),'10');
    console.log('PASS: relocated standalone server hydrates, updates and preserves shared layout state during SPA navigation');
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});
