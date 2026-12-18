/**
 * 公共表格类型定义：DataTable 组件与 TableIO 工具共用。
 * 通过 `@shared/types/table` 引入。
 */

export interface TableOption {
  label: string
  value: any
}

export type FilterType = 'string' | 'number' | 'id' | 'date' | 'bool' | 'enum'

export type TableRow = Record<string, any>

/** 列定义（保持宽松，未声明的自定义字段通过索引签名透传） */
export interface TableColumn {
  prop: string
  label: string
  /** 表头展示用 prop 与后端过滤字段不一致时，指定实际参与过滤的字段 */
  filterProp?: string
  width?: number | string
  minWidth?: number | string
  fixed?: boolean | 'left' | 'right'
  align?: 'left' | 'center' | 'right'
  /** 自定义单元格插槽名，使用时为 `cell-<slot>` */
  slot?: string
  formatter?: (row: any, index?: number) => string
  sortable?: boolean
  overflow?: boolean
  /** 操作列标记 */
  action?: boolean
  exportable?: boolean
  importable?: boolean
  /** 过滤器候选项（枚举/布尔等） */
  filterOptions?: TableOption[]
  filterType?: FilterType
  /** 本地 CSV 导入时的单元格类型校验（仅非空值生效）；缺省按文本，非法值在上传解析阶段拦截 */
  importType?: 'integer' | 'number' | 'date' | 'boolean'
  /** 底部合计方式：true/'sum' 求和，或 avg/max/min；需 DataTable 开启 showSummary */
  summary?: boolean | 'sum' | 'avg' | 'max' | 'min'
  /** server 模式下服务端 summary 里的字段名，默认同 prop */
  summaryKey?: string
  /** 合计单元格自定义格式化（如分→元）；client 模式入参为汇总值与当前页行，server 模式仅汇总值 */
  summaryFormatter?: (value: number, rows: TableRow[]) => string
  [key: string]: any
}
