import { test, expect, type Page } from '@playwright/test'
import { type Dashboard, type Rule, type Service, type Settings, type Status } from '../src/types'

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
      wakeOnlyOnAc: true,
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
    version: '1.1.3',
    platform: 'macos',
    autoStart: false,
    wake: {
      mac: true,
      authorized: false,
      scheduledAt: null,
      powerSource: null,
      waitingForAc: false,
      failed: false,
    },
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
    let finish: ((success: boolean) => void) | undefined
    // Supply native status changes independently of the form under test.
    window.addEventListener('test:wake', event => {
      state.wake = (event as CustomEvent<Dashboard['wake']>).detail
      handler()
    })
    window.addEventListener('test:claudeStatus', event => {
      Object.assign(state.providers.claude, (event as CustomEvent<Partial<Status>>).detail)
      handler()
    })
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      __TAURI_INTERNALS__: {
        transformCallback(fn: () => void) {
          handler = fn
          return 1
        },
        async invoke(
          name: string,
          args: {
            settings: Settings
            revision: number
            enabled: boolean
            service: Service
            install?: boolean
            executable?: string | null
            installVersion?: string | null
            page?: string
          },
        ) {
          switch (name) {
            case 'plugin:event|listen':
              return 1
            case 'plugin:event|unlisten':
              return
            case 'dashboard':
              return JSON.parse(JSON.stringify(state))
            case 'show_claude_tool':
              if (state.providers.claude.connection !== 'setup') throw new Error('bad setup')
              document.body.dataset.folder = 'shown'
              return
            case 'open_claude_setup':
              if (
                state.providers.claude.connection !== 'setup' ||
                args.revision !== state.revision ||
                args.executable !== '/example/bin/claude'
              )
                throw new Error('stale setup request')
              document.body.dataset.setup = 'opened'
              return
            case 'connection_help':
              if (!args.page || !/^(claude|codex)(Terms|Usage)$/.test(args.page))
                throw new Error('invalid link')
              document.body.dataset.guide = args.page
              return
            case 'preview_connection': {
              const installed = state.providers[args.service].connection !== 'missing'
              return {
                service: args.service,
                revision: state.revision,
                executable: installed ? '/example/bin/' + args.service : null,
                version: installed ? null : args.service === 'codex' ? '0.180.0' : '2.1.358',
                bytes: installed ? null : args.service === 'codex' ? 147801584 : 160566728,
                resuming: state.settings.services[args.service].autoSend,
              }
            }
            case 'connect_service': {
              document.body.dataset.connection = args.service
              const p = state.providers[args.service]
              if (
                state.connection ||
                state.revision !== args.revision ||
                (p.connection === 'missing'
                  ? !args.installVersion || args.executable !== null
                  : !args.executable)
              )
                throw new Error('bad consent')
              state.connection = {
                service: args.service,
                stage: args.installVersion ? 'downloading' : 'signingIn',
                percent: args.installVersion ? 25 : null,
              }
              p.busy = true
              handler()
              const ok = await new Promise<boolean>(resolve => {
                finish = resolve
                window.addEventListener(
                  'watcher:mock-browser',
                  () => {
                    state.connection = { service: args.service, stage: 'signingIn', percent: null }
                    handler()
                  },
                  { once: true },
                )
                window.addEventListener('watcher:mock-approved', () => resolve(true), { once: true })
              })
              p.busy = false
              state.connection = null
              if (!ok) {
                handler()
                throw '연결을 취소했습니다.'
              }
              p.error = null
              p.connection = null
              p.sample = {
                plan: 'pro',
                version: '0.180.0',
                available: true,
                checkedAt: Math.floor(Date.now() / 1000),
                windows: [{ period: 'weekly', used: 42, resetsAt: null }],
              }
              break
            }
            case 'cancel_connection':
              finish?.(false)
              return
            case 'save_settings':
              if (state.revision !== args.revision) throw new Error('stale')
              state.settings = args.settings
              if (state.settings.wakeForSend) state.wake.powerSource ??= 'external'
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
              if (args.service === 'claude') {
                document.body.dataset.checked = 'claude'
                const claude = state.providers.claude
                if (claude.claudeIssue === 'SIGNED_OUT') {
                  claude.connection = 'setup'
                  claude.claudeIssue = 'SETUP'
                  claude.error = 'Claude Code에서 초기 설정을 완료한 뒤 다시 확인하세요.'
                } else if (document.body.dataset.setup === 'opened') {
                  claude.connection = 'trust'
                  claude.claudeIssue = 'TRUST'
                  claude.needsTrust = true
                  claude.error = '사용량을 읽으려면 Claude Code에 Watcher 전용 폴더를 연결하세요.'
                }
                break
              }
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
              if (args.install === false) {
                document.body.dataset.updateCheck = 'checked'
                state.update.version = document.body.dataset.availableVersion ?? null
              } else if (args.install === true) {
                document.body.dataset.updateInstall = 'requested'
              } else {
                throw new Error('missing update intent')
              }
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

for (const language of ['ko', 'en'] as const) {
  test(`idle Claude shows one first-use hint and the real weekly countdown in ${language}`, async ({
    page,
  }) => {
    const state = fixture()
    state.settings.language = language
    state.settings.services.claude.autoSend = true
    state.settings.services.claude.message = 'test'
    const sample = state.providers.claude.sample!
    sample.windows = [
      { period: 'fiveHour', used: 0, resetsAt: null },
      { period: 'weekly', used: 15, resetsAt: at + 190800 },
    ]
    if (language === 'en') state.settings.usageView.claude = 'remaining'
    await open(page, state)
    const card = page.getByRole('region', { name: 'Claude Code' })
    const notes = card.locator('.bar-note')
    await expect(notes.first()).toContainText(
      language === 'ko' ? '첫 요청 대기 중' : 'Waiting for first use',
    )
    const checked = notes.first().locator('time')
    await expect(checked).toHaveText(language === 'ko' ? '19:59:14 조회 완료' : 'Checked 19:59:14')
    await expect(checked).toHaveAttribute('datetime', new Date(sample.checkedAt * 1000).toISOString())
    await expect(notes.last()).toContainText(language === 'ko' ? '남음' : 'left')
    await expect(card.getByRole('meter').first()).toHaveAttribute(
      'aria-valuenow',
      language === 'ko' ? '0' : '100',
    )
    await capture(page, 'claude-idle-' + language)
    await page.setViewportSize({ width: 830, height: 610 })
    await expect(notes.first()).toBeVisible()
    expect(await notes.first().evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true)
    await capture(page, 'claude-idle-compact-' + language)
  })
}

test('an idle Claude clock follows successful Claude reads even when the readings are identical', async ({
  page,
}) => {
  const state = fixture()
  const sample = state.providers.claude.sample!
  sample.windows[0] = { period: 'fiveHour', used: 0, resetsAt: null }
  sample.checkedAt = at - 305
  state.providers.claude.lastAttempt = at - 305
  state.providers.codex.lastAttempt = at - 20
  await open(page, state)
  const card = page.getByRole('region', { name: 'Claude Code' })
  const stamp = card.locator('.bar-note time')
  await expect(stamp).toHaveText('19:54:55 조회 완료')
  const update = (detail: Partial<Status>) =>
    page.evaluate(value => {
      window.dispatchEvent(new CustomEvent('test:claudeStatus', { detail: value }))
    }, detail)
  await update({ busy: true, lastAttempt: at - 5 })
  await expect(stamp).toHaveText('19:54:55 조회 완료')
  await update({ busy: false, sample: { ...sample, checkedAt: at - 2 } })
  await expect(stamp).toHaveText('19:59:58 조회 완료')
  await update({ error: '연결 오류', lastAttempt: at })
  await expect(stamp).toHaveCount(0)
  await expect(card.getByText(/첫 요청 대기/)).toHaveCount(0)
  await update({ error: null, sample: { ...sample, checkedAt: at - 86400 } })
  await expect(stamp).toHaveText('12월 28일 20:00 조회 완료')
  await update({
    sample: {
      ...sample,
      checkedAt: at,
      windows: [{ period: 'fiveHour', used: 0, resetsAt: at + 3600 }, sample.windows[1]],
    },
  })
  await expect(stamp).toHaveCount(0)
  await expect(card.locator('.bar-note').first()).toContainText('1시간 남음')
})

test('a timer at zero still counts down and does not show the idle state', async ({ page }) => {
  const state = fixture()
  state.providers.claude.sample!.windows[0] = { period: 'fiveHour', used: 0, resetsAt: at + 3600 }
  state.providers.codex.sample!.windows.unshift({ period: 'fiveHour', used: 0, resetsAt: null })
  await open(page, state)
  const claude = page.getByRole('region', { name: 'Claude Code' })
  await expect(claude.locator('.bar-note').first()).toContainText('1시간 남음')
  await expect(page.getByText(/첫 요청 대기/)).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Codex' }).locator('.bar-note').first()).toHaveText(
    '초기화 시각 미정',
  )
})

test('an idle timer with a pending send explains that verification is in progress', async ({ page }) => {
  const state = fixture()
  state.providers.claude.sample!.windows[0] = { period: 'fiveHour', used: 0, resetsAt: null }
  state.providers.claude.pending = true
  state.settings.services.claude.autoSend = true
  await open(page, state)
  const card = page.getByRole('region', { name: 'Claude Code' })
  await expect(card.getByText(/첫 요청 대기/)).toHaveCount(0)
  await expect(card.getByText(/초기화 감지/)).toBeVisible()
  await expect(card.locator('.bar-note').first()).toHaveText('초기화 시각 미정')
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

test('detect a signed update in a running app and keep installation opt-in', async ({ page }) => {
  const state = fixture()
  const latest = state.version
  state.version = '1.0.1'
  state.update.configured = true
  state.settings.autoUpdate = true
  await open(page, state)
  await page.locator('body').evaluate((el, v) => (el.dataset.availableVersion = v), latest)
  const settings = page.getByRole('button', { name: '환경설정', exact: true })
  await settings.click()
  await expect(page.getByText('Watcher 1.0.1', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: '업데이트 확인' }).click()
  const body = page.locator('body')
  await expect(body).toHaveAttribute('data-update-check', 'checked')
  const prompt = page.getByText(`새 버전 ${latest}을 설치할 수 있습니다.`)
  await expect(prompt).toBeVisible()
  await expect(settings.locator('.tiny-dot')).toBeVisible()
  const install = page.getByRole('button', { name: '설치', exact: true })
  await install.click()
  await page.getByRole('button', { name: '취소', exact: true }).click()
  await expect(body).not.toHaveAttribute('data-update-install')
  await expect(prompt).toBeVisible()
  await install.click()
  await page.getByRole('button', { name: '설치 및 재시작' }).click()
  await expect(body).toHaveAttribute('data-update-install', 'requested')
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
  const wake = page.getByRole('switch', { name: '한도 초기화 시 컴퓨터 깨우기' })
  const ac = page.getByRole('switch', { name: '전원 어댑터 연결 시에만 깨우기' })
  await expect(wake).not.toBeChecked()
  await expect(ac).toHaveCount(0)
  await expect(page.getByText(/복귀 후 첫 조회에서.*바로 한 번/)).toBeVisible()
  await wake.click()
  await expect(ac).toBeChecked()
  await expect(page.getByText(/잠든 뒤 전원을 분리/)).toBeVisible()
  await expect(page.getByText(/덮개 닫힘 보조|절전 방지를 요청/)).toHaveCount(0)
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
  await expect(page.getByText('외부 전원 연결됨')).toBeVisible()
  await ac.click()
  await expect(page.getByText(/전원 상태를 알 수 없어도/)).toBeVisible()
  await expect(page.getByText(/변경사항을 먼저 저장/)).toBeVisible()
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await wake.click()
  await expect(ac).toHaveCount(0)
  await wake.click()
  await expect(ac).not.toBeChecked()
})
test('Windows power settings and recovery text do not offer a Mac helper', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  state.settings.wakeForSend = true
  state.wake = {
    mac: false,
    authorized: true,
    scheduledAt: null,
    powerSource: 'unknown',
    waitingForAc: true,
    failed: true,
  }
  await open(page, state)
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  await expect(page.getByRole('switch', { name: 'Wake computer when a limit resets' })).toBeChecked()
  await expect(page.getByRole('switch', { name: 'Wake only on external power' })).toBeChecked()
  await expect(page.getByText('Power source unknown')).toBeVisible()
  await expect(page.getByText(/Fast Startup/)).toBeVisible()
  await expect(page.getByText(/first check after wake.*sends once/)).toBeVisible()
  await expect(page.getByText(/wake request failed/)).toBeVisible()
  await expect(page.getByText(/Closed-lid assist|Allow this session/)).toHaveCount(0)
  await expectEnglish(page)
})

async function updateWake(page: Page, status: Dashboard['wake']) {
  await page.evaluate(detail => {
    window.dispatchEvent(new CustomEvent('test:wake', { detail }))
  }, status)
}

test('Windows shows changing power, suspension and a newly requested wake while settings stay open', async ({
  page,
}) => {
  const state = fixture()
  state.platform = 'windows'
  state.settings.language = 'en'
  state.settings.theme = 'dark'
  state.settings.wakeForSend = true
  state.settings.services.codex.autoSend = true
  state.settings.services.codex.message = 'saved'
  state.wake = {
    mac: false,
    authorized: true,
    powerSource: 'external',
    waitingForAc: false,
    scheduledAt: at + 905,
    failed: false,
  }
  await page.setViewportSize({ width: 830, height: 610 })
  await open(page, state)
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  const ac = page.getByRole('switch', { name: 'Wake only on external power' })
  await expect(ac).toBeChecked()
  await expect(page.getByText('External power', { exact: true })).toBeVisible()
  await expect(page.getByText(/Wake requested for/)).toBeVisible()
  const battery = {
    ...state.wake,
    powerSource: 'battery' as const,
    waitingForAc: true,
    scheduledAt: null,
  }
  await updateWake(page, battery)
  await expect(page.getByText('On battery', { exact: true })).toBeVisible()
  await expect(page.getByText(/Scheduling is paused/)).toBeVisible()
  await expect(page.getByText(/Wake requested for/)).toHaveCount(0)
  await ac.evaluate(b => b.scrollIntoView({ block: 'center' }))
  await capture(page, 'wake-win-battery')
  await updateWake(page, { ...battery, powerSource: 'unknown' })
  await expect(page.getByText('Power source unknown')).toBeVisible()
  await expect(page.getByText(/Scheduling is paused/)).toBeVisible()
  await updateWake(page, { ...state.wake, scheduledAt: at + 1205 })
  await expect(page.getByText(/Wake requested for/)).toBeVisible()
  await expect(page.getByText('On battery', { exact: true })).toHaveCount(0)
  await expect(ac).toBeChecked()
  await expect(page.getByRole('button', { name: 'Save changes' })).toBeDisabled()
  await expectEnglish(page)
})

test('Mac distinguishes session approval from an unknown source, UPS and opting out', async ({
  page,
}) => {
  const state = fixture()
  state.settings.wakeForSend = true
  state.wake.powerSource = 'unknown'
  state.wake.waitingForAc = true
  await open(page, state)
  await page.getByRole('button', { name: '환경설정' }).click()
  const ac = page.getByRole('switch', { name: '전원 어댑터 연결 시에만 깨우기' })
  await expect(page.getByText('전원 확인 불가')).toBeVisible()
  await expect(page.getByText(/외부 전원 연결과 이번 실행 승인/)).toBeVisible()
  const authorized = { ...state.wake, authorized: true, powerSource: 'ups' as const }
  await updateWake(page, authorized)
  await expect(page.getByText('UPS 사용 중')).toBeVisible()
  await expect(page.getByText(/예약 보류 중/)).toBeVisible()
  await expect(page.getByRole('button', { name: '이번 실행 승인' })).toHaveCount(0)
  await ac.click()
  await page.getByRole('button', { name: '변경사항 저장' }).click()
  await updateWake(page, {
    ...authorized,
    waitingForAc: false,
    powerSource: 'battery',
    scheduledAt: at + 500,
  })
  await expect(page.getByText('배터리 사용 중', { exact: true })).toBeVisible()
  await expect(page.getByText(/다음 깨우기 요청/)).toBeVisible()
  await expect(page.getByText(/예약 보류 중/)).toHaveCount(0)
  await expect(ac).not.toBeChecked()
  await expect(page.getByText(/절전을 막거나 강제로 재우지/)).toBeVisible()
})

test('independent quota displays update both Codex windows and preserve time and rules', async ({
  page,
}) => {
  const sample = fixture()
  sample.providers.codex.sample!.plan = 'plus'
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

test('a web subscriber approves only the selected official download and browser connection', async ({
  page,
}) => {
  const state = fixture()
  state.history = []
  for (const service of ['claude', 'codex'] as const) {
    state.providers[service].sample = null
    state.providers[service].connection = 'missing'
    state.providers[service].error = 'CLI missing'
  }
  await open(page, state)
  await expect(page.getByText('계정을 연결해 사용량과 다음 초기화 시각을 확인하세요.')).toBeVisible()
  await capture(page, 'connect-start')
  const claude = page.getByRole('button', { name: 'Claude 연결', exact: true })
  await claude.click()
  const box = page.getByRole('dialog')
  await expect(box).toContainText('Claude Code 2.1.358')
  await expect(box).toContainText('161 MB')
  await expect(box).toContainText('자동 전송은 직접')
  await capture(page, 'connect-claude')
  await box.getByRole('button', { name: '취소', exact: true }).click()
  await expect(box).toHaveCount(0)
  await page.getByRole('button', { name: 'ChatGPT 연결', exact: true }).click()
  await expect(box).toContainText('Codex 0.180.0')
  await box.getByRole('button', { name: '설치하고 연결' }).click()
  await expect(box).toContainText('25%')
  await page.evaluate(() => window.dispatchEvent(new Event('watcher:mock-browser')))
  await expect(box).toContainText('로그인 확인 중')
  await capture(page, 'connect-browser')
  await page.evaluate(() => window.dispatchEvent(new Event('watcher:mock-approved')))
  await expect(box).toHaveCount(0)
  await expect(page.getByRole('meter', { name: '주간 사용률' })).toHaveAttribute('aria-valuenow', '42')
  await expect(claude).toBeVisible()
  await expect(page.getByRole('button', { name: 'Codex 자동 전송 설정' })).toContainText('꺼짐')
})

test('expired sign-in waits for the user and allows cancellation without an install', async ({
  page,
}) => {
  const state = fixture()
  state.settings.language = 'en'
  state.providers.codex.error = '구독 로그인 상태를 확인하세요. API 키는 사용하지 않습니다.'
  state.providers.codex.connection = 'login'
  state.settings.services.codex.autoSend = true
  await open(page, state)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Codex auto-send settings' })).toContainText('Paused')
  await page.getByRole('button', { name: 'Sign in again' }).click()
  const box = page.getByRole('dialog')
  await expect(box).toContainText('/example/bin/codex')
  await expect(box).not.toContainText('Install and connect')
  await expect(box).toContainText('same account')
  await page.setViewportSize({ width: 830, height: 610 })
  await expectEnglish(page)
  await capture(page, 'connect-existing')
  await box.getByRole('button', { name: 'Continue' }).click()
  await box.getByRole('button', { name: 'Cancel connection' }).click()
  await expect(box).toContainText('Connection cancelled')
  await expect(page.getByText(/authUrl|access_token|redirect_uri/)).toHaveCount(0)
})
test('unverified service cannot enable auto-send and Pro has no synthetic five-hour trigger', async ({
  page,
}) => {
  const state = fixture()
  state.providers.claude.sample!.available = null
  await open(page, state)
  await page.getByRole('button', { name: 'Claude Code 자동 전송 설정' }).click()
  await expect(page.getByRole('switch', { name: 'Claude Code 자동 전송' })).toBeDisabled()
  await page.getByRole('button', { name: 'Codex', exact: true }).click()
  await expect(page.getByRole('button', { name: '5시간 한도' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: '주간 한도' })).toBeVisible()
  await page.getByRole('switch', { name: 'Codex 자동 전송' }).click()
  await expect(page.getByText(/Instant 일반 텍스트/)).toBeVisible()
})

test('delivery confirmation is separate from observing a new window', async ({ page }) => {
  const state = fixture()
  state.providers.claude.timerObservation = 'observed'
  state.providers.codex.sample!.plan = 'plus'
  state.providers.codex.sample!.windows.unshift({ period: 'fiveHour', used: 0, resetsAt: null })
  state.providers.codex.timerObservation = 'unconfirmed'
  await open(page, state)
  await expect(page.getByText('전송 후 새 5시간 타이머가 확인됐습니다.')).toBeVisible()
  await expect(page.getByText(/새 타이머는 확인되지 않았습니다/)).toBeVisible()
})

test('first run in English explains the Codex dependency and help links before obtaining consent', async ({
  page,
}) => {
  const state = fixture()
  state.settings.language = 'en'
  state.history = []
  for (const service of ['claude', 'codex'] as const) {
    state.providers[service].sample = null
    state.providers[service].connection = 'missing'
    state.providers[service].error = 'missing'
  }
  await open(page, state)
  await expect(page.getByText('Ready to connect')).toBeVisible()
  await expectEnglish(page)
  await capture(page, 'connect-start-en')
  await page.getByRole('button', { name: 'Connect ChatGPT', exact: true }).click()
  const box = page.getByRole('dialog')
  await expect(box).toContainText('Codex 0.180.0')
  await expect(box).toContainText('148 MB')
  await box.getByRole('button', { name: 'Provider terms' }).click()
  await expect(page.locator('body')).toHaveAttribute('data-guide', 'codexTerms')
  await box.getByRole('button', { name: 'Check usage' }).click()
  await expect(page.locator('body')).toHaveAttribute('data-guide', 'codexUsage')
  await expect(box).toContainText('Install and connect')
  await capture(page, 'connect-confirm-en')
  await page.keyboard.press('Escape')
  await expect(box).toHaveCount(0)
  await page.getByRole('button', { name: 'Connect Claude', exact: true }).click()
  await expect(page.getByRole('dialog')).toContainText('Claude Code 2.1.358')
  await page.setViewportSize({ width: 830, height: 610 })
  await capture(page, 'connect-compact-en')
  await expectEnglish(page)
})

test('no second service required and stale data cannot activate auto-send', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  state.providers.codex.sample!.checkedAt -= 5000
  state.providers.claude.sample = null
  state.providers.claude.connection = 'missing'
  state.providers.claude.error = 'missing'
  await open(page, state)
  await expect(page.getByText('Needs attention')).toHaveCount(0)
  await page.getByRole('button', { name: 'Codex auto-send settings' }).click()
  await expect(page.getByRole('switch', { name: 'Codex auto-send' })).toBeDisabled()
  await page.getByRole('button', { name: 'Check usage' }).click()
  await expect(page.locator('body')).toHaveAttribute('data-guide', 'codexUsage')
})

test('Claude weekly-only is visible without a five-hour trigger', async ({ page }) => {
  const state = fixture()
  state.settings.language = 'en'
  const sample = state.providers.claude.sample!
  sample.plan = 'ultra'
  sample.available = null
  sample.windows.shift()
  await open(page, state)
  const provider = page.getByRole('region', { name: 'Claude Code' })
  await expect(provider.getByRole('meter')).toHaveCount(1)
  await expect(provider).toContainText('Only a weekly limit is visible')
  await page.getByRole('button', { name: 'Claude Code auto-send settings' }).click()
  await expect(page.getByRole('switch', { name: 'Claude Code auto-send' })).toBeDisabled()
  await expect(page.getByText(/Only a weekly limit/)).toBeVisible()
})

test('a first-run setup screen is handed back to Claude Code', async ({ page }) => {
  const state = fixture()
  state.providers.claude.sample = null
  state.providers.claude.connection = 'setup'
  state.providers.claude.claudeIssue = 'SETUP'
  state.providers.claude.error = 'Claude Code에서 초기 설정을 완료한 뒤 다시 확인하세요.'
  await open(page, state)
  const body = page.locator('body')
  await expect(body).not.toHaveAttribute('data-setup')
  await expect(page.getByText('CC-SETUP')).toBeVisible()
  await expect(page.getByText(/로그인을 확인했습니다/)).toBeVisible()
  await capture(page, 'claude-first-run')
  await page.getByRole('button', { name: '초기 설정 열기' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('/example/bin/claude')
  await expect(dialog).toContainText(state.workspace)
  await expect(body).not.toHaveAttribute('data-setup')
  await page.getByRole('button', { name: '도구 폴더 보기' }).click()
  await expect(page.locator('body')).toHaveAttribute('data-folder', 'shown')
  await capture(page, 'claude-first-run-terminal')
  await dialog.getByRole('button', { name: '취소' }).click()
  await expect(body).not.toHaveAttribute('data-setup')
  await page.getByRole('button', { name: '초기 설정 열기' }).click()
  await dialog.getByRole('button', { name: '터미널에서 열기' }).click()
  await expect(body).toHaveAttribute('data-setup', 'opened')
  await expect(dialog).toContainText('메시지는 보내지 않아도 됩니다')
  await dialog.getByRole('button', { name: '다시 확인' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(body).toHaveAttribute('data-checked', 'claude')
  await expect(body).not.toHaveAttribute('data-connection')
  await expect(page.getByText('CC-TRUST')).toBeVisible()
  await expect(page.getByRole('button', { name: '폴더 연결', exact: true })).toBeVisible()
})

test('a terminal sign-in can be checked without a second login, with a redacted diagnostic', async ({
  page,
}) => {
  const state = fixture()
  state.settings.language = 'en'
  state.settings.services.claude.message = 'private sample'
  state.providers.claude.sample = null
  state.providers.claude.connection = 'login'
  state.providers.claude.claudeIssue = 'SIGNED_OUT'
  state.providers.claude.error = '구독 로그인 상태를 확인하세요. API 키는 사용하지 않습니다.'
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: (line: string) => {
          document.body.dataset.copied = line
        },
      },
    })
  })
  await open(page, state)
  await page.setViewportSize({ width: 830, height: 610 })
  await expectEnglish(page)
  await capture(page, 'claude-signed-out')
  await page.getByRole('button', { name: 'I already signed in' }).click()
  const body = page.locator('body')
  await expect(body).not.toHaveAttribute('data-connection')
  await expect(body).not.toHaveAttribute('data-setup')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await page.getByRole('button', { name: 'Copy Claude diagnostic' }).click()
  await expect(body).toHaveAttribute(
    'data-copied',
    `Watcher ${state.version} · macOS · Claude Code · CC-SETUP`,
  )
  await page.getByRole('button', { name: 'Open setup' }).click()
  await expect(page.getByRole('dialog')).toContainText('Open in terminal')
  await expectEnglish(page)
  await capture(page, 'claude-setup-en')
  await page.getByRole('button', { name: 'Cancel', exact: true }).click()
  await expect(page.getByRole('region', { name: 'Codex' }).getByRole('meter')).toHaveCount(1)
})

test('the diagnostics fallback is selectable without clipboard access', async ({ page }) => {
  const state = fixture()
  state.providers.claude.sample = null
  state.providers.claude.connection = 'unsupported'
  state.providers.claude.claudeIssue = 'PROFILE'
  state.providers.claude.error = '로그인 후 확인 필요'
  await page.addInitScript(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }))
  await open(page, state)
  await page.getByRole('button', { name: 'Claude 진단 정보 복사' }).click()
  const input = page.getByRole('textbox', { name: 'Claude 연결 진단 정보' })
  await expect(input).toHaveValue(`Watcher ${state.version} · macOS · Claude Code · CC-PROFILE`)
  await expect(input).toHaveAttribute('readonly')
})

test('unavailable subscription limits point to provider help and leave sending paused', async ({
  page,
}) => {
  const state = fixture()
  state.settings.language = 'en'
  state.providers.codex.sample = null
  state.providers.codex.connection = 'unsupported'
  state.providers.codex.error = '이 계정에 표시할 수 있는 사용량 한도가 없습니다.'
  state.settings.services.claude.autoSend = true
  state.providers.claude.sample!.available = null
  await open(page, state)
  await expect(page.getByRole('button', { name: 'Claude Code auto-send settings' })).toContainText(
    'Paused',
  )
  await page.getByRole('button', { name: 'Check usage' }).click()
  await expect(page.locator('body')).toHaveAttribute('data-guide', 'codexUsage')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expectEnglish(page)
})
