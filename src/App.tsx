import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke as command, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  CheckCircle2,
  CircleAlert,
  History as HistoryIcon,
  LayoutDashboard,
  LoaderCircle,
  Send,
  Settings2,
  X,
} from 'lucide-react'
import { Alert, Dialog, type DialogState } from './components'
import { History } from './History'
import { awaitingConnection } from './types'
import { Home } from './Home'
import { Connection } from './Connection'
import { Rules } from './Rules'
import { Preferences } from './Preferences'
import { now, services, type Dashboard, type Route, type Service, type Settings } from './types'

import { LanguageContext, strings } from './i18n'
export default function App() {
  const [data, setData] = useState<Dashboard>()
  const [error, setError] = useState('')
  const [time, setTime] = useState(now)
  const [saving, setSaving] = useState(false)
  const [dialog, setDialog] = useState<DialogState>()
  const [setup, setSetup] = useState<Service>()
  const [toast, setToast] = useState<{ text: string; error: boolean }>()
  const [route, setRoute] = useState<Route>('home')
  const [start, setStart] = useState<Service>('claude')
  const [draft, setDraft] = useState<{ settings: Settings; revision: number }>()
  const language =
    draft?.settings.language ||
    data?.settings.language ||
    (navigator.language.toLowerCase().startsWith('ko') ? 'ko' : 'en')
  const { t, native } = strings(language)
  useEffect(() => {
    document.documentElement.lang = language
  }, [language])
  const pages = {
    home: { label: t('home'), icon: LayoutDashboard },
    rules: { label: t('rules'), icon: Send },
    history: { label: t('history'), icon: HistoryIcon },
    settings: { label: t('settings'), icon: Settings2 },
  }

  const seq = useRef(0)
  const main = useRef<HTMLElement>(null)
  const load = useCallback(async () => {
    const call = ++seq.current
    try {
      const next = await command<Dashboard>('dashboard')
      if (call === seq.current) {
        setData(next)
        setError('')
        setTime(now())
      }
    } catch (e) {
      if (call === seq.current) setError(String(e))
    }
  }, [])
  useEffect(() => {
    if (!isTauri()) {
      setError(t('desktopOnly'))
      return
    }
    const unlisten = listen('watcher:changed', () => void load())
    void load()
    const tick = window.setInterval(() => setTime(now()), 10000)
    window.addEventListener('focus', load)
    return () => {
      window.removeEventListener('focus', load)
      window.clearInterval(tick)
      void unlisten.then(fn => fn())
    }
  }, [load, language])
  useEffect(() => {
    if (!toast) return
    const id = window.setTimeout(() => setToast(undefined), toast.error ? 6200 : 2900)
    return () => window.clearTimeout(id)
  }, [toast])
  const theme = draft?.settings.theme || data?.settings.theme || 'system'
  useEffect(() => {
    const dark = window.matchMedia('(prefers-color-scheme: dark)')
    const apply = () => {
      document.documentElement.dataset.theme =
        theme === 'system' ? (dark.matches ? 'dark' : 'light') : theme
    }
    apply()
    dark.addEventListener('change', apply)
    return () => dark.removeEventListener('change', apply)
  }, [theme])
  useEffect(() => {
    main.current?.scrollTo(0, 0)
  }, [route])
  async function invoke(cmd: string, args: Record<string, unknown> = {}, success?: string) {
    setSaving(true)
    try {
      await command(cmd, args)
      await load()
      if (success) setToast({ text: success, error: false })
      return true
    } catch (e) {
      setToast({ text: String(e), error: true })
      await load()
      return false
    } finally {
      setSaving(false)
    }
  }
  if (!data)
    return (
      <div className="startup">
        <img src="/watcher.png" alt="" width="60" />
        <strong>Watcher</strong>
        {error ? (
          <>
            <p role="alert">{native(error)}</p>
            {isTauri() && (
              <button className="button" onClick={() => void invoke('retry_startup')}>
                {t('reconnect')}
              </button>
            )}
          </>
        ) : (
          <LoaderCircle className="spin muted" size={20} />
        )}
      </div>
    )

  if (data.stopping)
    return (
      <div className="startup" role="status">
        <img src="/watcher.png" alt="" width="54" />
        <strong>{t('quitting')}</strong>
        <p>{t('finishing')}</p>
        <LoaderCircle className="spin muted" size={20} />
      </div>
    )
  const { settings, revision } = data
  const dirty = Boolean(draft) && JSON.stringify(draft?.settings) !== JSON.stringify(settings)
  const stale = Boolean(draft && draft.revision !== revision)
  function go(next: Route, service?: Service) {
    if (next === route) return
    const navigate = () => {
      setStart(service || 'claude')
      setDraft(undefined)
      setRoute(next)
    }
    if (dirty)
      setDialog({
        title: t('unsaved'),
        body: t('leaveWarning'),
        action: t('discard'),
        danger: true,
        onConfirm: navigate,
      })
    else navigate()
  }
  function saveSettings(value: Settings) {
    void invoke('save_settings', { settings: value, revision })
  }
  const form = {
    data,
    start,
    settings: draft?.settings || settings,
    dirty,
    saving: saving || stale,
    change: (value: Settings) => setDraft({ settings: value, revision: draft?.revision ?? revision }),
    save: () => {
      if (draft)
        void invoke(
          'save_settings',
          { settings: draft.settings, revision: draft.revision },
          t('saved'),
        ).then(ok => {
          if (ok) setDraft(undefined)
        })
    },
    ask: setDialog,
    invoke,
    beginConnection: (s: Service) => {
      if (!dirty) {
        go('home')
        setSetup(s)
      }
    },
  }
  const enabled = services.filter(s => settings.services[s].monitor)
  const linked = enabled.filter(s => !awaitingConnection(data, s))
  const errors = linked.filter(s => data.providers[s].error)
  const state = settings.paused
    ? 'paused'
    : !linked.length
      ? 'inactive'
      : errors.length || data.cleanupWarning || data.fault
        ? 'warning'
        : 'active'
  const nav = (id: Route) => {
    const { label, icon: Icon } = pages[id]
    return (
      <button
        key={id}
        className="nav-item"
        aria-current={route === id ? 'page' : undefined}
        onClick={() => go(id)}
      >
        <Icon size={18} strokeWidth={1.85} />
        {label}
        {id === 'settings' && data.update.version && <span className="tiny-dot ml-auto" />}
      </button>
    )
  }
  return (
    <LanguageContext.Provider value={language}>
      <div className="shell">
        <aside className="sidebar">
          <div className="brand flex items-center" data-tauri-drag-region>
            <img src="/watcher.png" alt="" draggable={false} />
            Watcher
          </div>
          <nav aria-label={t('navigation')}>
            {nav('home')}
            {nav('rules')}
            {nav('history')}
          </nav>
          <div className="sidebar-bottom">
            <div className={'monitor-state ' + state} role="status">
              <span className="status-dot" />
              {state === 'active'
                ? t('watching')
                : state === 'paused'
                  ? t('paused')
                  : state === 'inactive'
                    ? t(enabled.length ? 'connectFirst' : 'monitorOff')
                    : t('attention')}
            </div>
            {nav('settings')}
            <div className="side-version">
              Watcher <span>v{data.version}</span>
            </div>
          </div>
        </aside>
        <main ref={main} className={route === 'rules' || route === 'settings' ? 'editing' : ''}>
          <div className="content">
            {error && <Alert error>{native(error)}</Alert>}
            {data.fault && <Alert error>{native(data.fault)}</Alert>}
            {data.cleanupWarning && (
              <Alert error>
                {native(data.cleanupWarning)} {t('suspended')}{' '}
                <button
                  className="text-button"
                  disabled={saving || services.some(s => data.providers[s].busy)}
                  onClick={() => void invoke('retry_cleanup', {}, t('cleaned'))}
                >
                  {t('retryClean')}
                </button>
              </Alert>
            )}
            {stale && (
              <Alert>
                {t('stale')}{' '}
                <button className="text-button" onClick={() => setDraft(undefined)}>
                  {t('reload')}
                </button>
              </Alert>
            )}
            {route === 'home' && (
              <Home
                data={data}
                at={time}
                saving={saving}
                go={go}
                setUsageView={(s, view) =>
                  saveSettings({ ...settings, usageView: { ...settings.usageView, [s]: view } })
                }
                pause={() => saveSettings({ ...settings, paused: !settings.paused })}
                toggle={s =>
                  saveSettings({
                    ...settings,
                    services: {
                      ...settings.services,
                      [s]: { ...settings.services[s], monitor: !settings.services[s].monitor },
                    },
                  })
                }
                refresh={s => void invoke('refresh', { service: s ?? null })}
                beginConnection={setSetup}
                checkUsage={s => void invoke('connection_help', { page: s + 'Usage' })}
                connect={() =>
                  setDialog({
                    title: t('connectClaude'),
                    body: (
                      <>
                        <p>{t('trustIntro')}</p>
                        <code>{data.workspace}</code>
                        <p>{t('trustNotice')}</p>
                      </>
                    ),
                    action: t('trustAction'),
                    onConfirm: () => void invoke('connect_claude'),
                  })
                }
              />
            )}
            {route === 'rules' && <Rules {...form} />}
            {route === 'history' && (
              <History
                data={data}
                at={time}
                clear={() =>
                  setDialog({
                    title: t('clearActivity'),
                    body: t('clearNotice'),
                    danger: true,
                    action: t('clear'),
                    onConfirm: () => void invoke('clear_history', {}, t('cleared')),
                  })
                }
              />
            )}
            {route === 'settings' && <Preferences {...form} />}
          </div>
        </main>
        {dialog && <Dialog dialog={dialog} close={() => setDialog(undefined)} />}
        {(setup || data.connection) && (
          <Connection
            service={setup ?? data.connection!.service}
            setupWorkspace={
              setup === 'claude' && data.providers.claude.connection === 'setup'
                ? data.workspace
                : undefined
            }
            progress={data.connection}
            refresh={load}
            close={() => setSetup(undefined)}
          />
        )}
        {toast && (
          <div
            className={'toast ' + (toast.error ? 'problem' : '')}
            role={toast.error ? 'alert' : 'status'}
          >
            {toast.error ? <CircleAlert size={17} /> : <CheckCircle2 size={17} />}
            <span>{toast.error ? native(toast.text) : toast.text}</span>
            <button
              aria-label={t('dismiss')}
              className="icon-button"
              onClick={() => setToast(undefined)}
            >
              <X size={14} />
            </button>
          </div>
        )}
      </div>
    </LanguageContext.Provider>
  )
}
