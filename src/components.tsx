import { useLocale } from './i18n'
import { useEffect, useRef, type ReactNode } from 'react'
import { AlertCircle, Check, ChevronDown, X, SquareTerminal, type LucideIcon } from 'lucide-react'
import type { Service } from './types'

export function ProviderIcon({ service, size = 40 }: { service: Service; size?: number }) {
  return (
    <span aria-hidden className={'provider-logo ' + service} style={{ width: size, height: size }}>
      {service === 'claude' ? (
        <svg viewBox="0 0 32 32" width="72%" height="72%" fill="currentColor">
          {Array.from({ length: 12 }, (_, i) => (
            <path
              key={i}
              d="M14.5 16.4 14.1 2.4Q15.6.9 17.8 2.2L17.1 16.5Z"
              transform={'rotate(' + (i * 30 + (i % 3) * 2) + ' 16 16)'}
            />
          ))}
        </svg>
      ) : (
        <SquareTerminal size={size * 0.62} strokeWidth={2.2} />
      )}
    </span>
  )
}

export function Toggle({
  name,
  checked,
  disabled,
  onChange,
}: {
  name: string
  checked: boolean
  disabled?: boolean
  onChange: (v: boolean) => void
}) {
  return (
    <button
      type="button"
      className="toggle"
      role="switch"
      aria-label={name}
      title={name}
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  )
}
export function Select({
  label,
  value,
  onChange,
  children,
  disabled,
}: {
  label: string
  value: string
  onChange: (s: string) => void
  children: ReactNode
  disabled?: boolean
}) {
  return (
    <div className="select-wrap relative shrink-0">
      <select
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={e => onChange(e.target.value)}
      >
        {children}
      </select>
      <ChevronDown size={14} aria-hidden />
    </div>
  )
}

export function Header({
  title,
  note,
  children,
}: {
  title: string
  note?: ReactNode
  children?: ReactNode
}) {
  return (
    <header className="page-header flex items-center justify-between gap-4">
      <div>
        <h1>{title}</h1>
        {note && <p>{note}</p>}
      </div>
      <div className="flex items-center gap-2">{children}</div>
    </header>
  )
}

export type DialogState = {
  title: string
  body: ReactNode
  action: string
  danger?: boolean
  onConfirm: () => void
}
export function Dialog({ dialog, close }: { dialog: DialogState; close: () => void }) {
  const { t } = useLocale()
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current
    el?.showModal()
    return () => el?.close()
  }, [])
  return (
    <dialog
      ref={ref}
      aria-labelledby="dialog-title"
      onCancel={close}
      onClick={e => {
        if (e.target === ref.current) close()
      }}
    >
      <div className="dialog-body">
        <div className="flex justify-between items-center gap-2">
          <h2 id="dialog-title">{dialog.title}</h2>
          <button type="button" className="icon-button" aria-label={t('close')} onClick={close}>
            <X size={17} />
          </button>
        </div>
        <div className="dialog-copy">{dialog.body}</div>
        <div className="flex justify-end gap-2">
          <button type="button" className="button" onClick={close}>
            {t('cancel')}
          </button>
          <button
            type="button"
            className={'button ' + (dialog.danger ? 'danger' : 'primary')}
            onClick={() => {
              close()
              dialog.onConfirm()
            }}
          >
            {dialog.action}
          </button>
        </div>
      </div>
    </dialog>
  )
}

export function Alert({ children, error = false }: { children: ReactNode; error?: boolean }) {
  return (
    <div
      role={error ? 'alert' : 'status'}
      className={'alert flex items-start gap-2 ' + (error ? 'error' : '')}
    >
      <AlertCircle size={16} className="shrink-0" />
      <div>{children}</div>
    </div>
  )
}

export function Row({
  icon: Icon,
  title,
  hint,
  children,
}: {
  icon?: LucideIcon
  title: string
  hint?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="form-row flex items-center gap-3">
      {Icon && <Icon size={19} className="muted shrink-0" />}
      <div className="grow min-w-0">
        <strong>{title}</strong>
        {hint && <p>{hint}</p>}
      </div>
      {children}
    </div>
  )
}

export function Save({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  const { t } = useLocale()
  return (
    <button type="button" className="button primary" disabled={disabled} onClick={onClick}>
      <Check size={16} />
      {t('save')}
    </button>
  )
}
