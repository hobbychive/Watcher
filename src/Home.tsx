import { useLocale } from './i18n'
import {
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  Clock3,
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
        <div className="reset-at">
          <Clock3 size={13} />
          {quota.resetsAt ? t('resets', { time: deadline(quota.resetsAt, at) }) : t('unknownReset')}
        </div>
      </div>
    </div>
  )
}

function LimitBars({ quotas, at }: { quotas: DisplayQuota[]; at: number }) {
  const { t, remaining, deadline } = useLocale()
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
              {w.resetsAt ? t('resets', { time: deadline(w.resetsAt, at) }) : t('unknownReset')}
            </span>
            <span>{remaining(w.resetsAt, at)}</span>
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
  const sending = rule.autoSend && rule.monitor && !paused && !data.cleanupWarning
  const unavailable = sample?.available === false
  const unknown = sample?.available === null
  const dormant = sample && !windows.some(w => rule[w.period])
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
          <h2>{title}</h2>
          <p className="truncate" title={plan}>
            {sample ? plan + ' · v' + sample.version : rule.monitor ? t('cli') : t('monitorOff')}
          </p>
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
        ) : error && !sample ? (
          <div className="connection">
            {needsTrust ? <ShieldCheck size={23} /> : <Unplug size={22} />}
            <p>{native(error)}</p>
            <div className="flex items-center gap-2">
              {needsTrust ? (
                <button className="button subtle" disabled={busy || paused} onClick={connect}>
                  <Link2 size={15} />
                  {t('connect')}
                </button>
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
                  <button className="text-button" onClick={() => go('settings')}>
                    {t('cliSettings')}
                    <ArrowUpRight size={13} />
                  </button>
                </>
              )}
            </div>
          </div>
        ) : windows.length > 1 ? (
          <LimitBars quotas={windows} at={at} />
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
              {native(error)}{' '}
              {needsTrust ? (
                <button disabled={busy || paused} onClick={connect}>
                  {t('connect')}
                </button>
              ) : (
                <span>{t('lastSuccess', { time: deadline(sample.checkedAt, at) })}</span>
              )}
            </div>
          ) : status.pending ? (
            <p className="inline-warning">{t('pending')}</p>
          ) : unavailable ? (
            <p className="inline-warning">{t('reached')}</p>
          ) : unknown ? (
            <p className="inline-warning">{t('unknown')}</p>
          ) : dormant && sending ? (
            <p className="inline-warning">{t('unreported')}</p>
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
  return (
    <>
      <Header
        title={t('home')}
        note={
          paused
            ? t('pausedHint')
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
