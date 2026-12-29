import { defineConfig } from '@playwright/test'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'

if (!process.env.PLAYWRIGHT_BROWSERS_PATH && existsSync('.local/browsers')) {
  process.env.PLAYWRIGHT_BROWSERS_PATH = resolve('.local/browsers')
}
export default defineConfig({
  testDir: 'tests',
  workers: 2,
  timeout: 18000,
  reporter: 'list',
  webServer: {
    command: 'node node_modules/vite/bin/vite.js preview --host 127.0.0.1 --port 1428 --strictPort',
    url: 'http://127.0.0.1:1428',
    reuseExistingServer: false,
  },
  use: {
    viewport: { width: 1080, height: 748 },
    baseURL: 'http://127.0.0.1:1428',
    colorScheme: 'light',
    locale: 'ko-KR',
    timezoneId: 'Asia/Seoul',
    reducedMotion: 'reduce',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'chromium', use: { browserName: 'chromium' } },
    { name: 'webkit', use: { browserName: 'webkit' } },
  ],
})
