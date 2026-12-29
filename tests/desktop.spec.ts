import { test, expect, type Page } from '@playwright/test'
import { type Dashboard, type Rule, type Settings, type Status } from '../src/types'

const at = 1798542000
function fixture(): Dashboard {
  const rule: Rule = {
    monitor: true,
    autoSend: false,
    weekly: false,
    fiveHour: true,
    exhaustedOnly: false,
    recordSuccess: false,
    forgetAfterSend: false,
    message: '',
    executable: '',
  }
  const shared: Status = {
    sample: null,
    error: null,
    lastAttempt: at - 46,
    nextCheck: at + 254,
    pending: false,
    busy: false,
    needsTrust: false,
  }
  return {
    revision: 0,
    settings: {
      language: 'ko',
      interval: 300,
      theme: 'system',
      usageView: { claude: 'used', codex: 'used' },
      paused: false,
      autoUpdate: false,
      wakeForSend: false,
      lidAssist: false,
      updateUrl: '',
      notifications: false,
      services: { claude: { ...rule }, codex: { ...rule, weekly: true } },
    },
    providers: {
      claude: {
        ...shared,
        sample: {
          checkedAt: at - 46,
          version: '2.1.358',
          plan: 'team',
          available: true,
          windows: [
            { period: 'fiveHour', used: 62, resetsAt: at + 7395 },
            { period: 'weekly', used: 33, resetsAt: at + 154800 },
          ],
        },
      },
      codex: {
        ...shared,
        sample: {
          checkedAt: at - 47,
          version: '0.180.0',
          plan: 'pro',
          available: true,
          windows: [{ period: 'weekly', used: 37, resetsAt: at + 315000 }],
        },
      },
    },
    history: [
      {
        id: 4,
        at: at - 37,
        service: 'codex',
        kind: 'sent',
        detail: '새 메시지 전송 완료 · 임시 파일 정리됨',
      },
      { id: 3, at: at - 44, service: 'codex', kind: 'reset', detail: '주간 한도 초기화 확인' },
      { id: 2, at: at - 2818, service: 'claude', kind: 'connected', detail: 'CLI 연결 및 한도 확인' },
      { id: 1, at: at - 2920, service: null, kind: 'settings', detail: '전체 감시 재시작' },
    ],
    version: '1.1.0-beta.1',
    autoStart: false,
    wake: { mac: true, authorized: false, scheduledAt: null, holding: false, failed: false },
    fault: null,
    cleanupWarning: null,
    stopping: false,
    workspace: '/example/Watcher/usage-workspace',
    update: {
      signed: true,
      configured: false,
      lastChecked: null,
      error: null,
      version: null,
      checking: false,
    },
  }
}

async function open(page: Page, initial = fixture()) {
  const errors: string[] = []
  page.on('pageerror', e => errors.push(e.message))
  await page.clock.setFixedTime(new Date(at * 1000))
  await page.addInitScript((state: Dashboard) => {
    let handler: () => void = () => {}
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      __TAURI_INTERNALS__: {
        transformCallback(fn: () => void) {
          handler = fn
          return 1
        },
        async invoke(name: string, args: { settings: Settings; revision: number; enabled: boolean }) {
          switch (name) {
            case 'plugin:event|listen':
              return 1
            case 'plugin:event|unlisten':
              return
            case 'dashboard':
              return JSON.parse(JSON.stringify(state))
            case 'save_settings':
              if (state.revision !== args.revision) throw new Error('stale')
              state.settings = args.settings
              state.revision++
              break
            case 'retry_cleanup':
              state.cleanupWarning = null
              break
            case 'quit_watcher':
              state.stopping = true
              break
            case 'clear_history':
              state.history = []
              break
            case 'connect_claude':
              state.providers.claude.needsTrust = false
              state.providers.claude.error = null
              break
            case 'refresh':
              state.providers.codex.lastAttempt = Math.floor(Date.now() / 1000)
              break
            case 'set_auto_start':
              state.autoStart = args.enabled
              break
            case 'authorize_wake':
              state.wake.authorized = true
              state.wake.scheduledAt = Math.floor(Date.now() / 1000) + 7200
              break
            case 'check_updates':
              state.update.lastChecked = Math.floor(Date.now() / 1000)
              break
            default:
              throw new Error(name)
          }
          handler()
        },
      },
    })
  }, initial)
  await page.goto('/')
  await expect(
    page.getByRole('heading', { name: initial.settings.language === 'ko' ? '대시보드' : 'Dashboard' }),
  ).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  expect(errors).toEqual([])
}

