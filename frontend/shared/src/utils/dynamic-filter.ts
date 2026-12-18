/**
 * 动态过滤（FreeSql WhereDynamicFilter 风格）的纯逻辑辅助。
 *
 * 与 DataTable / FilterRow 共用：把“字段类型推断、操作符集合、值规范化、
 * DynamicFilterInfo 组装/还原”等与 UI 无关的逻辑集中在此，组件只负责渲染。
 */

import { localDateRangeToUtc, localDateTimeToUtc } from './format'

export interface FilterRowItem {
  field: string
  operator: string
  value: any
}

// 操作符名称 → 中文标签（与 FreeSql DynamicFilterOperator 对齐）
export const OPERATOR_LABELS: Record<string, string> = {
  Equal: '等于', NotEqual: '不等于',
  Contains: '包含', NotContains: '不包含',
  StartsWith: '开头是', EndsWith: '结尾是',
  GreaterThan: '大于', GreaterThanOrEqual: '大于等于',
  LessThan: '小于', LessThanOrEqual: '小于等于',
  Range: '数值范围', DateRange: '日期范围',
  Any: '属于（IN）', NotAny: '不属于（NOT IN）'
}

// 按字段类型给出合法操作符集合：数字/日期/布尔字段不提供 Contains 等 LIKE 操作符，
// 避免对 bigint 生成 ~~ 而报错。
export const OPERATOR_GROUPS: Record<string, string[]> = {
  select: ['Equal', 'NotEqual', 'Any', 'NotAny'],
  string: ['Equal', 'NotEqual', 'Contains', 'NotContains', 'StartsWith', 'EndsWith', 'Any', 'NotAny'],
  number: ['Equal', 'NotEqual', 'GreaterThan', 'GreaterThanOrEqual', 'LessThan', 'LessThanOrEqual', 'Range', 'Any', 'NotAny'],
  id: ['Equal', 'NotEqual', 'GreaterThan', 'GreaterThanOrEqual', 'LessThan', 'LessThanOrEqual', 'Range', 'Any', 'NotAny'],
  date: ['Equal', 'NotEqual', 'GreaterThan', 'GreaterThanOrEqual', 'LessThan', 'LessThanOrEqual', 'DateRange'],
  bool: ['Equal', 'NotEqual']
}

export const DEFAULT_OP: Record<string, string> = {
  select: 'Equal', string: 'Contains', number: 'Equal', id: 'Equal', date: 'DateRange', bool: 'Equal'
}

export const isDateLike = (v: any): boolean => {
  if (v instanceof Date) return true
  if (typeof v === 'string' && /^\d{4}-\d{2}-\d{2}([T ]\d{2}:\d{2}(:\d{2})?)?/.test(v)) {
    return !Number.isNaN(Date.parse(v))
  }
  return false
}

// 从当前已加载数据推断某列的底层值类型（未显式标注 filterType 时兜底）
export const inferTypeFromData = (prop: string, rows: any[]): string => {
  const vals: any[] = []
  for (const r of rows || []) {
    const v = r?.[prop]
    if (v !== null && v !== undefined && v !== '') vals.push(v)
  }
  if (!vals.length) return 'string'
  if (vals.every((v) => typeof v === 'boolean')) return 'bool'
  if (vals.every((v) => typeof v === 'number')) return 'number'
  if (vals.every(isDateLike)) return 'date'
  return 'string'
}

export const filterColumn = (prop: string, columns: any[]) =>
  columns.find((c) => c.prop === prop)

// ID 使用整数比较操作符，但值始终保持字符串，避免 JavaScript Number 丢失精度。
export const isIdField = (prop: string): boolean =>
  prop === 'id' || prop.endsWith('_id')

// 解析字段的过滤类别：select / number / id / date / bool / string
export const filterKind = (col: any, rows: any[]): string => {
  if (!col) return 'string'
  if (col.filterOptions || col.filterType === 'select') return 'select'
  if (col.filterType === 'id' || isIdField(col.prop)) return 'id'
  if (col.filterType === 'number' || col.filterType === 'date') return col.filterType
  if (col.filterType === 'bool' || col.filterType === 'boolean') return 'bool'
  return inferTypeFromData(col.prop, rows)
}

export const kindOf = (prop: string, columns: any[], rows: any[]): string =>
  filterKind(filterColumn(prop, columns), rows)

