import request from '../../request'

export interface CacheStatus {
  available: boolean
  key_prefix: string
  default_ttl_seconds: number
  message: string
}

export interface CacheDemoResult {
  available: boolean
  source: 'hit' | 'miss' | 'degraded'
  key: string
  ttl_seconds: number | null
  elapsed_ms: number
  value: string | null
}

export interface CacheOperationResult {
  available: boolean
  success: boolean
  key: string
  message: string
}

export interface CacheCounterResult {
  available: boolean
  key: string
  value: number | null
}

export interface CacheWritePayload {
  key: string
  value: unknown
  ttl_seconds?: number
}

export const getCacheStatus = () => request.get<CacheStatus>('/cache/status')
export const readCacheDemo = (key: string) =>
  request.get<CacheDemoResult>('/cache/demo', { params: { key } })
export const writeCacheDemo = (data: CacheWritePayload) =>
  request.post<CacheOperationResult>('/cache/demo', data)
export const deleteCacheDemo = (key: string) =>
  request.delete<CacheOperationResult>(`/cache/demo/${encodeURIComponent(key)}`)
export const incrementCacheCounter = (key: string) =>
  request.post<CacheCounterResult>(`/cache/counter/${encodeURIComponent(key)}`)
