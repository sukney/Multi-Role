import request from '../../request'
import type { DictionaryItem, DictionaryItemPayload, DictionaryType, DictionaryTypePayload } from '@shared/types/dictionary'

export const getDictionaryTypes = (keyword?: string) =>
  request.get<DictionaryType[]>('/dictionaries/types', { params: { keyword } })
export const createDictionaryType = (data: DictionaryTypePayload) =>
  request.post<DictionaryType>('/dictionaries/types', data)
export const updateDictionaryType = (id: string, data: DictionaryTypePayload) =>
  request.put<DictionaryType>(`/dictionaries/types/${id}`, data)
export const deleteDictionaryType = (id: string) =>
  request.delete<void>(`/dictionaries/types/${id}`)
export const getDictionaryItems = (typeCode?: string, keyword?: string) =>
  request.get<DictionaryItem[]>('/dictionaries/items', { params: { type_code: typeCode, keyword } })
export const createDictionaryItem = (data: DictionaryItemPayload) =>
  request.post<DictionaryItem>('/dictionaries/items', data)
export const updateDictionaryItem = (id: string, data: DictionaryItemPayload) =>
  request.put<DictionaryItem>(`/dictionaries/items/${id}`, data)
export const deleteDictionaryItem = (id: string) =>
  request.delete<void>(`/dictionaries/items/${id}`)
