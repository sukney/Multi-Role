export interface SettingView {
  category: string
  config: Record<string, unknown>
  effective_config: Record<string, unknown>
  updated_at: string
}

export interface SettingWriteResult {
  category: string
  effective_config: Record<string, unknown>
  updated_at: string
}

export type SettingFieldType = 'switch' | 'input' | 'password' | 'number' | 'select' | 'textarea'

export interface SettingFieldOption {
  label: string
  value: string | number
}

export interface SettingField {
  key: string
  label: string
  type: SettingFieldType
  default?: unknown
  options?: SettingFieldOption[]
  placeholder?: string
  min?: number
  max?: number
  precision?: number
  rows?: number
  secret?: boolean
  /** 字段下方的一行说明，现场填参数时用；i18n key。 */
  hint?: string
}

export interface SettingCategoryDefinition {
  key: string
  label: string
  fields?: SettingField[]
  component?: 'message-push' | 'storage'
}