// 给定过滤行，返回其字段类型允许的操作符选项
export const operatorsFor = (item: FilterRowItem, columns: any[], rows: any[]) => {
  const group = (OPERATOR_GROUPS[filterKind(filterColumn(item.field, columns), rows)] || OPERATOR_GROUPS.string)!
  return group.map((value) => ({ value, label: OPERATOR_LABELS[value] }))
}

export const isRangeOp = (op: string) => op === 'Range'
export const isDateRangeOp = (op: string) => op === 'DateRange'
export const isListOp = (op: string) => op === 'Any' || op === 'NotAny'
export const isMultiOp = (op: string) => isRangeOp(op) || isDateRangeOp(op)

export const defaultOperatorFor = (col: any, rows: any[]): string =>
  DEFAULT_OP[filterKind(col, rows)] || 'Contains'

export const emptyValueFor = (op: string): any => (isMultiOp(op) ? [null, null] : '')

export const hasValue = (item: FilterRowItem): boolean => {
  const v = item.value
  if (isMultiOp(item.operator)) {
    return Array.isArray(v) && v.length === 2 &&
      v.every((x) => x !== null && x !== undefined && String(x).trim() !== '')
  }
  if (Array.isArray(v)) return v.some((x) => x !== null && x !== undefined && String(x).trim() !== '')
  if (typeof v === 'boolean') return true
  return v !== null && v !== undefined && String(v).trim() !== ''
}

export const normalizeValue = (item: FilterRowItem, columns: any[], rows: any[]): any => {
  const kind = filterKind(filterColumn(item.field, columns), rows)
  if (kind === 'date') {
    return isDateRangeOp(item.operator)
      ? localDateRangeToUtc(item.value) ?? item.value
      : localDateTimeToUtc(item.value) ?? item.value
  }
  if (isListOp(item.operator)) {
    const parts = Array.isArray(item.value)
      ? item.value
      : String(item.value).split(',').map((s) => s.trim()).filter((s) => s !== '')
    return parts.map((p) => (kind === 'number' ? Number(p) : String(p)))
  }
  return item.value
}

// 从已应用的 DynamicFilterInfo 还原为可编辑行（本 UI 仅生成一层 And/Or 列表）
export const fromDynamic = (root: any): FilterRowItem[] => {
  if (!root || !Array.isArray(root.Filters)) return []
  return root.Filters.map((f: any) => {
    let value = f.Value
    if (isListOp(f.Operator) && Array.isArray(value)) value = value.join(',')
    else if (value === null || value === undefined) value = emptyValueFor(f.Operator)
    return { field: f.Field, operator: f.Operator, value }
  })
}

// 把可编辑行组装成 DynamicFilterInfo 的叶子数组
export const buildLeaves = (
  draft: FilterRowItem[],
  columns: any[],
  rows: any[]
): Array<{ Field: string; Operator: string; Value: any }> =>
  draft
    .filter((f) => f.field && f.operator && hasValue(f))
    .map((f) => ({ Field: f.field, Operator: f.operator, Value: normalizeValue(f, columns, rows) }))

// ============================================================================
// 分组过滤（任意嵌套）：节点同时含本层叶子 filters 与子分组 groups，
// logic 同时作用于二者。与后端 DynamicFilterInfo（PascalCase）互转。
// ============================================================================

export interface FilterNode {
  logic: string
  filters: FilterRowItem[]
  groups: FilterNode[]
}

export const newLeaf = (): FilterRowItem => ({ field: '', operator: 'Contains', value: '' })

export const newGroup = (): FilterNode => ({ logic: 'And', filters: [newLeaf()], groups: [] })

// 编辑模型 -> DynamicFilterInfo（递归，剪掉空叶子/空组）
export const buildTree = (node: FilterNode, columns: any[], rows: any[]): any => {
  const filters = buildLeaves(node.filters, columns, rows)
  const groups = node.groups
    .map((g) => buildTree(g, columns, rows))
    .filter((g) => g.Filters.length || g.Groups.length)
  return { Logic: node.logic, Filters: filters, Groups: groups }
}

// DynamicFilterInfo -> 编辑模型（递归还原；无 Groups 时视为单层）
export const fromTree = (root: any): FilterNode => ({
  logic: root?.Logic || 'And',
  filters: Array.isArray(root?.Filters) ? fromDynamic(root) : [],
  groups: (root?.Groups || []).map(fromTree)
})

// 递归统计叶子条件总数（用于徽标）
export const countLeaves = (root: any): number =>
  (root?.Filters?.length || 0) +
  (root?.Groups || []).reduce((s: number, g: any) => s + countLeaves(g), 0)
