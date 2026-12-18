import request from '../../request'
import type { ErrorLog, LoginLog, OperationLog } from '../../../types/api'

// 平台日志（服务端分页、过滤与导出）
export const getPlatformLoginLogs = (params?: any) =>
  request.get<{ items: LoginLog[]; total: number }>('/logs/login', { params })
export const getPlatformOperationLogs = (params?: any) =>
  request.get<{ items: OperationLog[]; total: number }>('/logs/operation', { params })
export const getPlatformErrorLogs = (params?: any) =>
  request.get<{ items: ErrorLog[]; total: number }>('/logs/error', { params })
