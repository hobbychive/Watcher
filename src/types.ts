export type Language = 'ko' | 'en'
export type Service = 'claude' | 'codex'
export type Period = 'fiveHour' | 'weekly'
export type UsageView = 'used' | 'remaining'
export type Route = 'home' | 'rules' | 'history' | 'settings'
export const services = ['claude', 'codex'] as const
export const names: Record<Service, string> = { claude: 'Claude Code', codex: 'Codex' }
export const accounts: Record<Service, string> = { claude: 'Claude', codex: 'ChatGPT' }
export type ConnectionProgress = {
  service: Service
  stage: 'downloading' | 'verifying' | 'signingIn' | 'checking'
  percent: number | null
}
export type ConnectionPreview = {
  service: Service
  revision: number
  executable: string | null
  version: string | null
  bytes: number | null
  resuming: boolean
}
export const periods = { fiveHour: '5시간', weekly: '주간' } as const
export interface Quota {
  period: Period
  used: number
  resetsAt: number | null
}
export interface Sample {
  checkedAt: number
  version: string
  plan: string
  windows: Quota[]
  available: boolean | null
}
export interface Status {
  connection?: 'missing' | 'login' | 'setup' | 'trust' | 'unsupported' | null
  claudeIssue?:
    | 'MISSING'
    | 'START'
    | 'AUTH_STATUS'
    | 'SIGNED_OUT'
    | 'EXPIRED'
    | 'LOGIN_METHOD'
    | 'PROFILE'
    | 'SETUP'
    | 'TRUST'
    | 'WORKSPACE'
    | 'PROMPT'
    | 'USAGE_MENU'
    | 'CACHED'
    | 'USAGE_FORMAT'
    | 'TIMEOUT'
    | 'READ'
    | null
  timerObservation?: 'checking' | 'observed' | 'alreadyRunning' | 'unconfirmed'
  sample: Sample | null
  error: string | null
  lastAttempt: number | null
  nextCheck: number | null
  pending: boolean
  needsTrust: boolean
  busy: boolean
}
export interface Rule {
  monitor: boolean
  autoSend: boolean
  message: string
  fiveHour: boolean
  weekly: boolean
  exhaustedOnly: boolean
  recordSuccess: boolean
  forgetAfterSend: boolean
  executable: string
}
export type Settings = {
  language: Language
  paused: boolean
  interval: number
  notifications: boolean
  theme: 'light' | 'dark' | 'system'
  usageView: Record<Service, UsageView>
  autoUpdate: boolean
  wakeForSend: boolean
  wakeOnlyOnAc: boolean
  updateUrl: string
  services: Record<Service, Rule>
}
export type Activity = {
  id: number
  at: number
  service: Service | null
  kind: 'info' | 'reset' | 'sent' | 'error' | 'settings' | 'connected'
  detail: string
}
export type Dashboard = {
  connection?: ConnectionProgress | null
  revision: number
  settings: Settings
  providers: Record<Service, Status>
  history: Activity[]
  autoStart: boolean | null
  wake: {
    mac: boolean
    authorized: boolean
    scheduledAt: number | null
    powerSource: 'external' | 'battery' | 'ups' | 'unknown' | null
    waitingForAc: boolean
    failed: boolean
  }
  version: string
  platform?: string
  workspace: string
  update: {
    signed: boolean
    configured: boolean
    checking: boolean
    version: string | null
    lastChecked: number | null
    error: string | null
  }
  fault: string | null
  cleanupWarning: string | null
  stopping: boolean
}

export function awaitingConnection(data: Dashboard, service: Service) {
  const status = data.providers[service]
  return (
    !status.sample &&
    !status.needsTrust &&
    (status.connection === 'login' ||
      (status.connection === 'missing' && !data.settings.services[service].executable))
  )
}

export function formatPlan(plan: string) {
  return plan
    .split('_')
    .map(w => w.substring(0, 1).toUpperCase() + w.substring(1))
    .join(' ')
}
const pad = (n: number) => String(n).padStart(2, '0')
export function timeOfDay(seconds: number, full = false) {
  const date = new Date(seconds * 1000)
  return pad(date.getHours()) + ':' + pad(date.getMinutes()) + (full ? ':' + pad(date.getSeconds()) : '')
}
export const now = () => Math.floor(Date.now() / 1000)
