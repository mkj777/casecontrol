import { defineConfig, devices } from '@playwright/test'

const port = Number(process.env.PORT ?? 4173)
const baseURL = process.env.SITE ?? `http://localhost:${port}`
// a graphics card is not needed: Chromium calculates WebGL itself
const chromium = { launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] } }

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : 4,
  reporter: [['list']],
  use: { baseURL, trace: 'retain-on-failure' },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, ...chromium } },
    { name: 'phone', use: { ...devices['Pixel 7'], ...chromium } },
    // Safari's engine, for what differs there; its 3D is not tried
    { name: 'iphone', use: devices['iPhone 15'], testMatch: /(panel|content)\.spec/ },
  ],
  ...(process.env.SITE
    ? {}
    : { webServer: { command: 'node scripts/serve.mjs', url: baseURL, env: { PORT: String(port) }, reuseExistingServer: !process.env.CI } }),
})
