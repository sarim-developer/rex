const { defineConfig } = require('@playwright/test');
module.exports = defineConfig({
  testDir: './tests/browser',
  use: {
    headless: true,
    trace: 'retain-on-failure',
    launchOptions: process.env.REX_TEST_BROWSER ? { executablePath: process.env.REX_TEST_BROWSER } : {},
  },
  projects: [
    { name: 'ssg', testMatch: 'ssg.spec.cjs', use: { baseURL: 'http://127.0.0.1:8083' } },
    { name: 'ssr', testMatch: ['ssr.spec.cjs', 'reactive.spec.cjs'], use: { baseURL: 'http://127.0.0.1:8082' } },
    { name: 'runtime', testMatch: 'runtime.spec.cjs', use: { baseURL: 'http://127.0.0.1:8080' } },
    { name: 'routing', testMatch: ['routing.spec.cjs', 'layouts.spec.cjs'], use: { baseURL: 'http://127.0.0.1:8081' } },
  ],
  webServer: [
    {
      command: 'trunk build --features test-api --dist ../../dist/ssr --skip-version-check --offline true && cargo run --offline --features test-api -- --serve ../../dist/ssr 127.0.0.1:8082',
      cwd: './examples/multipage', url: 'http://127.0.0.1:8082', reuseExistingServer: false, timeout: 120000,
    },
    {
      command: 'python3 tests/browser/ssg_server.py',
      url: 'http://127.0.0.1:8083', reuseExistingServer: false, timeout: 120000,
    },
    {
      command: 'trunk build --features test-api --skip-version-check --offline true && python3 ../../tests/browser/serve.py --port 8080 --directory ../../dist/counter',
      cwd: './examples/counter', url: 'http://127.0.0.1:8080', reuseExistingServer: false, timeout: 120000,
    },
    {
      command: 'trunk build --features test-api --skip-version-check --offline true && python3 ../../tests/browser/serve.py --port 8081 --directory ../../dist/multipage',
      cwd: './examples/multipage', url: 'http://127.0.0.1:8081', reuseExistingServer: false, timeout: 120000,
    },
  ],
});