async function capture(page: Page, name: string) {
  const overflow = await page.locator('main').evaluate(el => el.scrollWidth > el.clientWidth + 1)
  expect(overflow).toBe(false)
  if (process.env.WATCHER_SHOTS) {
    await page.screenshot({
      path: '.local/shots/' + test.info().project.name + '-' + name + '.png',
      animations: 'disabled',
    })
  }
}
test('two Claude limits alongside weekly-only Codex, refresh and toggles', async ({ page }) => {
  await open(page)
  await expect(page.getByRole('meter')).toHaveCount(3)
  await expect(page.getByRole('meter', { name: '5시간 사용률' })).toHaveAttribute('aria-valuenow', '62')
  const claude = page.getByRole('region', { name: 'Claude Code' })
  await expect(claude.getByRole('meter', { name: '주간 사용률' })).toHaveAttribute('aria-valuenow', '33')
  await capture(page, 'home')
  await page.getByRole('button', { name: '지금 새로고침' }).click()
  await page.getByRole('button', { name: '일시 정지' }).click()
  await expect(page.getByRole('button', { name: '지금 새로고침' })).toBeDisabled()
  await page.getByRole('button', { name: '감시 재시작' }).click()
  await page.getByRole('switch', { name: 'Claude Code 감시' }).click()
  await expect(page.getByText('감시가 꺼져 있어요')).toBeVisible()
  await page.getByRole('switch', { name: 'Claude Code 감시' }).click()
  await expect(page.getByRole('meter')).toHaveCount(3)
})
test('a missing weekly reading never invents a Claude quota', async ({ page }) => {
  const sample = fixture()
  sample.providers.claude.sample!.windows.pop()
  sample.providers.claude.sample!.available = null
  await open(page, sample)
  const claude = page.getByRole('region', { name: 'Claude Code' })
  await expect(claude.getByRole('meter')).toHaveCount(1)
  await expect(claude.getByRole('meter')).toHaveAccessibleName('5시간 사용률')
  await expect(claude.getByText('주간 한도')).toHaveCount(0)
})
test('both windows at minimum size and in dark mode', async ({ page }) => {
  const sample = fixture()
  sample.providers.codex.sample!.plan = 'plus'
  sample.providers.codex.sample!.windows.unshift({ period: 'fiveHour', used: 86, resetsAt: at + 840 })
  sample.settings.services.codex.autoSend = true
  sample.settings.services.codex.message = 'test'
  await open(page, sample)
  await expect(page.getByRole('meter')).toHaveCount(4)
  await capture(page, 'dual')
  await page.setViewportSize({ width: 830, height: 610 })
  const bars = await page.getByRole('meter').evaluateAll(els =>
    els.map(el => {
      const { y, width } = el.getBoundingClientRect()
      return { y, width, fill: getComputedStyle(el.firstElementChild!).backgroundImage }
    }),
  )
  for (const idx of [0, 1]) {
    expect(bars[idx].y).toBeCloseTo(bars[idx + 2].y, 0)
    expect(Math.abs(bars[idx].width - bars[idx + 2].width)).toBeLessThanOrEqual(1)
    expect(bars[idx].fill).not.toEqual(bars[idx + 2].fill)
  }
  await capture(page, 'minimum')
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.setViewportSize({ width: 1080, height: 748 })
  await capture(page, 'night')
})
test('confirmation and cleanup controls for new messages', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: 'Codex 자동 전송 설정' }).click()
  await page.getByRole('switch', { name: 'Codex 자동 전송' }).click()
  const save = page.getByRole('button', { name: '변경사항 저장' })
  await expect(save).toBeDisabled()
  await page.getByLabel('전송할 메시지').fill('/unsafe')
  await expect(save).toBeDisabled()
  await page.getByLabel('전송할 메시지').fill('확인했습니다')
  await page.getByRole('switch', { name: '한 번만 전송하고 문구 삭제' }).click()
  await page.getByRole('switch', { name: '전송 성공 표시 남기기' }).click()
  await expect(page.getByText('항상 켜짐')).toBeVisible()
  await page.locator('main').evaluate(el => el.scrollTo(0, 0))
  await capture(page, 'rules')
  await save.click()
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.getByRole('button', { name: '켜고 저장' }).click()
  await expect(save).toBeDisabled()
  await page.getByRole('button', { name: '대시보드' }).click()
  await expect(page.getByRole('button', { name: 'Codex 자동 전송 설정' })).toContainText('켜짐')
  await page.getByRole('button', { name: 'Codex 자동 전송 설정' }).click()
  await expect(page.getByLabel('전송할 메시지')).toHaveValue('확인했습니다')
  await expect(page.getByRole('switch', { name: '한 번만 전송하고 문구 삭제' })).toBeChecked()
})
test('log filters, confirmation and clearing', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: '전체 보기' }).click()
  await capture(page, 'history')
  await page.getByLabel('서비스 필터').selectOption('codex')
  await expect(page.getByRole('listitem')).toHaveCount(2)
  await page.getByLabel('기록 검색').fill('전송')
  await expect(page.getByRole('listitem')).toHaveCount(1)
  await page.getByRole('button', { name: '기록 삭제' }).click()
  await page.getByRole('button', { name: '취소' }).click()
  await expect(page.getByRole('listitem')).toHaveCount(1)
  await page.getByRole('button', { name: '기록 삭제' }).click()
  await page.getByRole('dialog').getByRole('button', { name: '기록 삭제' }).click()
  await expect(page.getByRole('listitem')).toHaveCount(0)
})
test('setup, drafts, autostart and theme', async ({ page }) => {
  const initial = fixture()
  Object.assign(initial.providers.claude, {
    sample: null,
    error: '사용량을 읽으려면 Claude Code에 Watcher 전용 폴더를 연결하세요.',
    needsTrust: true,
  })
  initial.history = []
  await open(page, initial)
  await capture(page, 'setup')
  await page.getByRole('button', { name: '폴더 연결' }).click()
  await expect(page.getByRole('dialog')).toContainText('usage-workspace')
  await page.getByRole('button', { name: '취소' }).click()
  await page.getByRole('button', { name: '환경설정' }).click()
  await capture(page, 'preferences')
  await page.getByRole('switch', { name: '로그인 시 자동 시작' }).click()
  await expect(page.getByRole('switch', { name: '로그인 시 자동 시작' })).toBeChecked()
  await page.getByLabel('사용량 조회 간격').selectOption('600')
  await page.getByRole('button', { name: '대시보드' }).click()
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByLabel('화면 테마').selectOption('dark')
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await page.getByRole('button', { name: '대시보드' }).click()
  await expect(page.getByText(/10분 간격/)).toBeVisible()
})

