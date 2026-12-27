import { defineConfig, devices } from '@playwright/test'

const port = Number(process.env.PORT ?? 4173)
const baseURL = process.env.SITE ?? `http://localhost:${port}`
const desktop = { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } }
const phone = devices['Pixel 7']
// The 3D desk. CI has no graphics card, there Chromium calculates WebGL on the processor. At a desk that would take the
// whole computer from the person who works on it, so there the graphics card does it, still without a window.
const webgl = process.env.CI
  ? { launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] } }
  : {
      channel: 'chromium',
      launchOptions: {
        args: [
          '--enable-gpu',
          '--ignore-gpu-blocklist',
          ...(process.platform === 'win32' ? ['--use-angle=d3d11'] : []),
        ],
      },
    }

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  // two 3D desks at once would keep each other from starting where there is no graphics card
  workers: 1,
  reporter: [['list']],
  use: { baseURL, trace: 'retain-on-failure' },
  projects: [
    { name: 'desktop', use: desktop, testIgnore: /desk\.spec/ },
    { name: 'phone', use: phone, testIgnore: /desk\.spec/ },
    { name: 'desk', use: { ...desktop, ...webgl }, testMatch: /desk\.spec/ },
    { name: 'desk on a phone', use: { ...phone, ...webgl }, testMatch: /desk\.spec/ },
    // Safari's engine, for what differs there; its 3D is not tried
    { name: 'iphone', use: devices['iPhone 15'], testMatch: /(panel|content)\.spec/ },
  ],
  ...(process.env.SITE
    ? {}
    : {
        webServer: {
          command: 'node scripts/serve.mjs',
          url: baseURL,
          env: { PORT: String(port) },
          reuseExistingServer: !process.env.CI,
        },
      }),
})
