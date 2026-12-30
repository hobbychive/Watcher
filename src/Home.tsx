import { useEffect, useState } from 'react'
import { useLocale } from './i18n'
import {
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  Clock3,
  Copy,
  Link2,
  LoaderCircle,
  Pause,
  Play,
  RefreshCw,
  Send,
  ShieldCheck,
  Unplug,
} from 'lucide-react'
import {
  accounts,
  awaitingConnection,
  formatPlan,
  names,
  services,
  timeOfDay,
  type Dashboard,
  type Quota,
  type UsageView,
  type Route,
  type Service,
} from './types'
import { Header, ProviderIcon, Toggle } from './components'
import { HistoryList } from './History'

type HomeProps = {
  data: Dashboard
  at: number
  saving: boolean
  go: (p: Route, service?: Service) => void
  pause: () => void
  toggle: (s: Service) => void
  setUsageView: (s: Service, view: UsageView) => void
  refresh: (s?: Service) => void
  connect: () => void
  checkUsage: (s: Service) => void
  beginConnection: (s: Service) => void
}

function IssueCode({ data, issue }: { data: Dashboard; issue: string }) {
  const { t } = useLocale()
  const [result, setResult] = useState<'copied' | 'manual'>()
  const platform =
    data.platform === 'macos' ? 'macOS' : data.platform === 'windows' ? 'Windows' : 'Desktop'
  const report = `Watcher ${data.version} · ${platform} · Claude Code · CC-${issue}`
  useEffect(() => {
    if (result !== 'copied') return
    const timer = window.setTimeout(() => setResult(undefined), 2400)
    return () => window.clearTimeout(timer)
  }, [result])
  if (result === 'manual')
    return (
      <input
        className="diagnosis-input"
        autoFocus
        readOnly
        aria-label={t('diagnostic')}
        value={report}
        onFocus={e => e.currentTarget.select()}
        onBlur={() => setResult(undefined)}
      />
    )
  return (
    <button
      type="button"
      className="issue-code"
      aria-label={t('copyDiagnostic')}
      title={t('diagnosticHint', { report })}
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(report)
          setResult('copied')
        } catch {
          setResult('manual')
        }
      }}
    >
      <Copy size={12} />
      <span role="status">{result === 'copied' ? t('diagnosticCopied') : 'CC-' + issue}</span>
    </button>
  )
}

type DisplayQuota = Quota & { percent: number; view: UsageView }
function Gauge({ quota, service, at }: { quota: DisplayQuota; service: Service; at: number }) {
  const { t, remaining, deadline } = useLocale()
  const color = service === 'claude' ? ['#F6A57C', '#DA6844'] : ['#9587FF', '#6556DE']
  const id = service + quota.period
  return (
    <div className="reading flex items-center">
      <div
        className="gauge"
        role="meter"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-label={t(quota.view === 'remaining' ? 'remainingQuota' : 'usage', {
          period: t(quota.period),
        })}
        aria-valuenow={quota.percent}
      >
        <svg viewBox="0 0 120 120" aria-hidden>
          <defs>
            <linearGradient id={id} x1="0%" y1="0%" x2="100%" y2="85%">
              <stop stopColor={color[0]} />
              <stop offset="1" stopColor={color[1]} />
            </linearGradient>
          </defs>
          <circle cx="60" cy="60" r="53" className="track" fill="none" strokeWidth="10" />
          <circle
            cx="60"
            cy="60"
            r="53"
            fill="none"
            strokeWidth="10"
            strokeLinecap="round"
            stroke={quota.percent ? 'url(#' + id + ')' : 'transparent'}
            transform="rotate(-90 60 60)"
            strokeDasharray={(quota.percent / 100) * 333.009 + ' 333.009'}
          />
        </svg>
        <div className="gauge-content">
          <strong>
            {quota.percent}
            <span>%</span>
          </strong>
          <span>{t(quota.view)}</span>
        </div>
      </div>
      <div className="countdown">
        <div className="limit-name">{t('limit', { period: t(quota.period) })}</div>
        <strong>{remaining(quota.resetsAt, at)}</strong>
        {quota.resetsAt != null && (
          <div className="reset-at">
            <Clock3 size={13} />
            {t('resets', { time: deadline(quota.resetsAt, at) })}
          </div>
        )}
      </div>
    </div>
  )
}