test('cleanup warning pauses sending, safe retry and graceful quit', async ({ page }) => {
  const data = fixture()
  data.cleanupWarning = '전송 임시 폴더의 소유권 또는 잠금 상태를 확인하지 못해 정리를 보류했습니다.'
  data.settings.services.codex.autoSend = true
  data.settings.services.codex.message = 'saved'
  await open(page, data)
  await expect(page.getByRole('button', { name: 'Codex 자동 전송 설정' })).toContainText('일시 정지')
  await page.getByRole('button', { name: '정리 다시 시도' }).click()
  await expect(page.getByRole('button', { name: 'Codex 자동 전송 설정' })).toContainText('켜짐')
  await page.getByRole('button', { name: '환경설정' }).click()
  await page.getByRole('button', { name: '앱 종료' }).click()
  await page.getByRole('button', { name: '취소' }).click()
  await expect(page.getByRole('button', { name: '변경사항 저장' })).toBeInViewport()
  await page.getByRole('button', { name: '앱 종료' }).click()
  await page.getByRole('button', { name: '종료', exact: true }).click()
  await expect(page.getByText('Watcher 종료 준비 중')).toBeVisible()
})

test('message visibility and bottom-of-form controls on a compact display', async ({ page }) => {
  await page.setViewportSize({ width: 830, height: 610 })
  await open(page)
  await page.getByRole('button', { name: '자동 전송', exact: true }).click()
  await page.getByLabel('전송할 메시지').fill('💫 예시 문구')
  await page.getByRole('switch', { name: '한 번만 전송하고 문구 삭제' }).click()
  await page.locator('main').evaluate(el => el.scrollTo(0, el.scrollHeight))
  await expect(page.getByRole('button', { name: '변경사항 저장' })).toBeInViewport()
  await expect(page.getByText('항상 켜짐')).toBeInViewport()
  await capture(page, 'privacy')
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await page.getByRole('button', { name: '활동 기록' }).click()
  await expect(page.getByText('💫 예시 문구')).toHaveCount(0)
})

