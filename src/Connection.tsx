import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowUpRight,
  CheckCircle2,
  Download,
  ExternalLink,
  LoaderCircle,
  SquareTerminal,
  ShieldCheck,
  X,
} from 'lucide-react'
import { useLocale } from './i18n'
import { Alert, ProviderIcon } from './components'
import { accounts, names, type Service, type ConnectionPreview, type ConnectionProgress } from './types'

type Props = {
  service: Service
  setupWorkspace?: string
  progress?: ConnectionProgress | null
  close: () => void
  refresh: () => Promise<void>
}

export function Connection({ service, setupWorkspace, progress, close, refresh }: Props) {
  const { t, native } = useLocale()
  const dialog = useRef<HTMLDialogElement>(null)
  const [preview, setPreview] = useState<ConnectionPreview>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [cancelling, setCancelling] = useState(false)
  const [launched, setLaunched] = useState(false)
  const [launching, setLaunching] = useState(false)
  const [setupError, setSetupError] = useState('')
  const setup = service === 'claude' && (launched || Boolean(setupWorkspace && preview?.executable))
  const title = setup ? t('claudeSetupTitle') : t('connectAccount', { account: accounts[service] })
  const tool = names[service]
  const active = pending || Boolean(progress)
  const installing = preview?.version != null
  const stage = progress?.stage
  useEffect(() => {
    const el = dialog.current
    el?.showModal()
    return () => el?.close()
  }, [])
  useEffect(() => {
    if (active || error || preview) return
    let current = true
    invoke<ConnectionPreview>('preview_connection', { service })
      .then(r => {
        if (current) setPreview(r)
      })
      .catch(e => {
        if (current) setError(String(e))
      })
    return () => {
      current = false
    }
  }, [service, active, error, preview])

  async function runSetup() {
    if (!preview?.executable || launching || active) return
    setLaunching(true)
    setSetupError('')
    try {
      if (launched) {
        await invoke('refresh', { service: 'claude' })
        await refresh()
        close()
      } else {
        await invoke('open_claude_setup', {
          revision: preview.revision,
          executable: preview.executable,
        })
        setLaunched(true)
      }
    } catch (e) {
      setSetupError(String(e))
    } finally {
      setLaunching(false)
    }
  }

  async function connect() {
    if (!preview || active) return
    setPending(true)
    setError('')
    try {
      await invoke('connect_service', {
        service,
        revision: preview.revision,
        executable: preview.executable,
        installVersion: preview.version,
      })
      await refresh()
      close()
    } catch (e) {
      await refresh()
      setError(String(e))
    } finally {
      setPending(false)
      setCancelling(false)
    }
  }
  async function cancel() {
    if (!active) {
      close()
      return
    }
    if (!progress || stage === 'checking' || cancelling) return
    setCancelling(true)
    try {
      await invoke('cancel_connection', { service })
    } catch (e) {
      setCancelling(false)
      setError(String(e))
    }
  }
  const step = stage === 'downloading' || stage === 'verifying' ? 0 : stage === 'signingIn' ? 1 : 2
  return (
    <dialog
      ref={dialog}
      className="connect-dialog"
      aria-labelledby="connection-title"
      onCancel={e => {
        e.preventDefault()
        if (!active) close()
      }}
    >
      <div className="dialog-body">
        <div className="flex items-center gap-3">
          <ProviderIcon service={service} size={38} />
          <div className="grow">
            <h2 id="connection-title">{title}</h2>
            <span className="muted text-xs">{t(service === 'claude' ? 'viaClaude' : 'viaCodex')}</span>
          </div>
          {!active && !error && (
            <button className="icon-button" aria-label={t('close')} onClick={close}>
              <X size={18} />
            </button>
          )}
        </div>
        <div className="dialog-copy">
          {active ? (
            <div role="status" aria-live="polite">
              <div className="connect-steps" aria-hidden>
                {[0, 1, 2].map(i => (
                  <span key={i} className={i <= step ? 'reached' : ''} />
                ))}
              </div>
              <div className="flex items-center gap-2">
                <LoaderCircle size={18} className="spin" />
                <strong>
                  {stage === 'checking' ? t('checkUsage') : stage ? t(stage) : t('checkingTool')}
                </strong>
                {progress?.percent != null && <strong className="ml-auto">{progress.percent}%</strong>}
              </div>
              {stage === 'signingIn' && <p className="connect-wait">{t('browserWaiting')}</p>}
              {installing && <p className="muted connect-wait">{t('cancelAfterInstall')}</p>}
            </div>
          ) : error ? (
            <>
              <Alert error={error !== '연결을 취소했습니다.'}>{native(error)}</Alert>
              {installing && <p className="muted">{t('cancelAfterInstall')}</p>}
            </>
          ) : !preview ? (
            <span>{t('checkingTool')}</span>
          ) : setup ? (
            <>
              {launched ? (
                <p role="status">{t('setupReturn')}</p>
              ) : (
                <>
                  <div className="tool-detail">
                    <strong>{t('setupTool')}</strong>
                    <code>{preview.executable}</code>
                  </div>
                  <p>{t('setupSteps')}</p>
                  <code>{setupWorkspace}</code>
                  <p>{t('setupPrivacy')}</p>
                </>
              )}
              {setupError && <Alert error>{native(setupError)}</Alert>}
              {!launched && (
                <button
                  type="button"
                  className="text-button mt-3"
                  onClick={() => void invoke('show_claude_tool').catch(e => setSetupError(String(e)))}
                >
                  {t('revealClaude')} <ArrowUpRight size={14} />
                </button>
              )}
            </>
          ) : (
            <>
              <div className="tool-detail">
                <div className="flex items-center gap-2">
                  {installing ? <Download size={16} /> : <CheckCircle2 size={16} />}
                  <strong>
                    {installing
                      ? t('installCopy', {
                          tool,
                          version: preview.version!,
                          size: Math.ceil(preview.bytes! / 1_000_000),
                        })
                      : t('useTool', { tool })}
                  </strong>
                </div>
                {installing ? (
                  <p>{t('installHow')}</p>
                ) : (
                  <>
                    <p>{t('trustTool')}</p>
                    <code>{preview.executable}</code>
                  </>
                )}
              </div>
              <p>{t(service === 'claude' ? 'browserClaude' : 'browserCodex')}</p>
              <div className="connect-notice flex items-start gap-2">
                <ShieldCheck className="shrink-0" size={17} />
                <span>
                  {t('localLogin')} {t(preview.resuming ? 'willResume' : 'noAuto')}
                </span>
              </div>
              <div className="flex flex-wrap gap-x-5 gap-y-2">
                {(['Terms', 'Usage'] as const).map(page => (
                  <button
                    key={page}
                    className="text-button"
                    onClick={() =>
                      void invoke('connection_help', { page: service + page }).catch(e =>
                        setError(String(e)),
                      )
                    }
                  >
                    {t(page === 'Terms' ? 'providerTerms' : 'serviceUsage')}
                    <ArrowUpRight size={14} />
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
        <div className="flex justify-end gap-2">
          <button
            type="button"
            className="button"
            onClick={() => void cancel()}
            disabled={active && (!progress || stage === 'checking' || cancelling)}
          >
            {active ? t('cancelConnect') : error || launched ? t('close') : t('cancel')}
          </button>
          {!active &&
            !error &&
            preview &&
            (setup ? (
              <button
                type="button"
                className="button primary"
                disabled={launching}
                onClick={() => void runSetup()}
              >
                {launching ? <LoaderCircle size={15} className="spin" /> : <SquareTerminal size={15} />}
                {t(launched ? 'setupCheck' : 'setupLaunch')}
              </button>
            ) : (
              <button type="button" className="button primary" onClick={() => void connect()}>
                {installing ? <Download size={15} /> : <ExternalLink size={15} />}
                {t(installing ? 'installConnect' : 'continueConnect')}
              </button>
            ))}
        </div>
      </div>
    </dialog>
  )
}
