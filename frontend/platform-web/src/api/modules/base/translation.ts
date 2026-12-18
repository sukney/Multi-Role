import request from '../../request'
import type { Translation, TranslationOverview, TranslationPayload, TranslationUpdatePayload } from '../../../types/api'

// 后端响应翻译管理
export const getTranslations = (params?: any) =>
  request.get<{ items: Translation[]; total: number }>('/translations', { params })
export const getTranslationOverview = () =>
  request.get<TranslationOverview>('/translations/overview')
export const createTranslation = (data: TranslationPayload) =>
  request.post<Translation>('/translations', data)
export const updateTranslation = (id: string, data: TranslationUpdatePayload) =>
  request.put<Translation>(`/translations/${id}`, data)
export const deleteTranslation = (id: string) => request.delete<void>(`/translations/${id}`)
export const translateTranslation = (id: string, timeoutSeconds = 30) =>
  request.post<Translation>(`/translations/${id}/translate`, undefined, {
    timeout: timeoutSeconds * 1000
  })
export const translatePendingTranslations = (limit = 20) =>
  request.post<{ translated: number; failed: number }>('/translations/translate-pending', undefined, {
    params: { limit },
    timeout: 180000
  })
export const refreshTranslationCache = () =>
  request.post<{ cached: number }>('/translations/refresh-cache')