async function expectEnglish(page: Page) {
  await expect(page.locator('html')).toHaveAttribute('lang', 'en')
  const text = await page.locator('body').innerText()
  expect(text.replaceAll('한국어', '')).not.toMatch(/[가-힣]/)
  await expect(
    page
      .locator('[placeholder],[title],[aria-label]')
      .evaluateAll(nodes =>
        nodes.every(el =>
          ['placeholder', 'title', 'aria-label'].every(
            attr => !/[가-힣]/.test(el.getAttribute(attr) || ''),
          ),
        ),
      ),
  ).resolves.toBe(true)
}

test('switch to English, translate stored history and switch back without changing prompts', async ({
  page,
}) => {
  const state = fixture()
  state.settings.services.codex.message = '기존에 저장한 문구'
  await open(page, state)
  await page.getByRole('button', { name: '환경설정' }).click()
  await page.getByLabel('언어').selectOption('en')
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Changes saved.')).toBeVisible()
  await expectEnglish(page)
  await page.getByRole('button', { name: 'Activity', exact: true }).click()
  await expect(page.getByText('Weekly limit reset')).toBeVisible()
  await expectEnglish(page)
  await page.getByLabel('Search activity').fill('weekly')
  await expect(page.getByRole('listitem')).toHaveCount(1)
  await page.getByRole('button', { name: 'Dashboard' }).click()
  await expect(page.getByRole('meter', { name: '5-hour usage' })).toHaveAttribute('aria-valuenow', '62')
  await expectEnglish(page)
  await page.getByRole('button', { name: 'Codex auto-send settings' }).click()
  await expect(page.getByLabel('Message', { exact: true })).toHaveValue('기존에 저장한 문구')
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByLabel('Language', { exact: true }).selectOption('ko')
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await expect(page.locator('html')).toHaveAttribute('lang', 'ko')
})

test('English documentation screenshots, safety controls and compact mode', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  state.settings.usageView.codex = 'remaining'
  state.providers.codex.sample!.plan = 'plus'
  state.providers.codex.sample!.windows.unshift({ period: 'fiveHour', used: 86, resetsAt: at + 840 })
  state.update.configured = true
  await open(page, state)
  await expectEnglish(page)
  await capture(page, 'english')
  await page.setViewportSize({ width: 830, height: 610 })
  await capture(page, 'english-small')
  await page.setViewportSize({ width: 1080, height: 748 })
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await capture(page, 'english-night')
  await page.getByRole('button', { name: 'Codex auto-send settings' }).click()
  await page.getByRole('switch', { name: 'Codex auto-send' }).click()
  await page.getByLabel('Message', { exact: true }).fill('Please reply with OK.')
  await page.getByRole('switch', { name: 'Send once and clear the message' }).click()
  await page.locator('main').evaluate(el => el.scrollTo(0, el.scrollHeight))
  await expect(page.getByText('Always on')).toBeInViewport()
  await expectEnglish(page)
  await capture(page, 'english-privacy')
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByRole('dialog')).toContainText('count toward your subscription')
  await expectEnglish(page)
  await page.getByRole('button', { name: 'Cancel', exact: true }).click()
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('button', { name: 'Discard changes' }).click()
  await expectEnglish(page)
  await expect(page.getByRole('button', { name: 'Check for updates' })).toBeEnabled()
})

test('English connection warning and trust confirmation', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  state.history = []
  Object.assign(state.providers.claude, {
    sample: null,
    error: '사용량을 읽으려면 Claude Code에 Watcher 전용 폴더를 연결하세요.',
    needsTrust: true,
  })
  Object.assign(state.providers.codex, {
    sample: null,
    error: 'Codex CLI를 찾지 못했습니다. 설치하거나 환경설정에서 경로를 지정하세요.',
  })
  await open(page, state)
  await expectEnglish(page)
  await page.getByRole('button', { name: 'Connect folder' }).click()
  await expect(page.getByRole('dialog')).toContainText('usage-workspace')
  await expectEnglish(page)
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.getByRole('button', { name: 'Connect folder' })).toBeVisible()
})

