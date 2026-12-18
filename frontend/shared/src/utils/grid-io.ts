/**
 * 表格服务端导入导出：DataTable 只声明 `io-base`，具体的 HTTP 客户端由应用注入。
 *
 * 这样 shared 组件不用依赖某个应用的 axios 实例，也避免每个页面各自拼请求。
 * 未注入客户端时（如另一个 app 没接这套接口），DataTable 自动退回前端本地 CSV 逻辑。
 */

export interface GridIoClient {
  get<T = unknown>(url: string, config?: unknown): Promise<T>
  post<T = unknown>(url: string, data?: unknown, config?: unknown): Promise<T>
}

export interface GridImportError {
  row: number
  column: string
  message: string
}

export interface GridImportReport {
  dry_run: boolean
  total: number
  valid: number
  inserted: number
  updated: number
  skipped: number
  failed: number
  errors: GridImportError[]
  warnings: string[]
}

let client: GridIoClient | null = null

/** 由应用入口（api/request.ts）注入一次，所有 DataTable 共用。 */
export function configureGridIo(target: GridIoClient | null): void {
  client = target
}

export function gridIoConfigured(): boolean {
  return client !== null
}

export function gridIoClient(): GridIoClient {
  if (!client) throw new Error('表格导入导出服务未初始化')
  return client
}

/** 浏览器时区，后端按它把 UTC 时间渲染成本地时间（非法时后端回落到服务端默认时区）。 */
export function browserTimezone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'Asia/Shanghai'
  } catch {
    return 'Asia/Shanghai'
  }
}

export interface GridExportParams {
  keyword?: string | null
  sortBy?: string | null
  sortOrder?: string | null
  filters?: unknown
}

/** 服务端导出 CSV：直接下载，不在浏览器里拼全表。 */
export async function exportGridCsv(
  ioBase: string,
  params: GridExportParams,
  filename: string
): Promise<void> {
  const blob = await gridIoClient().get<Blob>(`${ioBase}/export`, {
    params: { ...params, tz: browserTimezone() },
    responseType: 'blob',
    timeout: 0
  })
  downloadBlob(blob, `${filename}_${stamp()}.csv`)
}

/** 服务端模板：xlsx（带枚举与关系下拉）。 */
export async function downloadGridTemplate(ioBase: string, filename: string): Promise<void> {
  const blob = await gridIoClient().get<Blob>(`${ioBase}/import-template`, {
    responseType: 'blob',
    timeout: 0
  })
  downloadBlob(blob, `${filename}_导入模板.xlsx`)
}

/** 服务端导入：dryRun 只校验，返回逐行错误。 */
export async function importGrid(
  ioBase: string,
  file: File,
  dryRun: boolean
): Promise<GridImportReport> {
  const form = new FormData()
  form.append('file', file)
  return gridIoClient().post<GridImportReport>(`${ioBase}/import`, form, {
    params: { dryRun },
    timeout: 0
  })
}

function stamp(): string {
  const d = new Date()
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`
}

function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  URL.revokeObjectURL(url)
}
