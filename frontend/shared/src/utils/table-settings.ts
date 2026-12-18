/**
 * 表格个性化设置：按页面（storageKey）持久化到 localStorage。
 * 保存内容：列的显示/宽度/排序/固定/顺序、表格尺寸、边框、斑马纹。
 */
const PREFIX = 'mt-table:'

export type TableSize = 'large' | 'default' | 'small'

export interface ColumnSetting {
  prop: string
  label?: string
  visible?: boolean
  width?: string | number
  sortable?: boolean
  fixedRight?: boolean
  action?: boolean
  [key: string]: any
}

export interface TableSettings {
  columns?: ColumnSetting[]
  size?: TableSize
  border?: boolean
  stripe?: boolean
  [key: string]: any
}

export function loadTableSettings(storageKey?: string): TableSettings | null {
  if (!storageKey) return null
  try {
    const raw = localStorage.getItem(PREFIX + storageKey)
    return raw ? (JSON.parse(raw) as TableSettings) : null
  } catch {
    return null
  }
}

export function saveTableSettings(storageKey: string | undefined, settings: TableSettings): void {
  if (!storageKey) return
  try {
    localStorage.setItem(PREFIX + storageKey, JSON.stringify(settings))
  } catch {
    /* 存储不可用时静默忽略 */
  }
}

export function clearTableSettings(storageKey?: string): void {
  if (!storageKey) return
  localStorage.removeItem(PREFIX + storageKey)
}