function LimitBars({
  quotas,
  at,
  idleCheckedAt,
}: {
  quotas: DisplayQuota[]
  at: number
  idleCheckedAt: number | null
}) {
  const { t, remaining, deadline } = useLocale()
  const checked = idleCheckedAt == null ? null : new Date(idleCheckedAt * 1000)
  return (
    <div className="flex flex-col dual-limits">
      {quotas.map(w => (
        <div key={w.period}>
          <div className="flex items-baseline justify-between">
            <strong>{t('limit', { period: t(w.period) })}</strong>
            <b>
              {w.percent}% <span>{t(w.view)}</span>
            </b>
          </div>
          <div
            role="meter"
            aria-label={t(w.view === 'remaining' ? 'remainingQuota' : 'usage', { period: t(w.period) })}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={w.percent}
            className="bar-track"
          >
            <div style={{ width: w.percent + '%' }} />
          </div>
          <div className="bar-note flex items-center justify-between">
            <span className="inline-flex items-center gap-1">
              <Clock3 size={12} aria-hidden />
              {w.resetsAt != null ? (
                t('resets', { time: deadline(w.resetsAt, at) })
              ) : checked && w.period === 'fiveHour' ? (
                <span title={t('claudeIdleHint')}>{t('claudeIdle')}</span>
              ) : (
                t('unknownReset')
              )}
            </span>
            {w.resetsAt != null && <span>{remaining(w.resetsAt, at)}</span>}
            {checked && idleCheckedAt != null && w.period === 'fiveHour' && (
              <time dateTime={checked.toISOString()} className="tabular-nums">
                {t('quotaChecked', {
                  time:
                    checked.toDateString() === new Date(at * 1000).toDateString()
                      ? timeOfDay(idleCheckedAt, true)
                      : deadline(idleCheckedAt, at),
                })}
              </time>
            )}
          </div>
        </div>
      ))}
    </div>
  )
}

