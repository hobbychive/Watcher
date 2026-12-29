import { useLocale } from './i18n'
import { useState } from 'react'
import { Check, LockKeyhole, Send, ShieldCheck } from 'lucide-react'
import { Alert, Header, ProviderIcon, Row, Save, Toggle, type DialogState } from './components'
import { names, services, type Dashboard, type Rule, type Service, type Settings } from './types'

export type FormProps = {
  data: Dashboard
  settings: Settings
  start: Service
  change: (settings: Settings) => void
  dirty: boolean
  save: () => void
  saving: boolean
  ask: (dialog: DialogState) => void
  invoke: (cmd: string, args: Record<string, unknown>, success?: string) => Promise<boolean>
}

function invalid(rule: Rule) {
  return (
    rule.autoSend &&
    (!rule.message.trim() ||
      rule.message.trimStart().startsWith('/') ||
      (!rule.fiveHour && !rule.weekly))
  )
}
export function Rules({ data, settings, start, change, dirty, save, saving, ask }: FormProps) {
  const { t } = useLocale()
  const [service, setService] = useState<Service>(start)
  const rule = settings.services[service]
  const patch = (value: Partial<Rule>) =>
    change({ ...settings, services: { ...settings.services, [service]: { ...rule, ...value } } })
  const quotas = data.providers[service].sample?.windows
  const issue = services.find(s => invalid(settings.services[s]))
  const disabled = Boolean(issue) || !dirty || saving
  function review() {
    const newRules = services.filter(
      s => settings.services[s].autoSend && !data.settings.services[s].autoSend,
    )
    if (!newRules.length) {
      save()
      return
    }
    ask({
      title: t('enableQuestion'),
      body: (
        <>
          <p>{t('enableNotice', { services: newRules.map(s => names[s]).join(', ') })}</p>
          <p>{t('tokenNotice')}</p>
        </>
      ),
      action: t('enable'),
      onConfirm: save,
    })
  }
  return (
    <>
      <Header title={t('rules')} note={t('rulesHint')}>
        <Save disabled={disabled} onClick={review} />
      </Header>
      <div className="provider-tabs flex items-center" aria-label={t('services')}>
        {services.map(s => (
          <button
            type="button"
            key={s}
            className={service === s ? 'selected' : ''}
            aria-pressed={service === s}
            onClick={() => setService(s)}
          >
            <ProviderIcon service={s} size={24} />
            {names[s]}
            {settings.services[s].autoSend && <span className="tiny-dot" aria-label={t('autoOn')} />}
          </button>
        ))}
      </div>
      <section className="panel form-panel">
        <Row
          icon={Send}
          title={t('serviceAuto', { service: names[service] })}
          hint={t('monitorRequired')}
        >
          <Toggle
            name={t('serviceAuto', { service: names[service] })}
            checked={rule.autoSend}
            onChange={autoSend => patch({ autoSend })}
          />
        </Row>
        {rule.autoSend && (!rule.monitor || settings.paused) && <Alert>{t('notWatching')}</Alert>}
        <fieldset className="period-picker">
          <legend>{t('targets')}</legend>
          <div className="flex gap-2 flex-wrap">
            {(['fiveHour', 'weekly'] as const)
              .filter(p => p === 'fiveHour' || service === 'codex')
              .map(p => (
                <button
                  key={p}
                  className={'choice ' + (rule[p] ? 'selected' : '')}
                  aria-pressed={rule[p]}
                  disabled={service === 'claude'}
                  onClick={() => patch({ [p]: !rule[p] })}
                >
                  <span>{rule[p] && <Check size={12} strokeWidth={3} />}</span>
                  {t('limit', { period: t(p) })}
                </button>
              ))}
          </div>
          <p className="hint">
            {service === 'codex'
              ? quotas && !quotas.some(w => w.period === 'fiveHour')
                ? t('onlyWeekly')
                : t('bothLimits')
              : t('claudeGate')}
          </p>
        </fieldset>
        <div className="message-area">
          <div className="flex items-center justify-between">
            <label htmlFor="prompt">{t('message')}</label>
            <span className="counter">{Array.from(rule.message).length} / 2,000</span>
          </div>
          <textarea
            id="prompt"
            value={rule.message}
            maxLength={2000}
            rows={3}
            autoComplete="off"
            autoCorrect="off"
            autoCapitalize="none"
            placeholder={t('messageHint')}
            onChange={e => patch({ message: e.target.value })}
            spellCheck={false}
          />
          {issue && <p className="field-error">{t('invalidRule', { service: names[issue] })}</p>}
        </div>
        <Row title={t('exhausted')} hint={t('exhaustedHint')}>
          <Toggle
            name={t('exhausted')}
            checked={rule.exhaustedOnly}
            onChange={exhaustedOnly => patch({ exhaustedOnly })}
          />
        </Row>
        <Row title={t('forget')} hint={t('forgetHint')}>
          <Toggle
            name={t('forget')}
            checked={rule.forgetAfterSend}
            onChange={forgetAfterSend => patch({ forgetAfterSend })}
          />
        </Row>
      </section>
      <section className="panel form-panel privacy">
        <Row title={t('cleanup')} icon={ShieldCheck}>
          <span className="always">{t('always')}</span>
        </Row>
        <div className="privacy-text">
          <p>{t('cleanupIntro')}</p>
          <p>{t('cleanupScope')}</p>
        </div>
        <Row icon={LockKeyhole} title={t('record')} hint={t('recordHint')}>
          <Toggle
            name={t('record')}
            checked={rule.recordSuccess}
            onChange={recordSuccess => patch({ recordSuccess })}
          />
        </Row>
      </section>
    </>
  )
}
