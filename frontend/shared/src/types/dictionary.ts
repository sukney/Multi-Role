export interface DictionaryType {
  id: string
  code: string
  name: string
  description: string
  enabled: boolean
  sort: number
  item_count: number
}

export interface DictionaryItem {
  id: string
  type_id: string
  type_code: string
  value: string
  label: string
  tag_type: string
  extra: Record<string, unknown>
  enabled: boolean
  sort: number
}

export interface DictionaryTypePayload {
  code: string
  name: string
  description?: string
  enabled: boolean
  sort: number
}

export interface DictionaryItemPayload {
  type_id: string
  value: string
  label: string
  tag_type?: string
  extra?: Record<string, unknown>
  enabled: boolean
  sort: number
}