test('Mac wake requires a separate saved choice and session approval', async ({ page }) => {
  await page.setViewportSize({ width: 830, height: 610 })
  await open(page)
  await page.getByRole('button', { name: '환경설정' }).click()
  const wake = page.getByRole('switch', { name: '한도 초기화 시 깨우기' })
  const lid = page.getByRole('switch', { name: '덮개 닫힘 보조' })
  await expect(wake).not.toBeChecked()
  await expect(lid).toHaveCount(0)
  await wake.click()
  await expect(lid).not.toBeChecked()
  await lid.click()
  const permission = page.getByRole('button', { name: '이번 실행 승인' })
  await expect(permission).toBeDisabled()
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await permission.click()
  await expect(page.getByRole('dialog')).toContainText('관리자 승인')
  await page.keyboard.press('Escape')
  await permission.click()
  await page.getByRole('button', { name: '관리자 승인 요청' }).click()
  await expect(page.getByText(/다음 깨우기 요청/)).toBeVisible()
  await wake.evaluate(b => b.scrollIntoView({ block: 'start' }))
  await capture(page, 'wake-mac')
  await wake.click()
  await wake.click()
  await expect(lid).not.toBeChecked()
})
test('Windows power settings and recovery text do not offer a Mac helper', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  state.settings.wakeForSend = true
  state.wake = { mac: false, authorized: true, scheduledAt: null, holding: false, failed: true }
  await open(page, state)
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(page.getByRole('switch', { name: 'Wake for auto-send' })).toBeChecked()
  await expect(page.getByText(/Fast Startup/)).toBeVisible()
  await expect(page.getByText(/wake request failed/)).toBeVisible()
  await expect(page.getByText(/Closed-lid assist|Allow this session/)).toHaveCount(0)
  await expectEnglish(page)
})

test('independent quota displays update both Codex windows and preserve time and rules', async ({
  page,
}) => {
  const sample = fixture()
  sample.providers.codex.sample!.windows.unshift({ period: 'fiveHour', used: 86, resetsAt: at + 840 })
  await open(page, sample)
  const claude = page.getByRole('region', { name: 'Claude Code' })
  const codex = page.getByRole('region', { name: 'Codex' })
  await claude.getByRole('button', { name: '잔여량', exact: true }).click()
  await expect(claude.getByRole('meter', { name: '5시간 잔여량' })).toHaveAttribute(
    'aria-valuenow',
    '38',
  )
  await expect(claude.getByRole('meter', { name: '주간 잔여량' })).toHaveAttribute('aria-valuenow', '67')
  await expect(codex.getByRole('meter', { name: '5시간 사용률' })).toHaveAttribute('aria-valuenow', '86')
  await expect(claude.getByText('2시간 4분 남음')).toBeVisible()
  await codex.getByRole('button', { name: '잔여량', exact: true }).click()
  await expect(codex.getByRole('meter', { name: '5시간 잔여량' })).toHaveAttribute('aria-valuenow', '14')
  await expect(codex.getByRole('meter', { name: '주간 잔여량' })).toHaveAttribute('aria-valuenow', '63')
  await expect(codex.getByRole('meter').last().locator('div')).toHaveAttribute('style', /63%/)
  await claude.getByRole('button', { name: '사용량', exact: true }).click()
  await expect(claude.getByRole('meter', { name: '5시간 사용률' })).toHaveAttribute(
    'aria-valuenow',
    '62',
  )
  await expect(claude.getByRole('meter', { name: '주간 사용률' })).toHaveAttribute('aria-valuenow', '33')
  await page.getByRole('button', { name: '환경설정' }).click()
  await page.getByRole('button', { name: '대시보드' }).click()
  await expect(codex.getByRole('button', { name: '잔여량', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
  await capture(page, 'quota-ko')
  for (const width of [830, 980, 981, 1080]) {
    await page.setViewportSize({ width, height: 610 })
    await expect(claude.getByRole('heading')).toHaveCount(1)
    expect(
      await claude
        .locator('h2')
        .evaluate(el => el.clientHeight < 30 && el.scrollWidth <= el.clientWidth + 1),
    ).toBeTruthy()
    if (width === 830) await capture(page, 'quota-compact')
  }
})
test('percentage boundaries keep zero and full accurate in English', async ({ page }) => {
  const sample = fixture()
  sample.settings.language = 'en'
  sample.settings.usageView.claude = 'remaining'
  sample.providers.claude.sample!.windows[0].used = 100
  sample.providers.codex.sample!.windows[0].used = 0
  await open(page, sample)
  await expect(page.getByRole('meter', { name: '5-hour remaining quota' })).toHaveAttribute(
    'aria-valuenow',
    '0',
  )
  await page
    .getByRole('group', { name: 'Codex usage display' })
    .getByRole('button', { name: 'Left' })
    .click()
  await expect(
    page.getByRole('region', { name: 'Codex' }).getByRole('meter', { name: 'Weekly remaining quota' }),
  ).toHaveAttribute('aria-valuenow', '100')
  await expectEnglish(page)
})
