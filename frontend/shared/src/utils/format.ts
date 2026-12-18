// 隔离方案展示
export interface IsolationMeta {
  label: string
  tag: string
}

export const isolationMap: Record<number, IsolationMeta> = {
  0: { label: '字段隔离', tag: 'primary' },
  1: { label: '独立数据库', tag: 'success' }
}

const pad = (value: number) => String(value).padStart(2, '0')

function formatLocalDate(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

/** 最近一个月：从上月今天到今天，月末日期自动收敛到上月最后一天。 */
export function recentMonthRange(today = new Date()): [string, string] {
  const end = new Date(today.getFullYear(), today.getMonth(), today.getDate())
  const lastDayOfPreviousMonth = new Date(end.getFullYear(), end.getMonth(), 0).getDate()
  const start = new Date(end.getFullYear(), end.getMonth() - 1, Math.min(end.getDate(), lastDayOfPreviousMonth))
  return [formatLocalDate(start), formatLocalDate(end)]
}

/** 后端时间统一按 UTC 保存；无时区后缀的字符串也按 UTC 解析。 */
function parseUtcDateTime(value: string | number | Date): Date | null {
  if (value instanceof Date) return new Date(value.getTime())
  if (typeof value === 'number') {
    const date = new Date(value)
    return Number.isNaN(date.getTime()) ? null : date
  }

  let text = value.trim()
  if (!text) return null
  if (/^\d{4}-\d{2}-\d{2}$/.test(text)) text += 'T00:00:00'
  else text = text.replace(' ', 'T')
  if (!/(?:Z|[+-]\d{2}:?\d{2})$/i.test(text)) text += 'Z'

  const date = new Date(text)
  return Number.isNaN(date.getTime()) ? null : date
}

/** 日期选择器传入的是浏览器本地时间，按本地时区解析后转成 UTC。 */
function parseLocalDateTime(value: string | number | Date): Date | null {
  if (value instanceof Date) return new Date(value.getTime())
  if (typeof value === 'number') {
    const date = new Date(value)
    return Number.isNaN(date.getTime()) ? null : date
  }

  const match = value.trim().match(
    /^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?)?$/
  )
  if (!match) return null

  const [, y, m, d, h = '0', minute = '0', s = '0', ms = '0'] = match
  const date = new Date(Number(y), Number(m) - 1, Number(d), Number(h), Number(minute), Number(s), Number(ms.padEnd(3, '0')))
  if (date.getFullYear() !== Number(y) || date.getMonth() !== Number(m) - 1 || date.getDate() !== Number(d)) return null
  return date
}

export function fmtTime(v?: string | number | Date | null): string {
  if (v === null || v === undefined || v === '') return '-'
  const date = parseUtcDateTime(v)
  if (!date) return '-'
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} `
    + `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`
}

/** 将本地日期时间查询值转换为带 UTC 标识的 RFC3339 字符串。 */
export function localDateTimeToUtc(value: string | number | Date | null | undefined): string | null {
  if (value === null || value === undefined || value === '') return null
  const date = parseLocalDateTime(value)
  return date?.toISOString() ?? null
}

/**
 * 本地日期时间 → 后端落库要的 naive UTC（`YYYY-MM-DDTHH:mm:ss`，**不带 Z**）。
 *
 * `planned_at` 这类字段后端是 `chrono::NaiveDateTime`，带时区后缀会解析失败；
 * 而不转就直接提交，存进去的是本地时间被当成 UTC，手机端会看到差 8 小时的时间。
 */
export function localDateTimeToNaiveUtc(
  value: string | number | Date | null | undefined
): string | null {
  if (value === null || value === undefined || value === '') return null
  const date = parseLocalDateTime(value)
  if (!date) return null
  return `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`
    + `T${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}:${pad(date.getUTCSeconds())}`
}

/** 本地日期范围转为 UTC 半开区间 [开始日零点, 结束日次日零点)。 */
export function localDateRangeToUtc(
  value: [string, string] | null | undefined
): [string, string] | null {
  if (!value || !value[0] || !value[1]) return null
  const start = parseLocalDateTime(value[0])
  const endDay = parseLocalDateTime(value[1])
  if (!start || !endDay) return null
  const end = new Date(endDay.getFullYear(), endDay.getMonth(), endDay.getDate() + 1)
  return [start.toISOString(), end.toISOString()]
}
