import { createContext, useContext } from 'react'
import messages from './messages.json'
import english from './native.json'
import { timeOfDay, type Language } from './types'

export type Key = keyof typeof messages
export const LanguageContext = createContext<Language>('ko')
const nativeText: Record<string, string> = english

export function strings(language: Language) {
  const en = language === 'en'
  function t(id: Key, fields: Record<string, string | number> = {}) {
    const format = messages[id][en ? 1 : 0]
    return format.replace(/\{(\w+)\}/g, (_, name: string) => String(fields[name] ?? ''))
  }
  function native(value: string) {
    return en ? (nativeText[value] ?? value) : value
  }
  function dayOf(seconds: number, at: number) {
    const date = new Date(seconds * 1000)
    const today = new Date(at * 1000)
    if (today.toDateString() === date.toDateString()) return en ? 'Today' : '오늘'
    today.setDate(today.getDate() + 1)
    if (today.toDateString() === date.toDateString()) return en ? 'Tomorrow' : '내일'
    if (en) return date.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
    return date.getMonth() + 1 + '월 ' + date.getDate() + '일'
  }
  function deadline(seconds: number | null, at: number) {
    return seconds ? dayOf(seconds, at) + ' ' + timeOfDay(seconds) : en ? 'Unknown' : '미정'
  }
  function remaining(seconds: number | null, at: number) {
    if (!seconds) return en ? 'No timer' : '시각 미정'
    if (seconds <= at) return en ? 'Rechecking' : '재확인 대기'
    const minutes = Math.ceil((seconds - at) / 60)
    const hours = Math.floor(minutes / 60)
    const days = Math.floor(hours / 24)
    if (en) {
      if (days) return days + 'd ' + (hours % 24 ? (hours % 24) + 'h ' : '') + 'left'
      if (hours) return hours + 'h ' + (minutes % 60 ? (minutes % 60) + 'm ' : '') + 'left'
      return minutes + 'm left'
    }
    if (minutes < 60) return minutes + '분 남음'
    if (hours >= 24) return days + '일 ' + (hours % 24 ? (hours % 24) + '시간 ' : '') + '남음'
    return hours + '시간 ' + (minutes % 60 ? (minutes % 60) + '분 ' : '') + '남음'
  }
  return { t, native, deadline, remaining, language }
}

export const useLocale = () => strings(useContext(LanguageContext))
