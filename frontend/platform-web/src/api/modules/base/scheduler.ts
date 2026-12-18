import request from '../../request'
import type { ScheduledTask, ScheduledTaskLog } from '../../../types/api'

// 定时任务（内置动作，仅修改 cron 与查看执行日志）
export const getScheduledTasks = (params?: any) =>
  request.get<{ items: ScheduledTask[]; total: number }>('/scheduled-tasks', { params })
export const updateScheduledTask = (id: string, data: { cron: string }) =>
  request.put<ScheduledTask>(`/scheduled-tasks/${id}`, data)
export const getScheduledTaskLogs = (id: string, params?: any) =>
  request.get<{ items: ScheduledTaskLog[]; total: number }>(`/scheduled-tasks/${id}/logs`, {
    params
  })
