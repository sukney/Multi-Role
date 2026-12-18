/**
 * 分区日志列表的「日期范围」查询辅助：把浏览器本地日期转换成 UTC 半开区间，
 * 再组装成一条 DynamicFilterInfo 外部过滤叶子（Field/Operator/Value），由 DataTable 以 AND 合并下发。
 *
 * 默认预置近 defaultDays 天，既给用户可见的日期控件，也与后端「无 created_at 过滤时兜底
 * 近 N 天以触发分区裁剪」的行为保持一致。清空日期则 externalFilters 为空，交回后端默认。
 */
import { computed, ref } from 'vue'
import { localDateRangeToUtc } from './format'

export type ExternalFilterLeaf = { Field: string; Operator: string; Value: any }

function fmtDate(d: Date): string {
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}

export function useDateRangeFilter(field = 'created_at', defaultDays = 7) {
  const end = new Date()
  const start = new Date()
  start.setDate(start.getDate() - (defaultDays - 1))

  const dateRange = ref<[string, string] | null>([fmtDate(start), fmtDate(end)])

  const externalFilters = computed<ExternalFilterLeaf[]>(() => {
    const v = dateRange.value
    if (v && v[0] && v[1]) {
      const utcRange = localDateRangeToUtc(v as [string, string])
      return utcRange
        ? [{ Field: field, Operator: 'DateRange', Value: utcRange }]
        : []
    }
    return []
  })

  return { dateRange, externalFilters }
}