function ServiceCard(props: HomeProps & { service: Service }) {
  const { t, native, deadline } = useLocale()
  const { data, service, at, saving, go, refresh, connect } = props
  const status = data.providers[service]
  const rule = data.settings.services[service]
  const { sample, error, busy, needsTrust } = status
  const needsLogin = status.connection === 'login'
  const initialSetup = awaitingConnection(data, service)
  const setup = status.connection === 'setup' && service === 'claude'
  const issue = status.claudeIssue
  const unsupported = status.connection === 'unsupported' && (!issue || issue === 'USAGE_FORMAT')
  const secondaryAction = setup
    ? () => props.beginConnection(service)
    : unsupported
      ? () => props.checkUsage(service)
      : () => go('settings')
  const titleAccount = accounts[service]
  const view = data.settings.usageView[service]
  const windows = (sample?.windows ?? [])
    .map(w => ({
      ...w,
      view,
      percent: view === 'remaining' ? 100 - w.used : w.used,
    }))
    .sort((a, b) => Number(a.period === 'weekly') - Number(b.period === 'weekly'))
  const title = names[service]
  const paused = data.settings.paused
  const armed = rule.autoSend && rule.monitor && !paused && !data.cleanupWarning && !error
  const unavailable = sample?.available === false
  const unknown = sample?.available === null
  const idleClaude =
    service === 'claude' &&
    sample?.available === true &&
    !error &&
    !status.pending &&
    !status.timerObservation &&
    windows.some(w => w.period === 'fiveHour' && w.used === 0 && w.resetsAt == null)
  const dormant = sample && !windows.some(w => rule[w.period])
  const sending = armed && !!sample && !dormant && !unknown && !status.connection
  const plan = sample ? formatPlan(sample.plan) : ''
  return (
    <section aria-label={title} className={'panel provider ' + service}>
      <div className="provider-top flex items-center gap-3">
        <div className="relative shrink-0">
          <ProviderIcon service={service} />
          {busy && (
            <span className="card-busy">
              <LoaderCircle className="spin" size={13} aria-label={t('reading')} />
            </span>
          )}
        </div>
        <div className="provider-title min-w-0 grow">
          <h2>{initialSetup && rule.monitor ? titleAccount : title}</h2>
          {service === 'claude' && rule.monitor && error && issue && issue !== 'MISSING' ? (
            <IssueCode key={issue} data={data} issue={issue} />
          ) : (
            <p className="truncate" title={plan}>
              {sample
                ? (plan ? plan + ' · ' : '') + 'v' + sample.version
                : rule.monitor
                  ? initialSetup
                    ? t(service === 'claude' ? 'viaClaude' : 'viaCodex')
                    : t('cli')
                  : t('monitorOff')}
            </p>
          )}
        </div>
        {rule.monitor && sample && (
          <div className="usage-view" role="group" aria-label={t('viewGroup', { service: title })}>
            {(['used', 'remaining'] as const).map(mode => (
              <button
                key={mode}
                type="button"
                aria-pressed={view === mode}
                disabled={saving}
                onClick={() => {
                  if (view !== mode) props.setUsageView(service, mode)
                }}
              >
                {t(mode === 'used' ? 'viewUsed' : 'viewRemaining')}
              </button>
            ))}
          </div>
        )}
        <Toggle
          name={t('monitor', { service: title })}
          checked={rule.monitor}
          disabled={saving}
          onChange={() => props.toggle(service)}
        />
      </div>
      <div className="reading-area">
        {!rule.monitor ? (
          <div className="connection">
            <Pause size={20} />
            <b>{t('disabled')}</b>
            <p>{t('switchHint')}</p>
          </div>
        ) : initialSetup ? (
          <div className="connection first-connect">
            <p>
              {service === 'claude' && needsLogin
                ? t('claudeLoginHelp')
                : t(service === 'claude' ? 'claudeAccess' : 'codexAccess')}
            </p>
            <button
              className="button primary"
              disabled={busy || paused || saving}
              onClick={() => props.beginConnection(service)}
            >
              <Link2 size={16} />
              {t('connectAccount', { account: titleAccount })}
            </button>
            <div className="flex items-center gap-3">
              {service === 'claude' && needsLogin && (
                <button
                  className="text-button"
                  disabled={busy || paused || saving}
                  onClick={() => refresh(service)}
                >
                  {t('cliSignedIn')}
                </button>
              )}
              <button className="text-button" onClick={() => go('settings')}>
                {t('cliSettings')}
                <ArrowUpRight size={13} />
              </button>
            </div>
          </div>
        ) : error && !sample ? (
          <div className="connection">
            {needsTrust ? <ShieldCheck size={23} /> : <Unplug size={22} />}
            <p>{setup && issue !== 'PROMPT' ? t('finishClaude') : native(error)}</p>
            <div className="flex items-center gap-2">
              {needsTrust ? (
                <button className="button subtle" disabled={busy || paused} onClick={connect}>
                  <Link2 size={15} />
                  {t('connect')}
                </button>
              ) : setup ? (
                <>
                  <button
                    className="button primary compact"
                    disabled={busy || paused || saving}
                    onClick={secondaryAction}
                  >
                    {t('setupOpen')}
                  </button>
                  <button
                    className="text-button"
                    disabled={busy || paused}
                    onClick={() => refresh(service)}
                  >
                    {t('setupCheck')}
                  </button>
                </>
              ) : (
                <>
                  <button
                    className="button compact"
                    disabled={busy || paused}
                    onClick={() => refresh(service)}
                  >
                    <RefreshCw size={13} />
                    {t('retry')}
                  </button>
                  <button className="text-button" onClick={secondaryAction}>
                    {t(unsupported ? 'serviceUsage' : 'cliSettings')}
                    <ArrowUpRight size={13} />
                  </button>
                </>
              )}
            </div>
          </div>
        ) : windows.length > 1 ? (
          <LimitBars quotas={windows} at={at} idleCheckedAt={idleClaude ? sample.checkedAt : null} />
        ) : windows.length === 1 ? (
          <Gauge quota={windows[0]} service={service} at={at} />
        ) : (
          <div className="connection muted">
            {paused ? <Pause size={21} /> : <LoaderCircle size={22} className="spin" />}
            <p>{paused ? t('pausedAll') : t('checking')}</p>
          </div>
        )}
        {rule.monitor &&
          sample &&
          (error ? (
            <div className="inline-warning">
              {needsLogin ? t('needsSignIn') : native(error)}{' '}
              {needsTrust ? (
                <button disabled={busy || paused} onClick={connect}>
                  {t('connect')}
                </button>
              ) : setup ? (
                <button disabled={busy || paused} onClick={secondaryAction}>
                  {t('setupOpen')}
                </button>
              ) : unsupported ? (
                <button onClick={() => props.checkUsage(service)}>{t('serviceUsage')}</button>
              ) : needsLogin || (status.connection === 'missing' && !rule.executable) ? (
                <button
                  disabled={busy || paused || saving}
                  onClick={() => props.beginConnection(service)}
                >
                  {t(needsLogin ? 'signAgain' : 'reconnect')}
                </button>
              ) : (
                <span>{t('lastSuccess', { time: deadline(sample.checkedAt, at) })}</span>
              )}
            </div>
          ) : status.pending ? (
            <p className="inline-warning">{t('pending')}</p>
          ) : unavailable ? (
            <p className="inline-warning">{t('reached')}</p>
          ) : service === 'claude' && !windows.some(w => w.period === 'fiveHour') ? (
            <p className="inline-warning">{t('claudeWeeklyOnly')}</p>
          ) : unknown ? (
            <p className="inline-warning">{t('unknown')}</p>
          ) : dormant && armed ? (
            <p className="inline-warning">{t('unreported')}</p>
          ) : status.timerObservation ? (
            <div role="status" className="timer-evidence">
              {t(
                (
                  {
                    checking: 'timerChecking',
                    observed: 'timerObserved',
                    alreadyRunning: 'timerAlready',
                    unconfirmed: 'timerUnknown',
                  } as const
                )[status.timerObservation],
              )}
            </div>
          ) : null)}
      </div>
      <button
        type="button"
        className="provider-bottom flex items-center gap-2"
        onClick={() => go('rules', service)}
        aria-label={t('serviceRules', { service: title })}
      >
        <Send size={15} />
        <span>{t('rules')}</span>
        <span className={'rule-status ' + (sending ? 'enabled' : '')}>
          {sending ? t('on') : rule.autoSend ? t('paused') : t('off')}
        </span>
        <ChevronRight className="ml-auto" size={16} />
      </button>
    </section>
  )
}

