import { useLocale } from './i18n'
import { useState } from 'react'
import {
  Activity as Pulse,
  CheckCircle2,
  CircleAlert,
  History as Clock,
  Plug,
  RotateCw,
  Search,
  Send,
  Settings2,
  Trash2,
} from 'lucide-react'
import { names, type Activity, type Dashboard } from './types'
import { Header, Select } from './components'

const icons = {
  connected: Plug,
  reset: RotateCw,
  sent: Send,
  error: CircleAlert,
  settings: Settings2,
  info: CheckCircle2,
}
const kindNames = (t: ReturnType<typeof useLocale>['t']) => ({
  connected: t('connected'),
  reset: t('reset'),
  sent: t('sent'),
  error: t('error'),
  settings: t('config'),
  info: t('info'),
})

export function HistoryList({
  items,
  at,
  filtered = false,
}: {
  items: Activity[]
  at: number
  filtered?: boolean
}) {
  const { t, native, language, deadline } = useLocale()
  const kinds = kindNames(t)
  if (!items.length)
    return (
      <div className="empty-history">
        {filtered ? <Search size={25} /> : <Clock size={25} />}
        <strong>{filtered ? t('noResults') : t('noHistory')}</strong>
        {!filtered && <p>{t('noHistoryHint')}</p>}
      </div>
    )
  return (
    <ul className="activity-list">
      {items.map(item => {
        const Icon = icons[item.kind] || Pulse
        const time = new Date(item.at * 1000)
        return (
          <li key={item.id} className="activity-row">
            <span className={'event-icon ' + item.kind} title={kinds[item.kind]}>
              <Icon size={15} aria-label={kinds[item.kind]} />
            </span>
            <span className="event-provider">{item.service ? names[item.service] : 'Watcher'}</span>
            <span className="event-text">{native(item.detail)}</span>
            <time
              dateTime={time.toISOString()}
              title={time.toLocaleString(language === 'ko' ? 'ko-KR' : 'en-US')}
            >
              {deadline(item.at, at)}
            </time>
          </li>
        )
      })}
    </ul>
  )
}

export function History({ data, at, clear }: { data: Dashboard; at: number; clear: () => void }) {
  const { t, native } = useLocale()
  const kinds = kindNames(t)
  const [service, setService] = useState('all')
  const [kind, setKind] = useState('all')
  const [query, setQuery] = useState('')
  const items = data.history.filter(
    i =>
      (service === 'all' || service === (i.service || 'watcher')) &&
      (kind === 'all' || kind === i.kind) &&
      (native(i.detail) + ' ' + (i.service ? names[i.service] : 'Watcher') + ' ' + kinds[i.kind])
        .toLowerCase()
        .includes(query.trim().toLowerCase()),
  )
  return (
    <>
      <Header title={t('history')} note={t('historyHint')}>
        <button className="button" disabled={!data.history.length} onClick={clear}>
          <Trash2 size={15} />
          {t('clear')}
        </button>
      </Header>
      <div className="filters flex items-center gap-2 flex-wrap">
        <div className="search grow relative">
          <Search size={16} />
          <input
            aria-label={t('search')}
            type="search"
            value={query}
            onChange={e => setQuery(e.target.value)}
            placeholder={t('search')}
          />
        </div>
        <Select label={t('serviceFilter')} value={service} onChange={setService}>
          <option value="all">{t('allServices')}</option>
          <option value="claude">Claude Code</option>
          <option value="codex">Codex</option>
          <option value="watcher">Watcher</option>
        </Select>
        <Select label={t('kindFilter')} value={kind} onChange={setKind}>
          <option value="all">{t('allKinds')}</option>
          {Object.entries(kinds).map(([k, v]) => (
            <option key={k} value={k}>
              {v}
            </option>
          ))}
        </Select>
      </div>
      <div className="panel history-panel">
        <HistoryList
          items={items}
          at={at}
          filtered={Boolean(query) || kind !== 'all' || service !== 'all'}
        />
      </div>
    </>
  )
}
