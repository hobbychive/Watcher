import { useLocale } from './i18n'
import {
  Bell,
  AlarmClock,
  Plug,
  CalendarClock,
  Clock3,
  Download,
  Laptop,
  Languages,
  LoaderCircle,
  Monitor,
  Power,
  RefreshCw,
  ShieldCheck,
  Terminal,
} from 'lucide-react'
import { Header, ProviderIcon, Row, Save, Select, Toggle } from './components'
import { accounts, names, now, services, type Service, type Settings } from './types'
import type { FormProps } from './Rules'

const powerLabels = {
  external: 'powerExternal',
  battery: 'powerBattery',
  ups: 'powerUps',
  unknown: 'powerUnknown',
} as const

export function Preferences({
  settings,
  data,
  change,
  save,
  dirty,
  saving,
  invoke,
  ask,
  beginConnection,
}: FormProps) {
  const { t, deadline, native } = useLocale()
  const patch = (next: Partial<Settings>) => change({ ...settings, ...next })
  const update = data.update
  const wake = data.wake
  const permission = wake.mac && !wake.authorized
  const wakeEdited = !data.settings.wakeForSend || settings.wakeOnlyOnAc !== data.settings.wakeOnlyOnAc
  const powerLabel = wake.powerSource && t(powerLabels[wake.powerSource])
  function wakeSummary() {
    if (wakeEdited) return t('wakeSave')
    if (wake.failed) return t('wakeFailed')
    if (data.settings.paused) return t('wakePaused')
    if (wake.waitingForAc) {
      return permission ? t('wakeNeedsPowerAndPermission') : t('wakeNeedsPower')
    }
    if (permission) return t('wakePermission')
    if (!wake.powerSource) return t('powerChecking')
    if (wake.scheduledAt) return t('wakeScheduled', { time: deadline(wake.scheduledAt, now()) })
    return t('wakeWaiting')
  }
  function setPath(s: Service, executable: string) {
    const rule = { ...settings.services[s], executable }
    if (executable !== data.settings.services[s].executable) rule.autoSend = false
    patch({ services: { ...settings.services, [s]: rule } })
  }
  const check = (install: boolean) => void invoke('check_updates', { install })
  return (
    <>
      <Header title={t('settings')} note={t('settingsHint')}>
        <Save onClick={save} disabled={saving || !dirty || update.checking} />
      </Header>
      <h2 className="form-heading">{t('general')}</h2>
      <section className="panel form-panel">
        <Row icon={Languages} title={t('language')} hint={t('languageHint')}>
          <Select
            label={t('language')}
            value={settings.language}
            onChange={language => patch({ language: language as Settings['language'] })}
          >
            <option value="ko" lang="ko">
              한국어
            </option>
            <option value="en" lang="en">
              English
            </option>
          </Select>
        </Row>
        <Row icon={Clock3} title={t('interval')} hint={t('intervalHint')}>
          <Select
            label={t('interval')}
            value={String(settings.interval)}
            onChange={s => patch({ interval: Number(s) })}
          >
            {[60, 180, 300, 600, 900, 1800].map(n => (
              <option key={n} value={n}>
                {t('minutes', { value: n / 60 })}
              </option>
            ))}
          </Select>
        </Row>
        <Row
          icon={Laptop}
          title={t('launch')}
          hint={data.autoStart === null ? t('launchPermission') : t('launchHint')}
        >
          <Toggle
            name={t('launch')}
            checked={Boolean(data.autoStart)}
            disabled={data.autoStart === null || saving}
            onChange={enabled =>
              void invoke(
                'set_auto_start',
                { enabled },
                enabled ? t('launchEnabled') : t('launchDisabled'),
              )
            }
          />
        </Row>
        <Row icon={Bell} title={t('notifications')} hint={t('notificationHint')}>
          <Toggle
            name={t('notifications')}
            checked={settings.notifications}
            onChange={notifications => patch({ notifications })}
          />
        </Row>
        <Row icon={Monitor} title={t('theme')}>
          <Select
            label={t('theme')}
            value={settings.theme}
            onChange={s => patch({ theme: s as Settings['theme'] })}
          >
            <option value="system">{t('system')}</option>
            <option value="light">{t('light')}</option>
            <option value="dark">{t('dark')}</option>
          </Select>
        </Row>
      </section>
      <h2 className="form-heading">{t('sleepHeading')}</h2>
      <section className="panel form-panel">
        <Row icon={AlarmClock} title={t('wakeForSend')} hint={t(wake.mac ? 'wakeMac' : 'wakeWindows')}>
          <Toggle
            name={t('wakeForSend')}
            checked={settings.wakeForSend}
            onChange={wakeForSend => patch({ wakeForSend })}
          />
        </Row>
        {settings.wakeForSend && (
          <>
            <Row
              icon={Plug}
              title={t('wakeOnlyOnAc')}
              hint={t(settings.wakeOnlyOnAc ? 'wakeAcHint' : 'wakeAnyHint')}
            >
              <Toggle
                name={t('wakeOnlyOnAc')}
                checked={settings.wakeOnlyOnAc}
                onChange={wakeOnlyOnAc => patch({ wakeOnlyOnAc })}
              />
            </Row>
            <Row
              icon={CalendarClock}
              title={t('wakeStatus')}
              hint={
                <span role="status" aria-atomic="true">
                  {powerLabel && data.settings.wakeForSend && (
                    <span className="power-source" data-source={wake.powerSource}>
                      {powerLabel}{' '}
                    </span>
                  )}
                  {wakeSummary()}
                </span>
              }
            >
              {permission && (
                <button
                  className="button shrink-0"
                  disabled={dirty || saving}
                  onClick={() =>
                    ask({
                      title: t('authorizeTitle'),
                      body: t('authorizeBody'),
                      action: t('authorizeAction'),
                      onConfirm: () => void invoke('authorize_wake', {}),
                    })
                  }
                >
                  {t('authorizeWake')}
                </button>
              )}
            </Row>
            <div className="instructions">{t('wakePolicy')}</div>
          </>
        )}
      </section>
      <h2 className="form-heading">{t('accountSettings')}</h2>
      <div className="panel form-panel">
        {services.map(s => (
          <div key={s} className="path-field">
            <div className="flex items-center gap-2">
              <ProviderIcon service={s} size={25} />
              <label htmlFor={'path-' + s}>{names[s]}</label>
              <span className="muted text-xs">
                {data.providers[s].sample ? 'v' + data.providers[s].sample?.version : ''}
              </span>
              <button
                className="text-button ml-auto"
                disabled={
                  dirty ||
                  saving ||
                  data.providers[s].busy ||
                  settings.paused ||
                  !settings.services[s].monitor
                }
                onClick={() => beginConnection(s)}
              >
                {t('connectAccount', { account: accounts[s] })}
              </button>
              <button
                className="text-button"
                disabled={!settings.services[s].executable}
                onClick={() => setPath(s, '')}
              >
                {t('detect')}
              </button>
            </div>
            <input
              id={'path-' + s}
              type="text"
              spellCheck={false}
              value={settings.services[s].executable}
              placeholder={t('executable', { name: s })}
              onChange={e => setPath(s, e.target.value)}
            />
          </div>
        ))}
        <div className="instructions flex gap-2">
          <Terminal size={16} className="shrink-0" />
          <span>{t('pathNote')}</span>
        </div>
      </div>
      <h2 className="form-heading">{t('updates')}</h2>
      <section className="panel form-panel update-panel">
        <Row
          icon={ShieldCheck}
          title={'Watcher ' + data.version}
          hint={
            !update.signed
              ? t('unsigned')
              : !update.configured
                ? t('noFeed')
                : update.checking
                  ? t('updateBusy')
                  : (update.error && native(update.error)) ||
                    (update.version
                      ? t('versionReady', { version: update.version })
                      : update.lastChecked
                        ? t('latest', { time: deadline(update.lastChecked, now()) })
                        : t('verifiedUpdates'))
          }
        >
          {update.configured && (
            <button
              className="button"
              disabled={update.checking || dirty}
              onClick={() => {
                if (update.version)
                  ask({
                    title: t('updateQuestion'),
                    body: t('updateNotice'),
                    action: t('installRestart'),
                    onConfirm: () => check(true),
                  })
                else check(false)
              }}
            >
              {update.checking ? (
                <LoaderCircle className="spin" size={15} />
              ) : update.version ? (
                <Download size={15} />
              ) : (
                <RefreshCw size={15} />
              )}
              {update.version ? t('install') : t('checkUpdates')}
            </button>
          )}
        </Row>
        {update.signed && (
          <>
            <Row title={t('autoUpdate')} hint={t('autoUpdateHint')}>
              <Toggle
                name={t('autoUpdate')}
                checked={settings.autoUpdate}
                disabled={!update.configured && !settings.updateUrl}
                onChange={autoUpdate => patch({ autoUpdate })}
              />
            </Row>
            <details>
              <summary>{t('feed')}</summary>
              <input
                type="url"
                aria-label={t('feedLabel')}
                placeholder={t('feedPlaceholder')}
                value={settings.updateUrl}
                onChange={e => patch({ updateUrl: e.target.value })}
              />
              <p className="hint">{t('feedHelp')}</p>
            </details>
          </>
        )}
      </section>
      <section className="panel form-panel mt-4">
        <Row icon={Power} title={t('quitWatcher')} hint={t('quitHint')}>
          <button
            className="button"
            disabled={saving || update.checking}
            onClick={() =>
              ask({
                title: t('quitQuestion'),
                body: dirty ? t('quitDirty') : t('quitNotice'),
                action: t('quit'),
                onConfirm: () => void invoke('quit_watcher', {}),
              })
            }
          >
            {t('quitApp')}
          </button>
        </Row>
      </section>
    </>
  )
}