export function Home(props: HomeProps) {
  const { t } = useLocale()
  const { data, at, saving, go, refresh, pause } = props
  const active = services.filter(s => data.settings.services[s].monitor)
  const busy = active.some(s => data.providers[s].busy)
  const paused = data.settings.paused
  const last = Math.max(...active.map(s => data.providers[s].lastAttempt ?? 0), 0)
  const interval = data.settings.interval / 60
  const onboarding = active.length > 0 && active.every(s => awaitingConnection(data, s))
  return (
    <>
      <Header
        title={t('home')}
        note={
          paused
            ? t('pausedHint')
            : onboarding
              ? t('getStarted')
              : !active.length
                ? t('startHint')
                : (last ? t('lastCheck', { time: timeOfDay(last, true) }) : t('firstCheck')) +
                  '  ·  ' +
                  t('intervalNote', { minutes: interval })
        }
      >
        <button
          className="button icon-only"
          disabled={paused || busy || !active.length || data.update.checking}
          title={t('refresh')}
          aria-label={t('refresh')}
          onClick={() => refresh()}
        >
          <RefreshCw size={16} className={busy ? 'spin' : ''} />
        </button>
        <button
          className={'button ' + (paused ? 'primary' : '')}
          disabled={saving || (!active.length && !paused)}
          onClick={pause}
        >
          {paused ? <Play size={15} /> : <Pause size={15} />} {paused ? t('resume') : t('pause')}
        </button>
      </Header>
      <div className="providers grid grid-cols-2">
        {services.map(s => (
          <ServiceCard key={s} {...props} service={s} />
        ))}
      </div>
      <section className="recent">
        <div className="section-header flex items-center justify-between">
          <h2>{t('recent')}</h2>
          <button className="text-button" onClick={() => go('history')}>
            {t('viewAll')} <ArrowRight size={14} />
          </button>
        </div>
        <div className="panel history-panel">
          <HistoryList items={data.history.slice(0, 4)} at={at} />
        </div>
      </section>
    </>
  )
}
