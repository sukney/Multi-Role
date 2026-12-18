import type { TableColumn, TableRow } from '../types/table'
import { fmtTime } from './format'

export interface ExportCsvOptions {
  columns: TableColumn[]
  rows: TableRow[]
  filename?: string
}

export interface DownloadTemplateOptions {
  columns: TableColumn[]
  filename?: string
}

export interface ImportFileOptions {
  file?: File | null
  columns: TableColumn[]
}

export interface ParsedCsv {
  headers: string[]
  rows: string[][]
}

/** 本地 CSV 导入的逐行类型错误（行号与 Excel/CSV 物理行一致，表头为第 1 行） */
export interface ImportValidationError {
  row: number
  column: string
  message: string
}

/** importFile 解析结果：数据行 + 类型错误（错误行仍保留在 rows 中，由 UI 决定是否阻止提交） */
export interface ImportFileResult {
  rows: Record<string, string>[]
  errors: ImportValidationError[]
}

/**
 * 表格导入/导出公共类。
 * 统一使用带 BOM 的 UTF-8 CSV（Excel 可直接打开），无需引入额外依赖。
 * - downloadTemplate：按列定义生成导入模板
 * - exportCsv：按当前列设置导出数据
 * - importFile：解析用户上传的 CSV（按列标题映射为实体字段）
 */
export class TableIO {
  /** 导出数据为 CSV */
  static exportCsv({ columns, rows, filename }: ExportCsvOptions): void {
    const cols = (columns || []).filter((c) => !c.action && c.exportable !== false)
    const header = cols.map((c) => TableIO.escape(c.label ?? c.prop))
    const body = (rows || []).map((row) =>
      cols.map((c) => {
        const value = c.formatter
          ? c.formatter(row)
          : c.filterType === 'date' ? fmtTime(row[c.prop]) : row[c.prop]
        return TableIO.escape(TableIO.display(value))
      })
    )
    const csv = [header.join(','), ...body.map((r) => r.join(','))].join('\r\n')
    TableIO.downloadBlob(new Blob([`\ufeff${csv}`], { type: 'text/csv;charset=utf-8' }),
      TableIO.fileName(filename))
  }

  /** 下载导入模板（仅表头） */
  static downloadTemplate({ columns, filename }: DownloadTemplateOptions): void {
    const cols = (columns || []).filter((c) => !c.action && c.importable !== false)
    const header = cols.map((c) => TableIO.escape(c.label ?? c.prop))
    const csv = header.join(',')
    TableIO.downloadBlob(new Blob([`\ufeff${csv}`], { type: 'text/csv;charset=utf-8' }),
      `${filename}_导入模板.csv`)
  }

  /**
   * 解析上传文件，返回 [{ 字段名: 值 }]，字段名取列定义中的 prop。
   * 支持表头为列标题或字段名两种写法。
   */
  static async importFile({ file, columns }: ImportFileOptions): Promise<ImportFileResult> {
    if (!file) throw new Error('请选择导入文件')
    const text = await TableIO.readText(file)
    const { headers, rows } = TableIO.parseCsv(text)
    const cols = (columns || []).filter((c) => !c.action && c.importable !== false)
    const colByProp = new Map(cols.map((c) => [c.prop, c]))

    const indexByProp: Record<string, number> = {}
    headers.forEach((h, i) => {
      const name = String(h || '').trim()
      const hit = cols.find((c) => name === (c.label ?? c.prop) || name === c.prop)
      if (hit) indexByProp[hit.prop] = i
    })
    if (Object.keys(indexByProp).length === 0)
      throw new Error('导入文件的表头与模板不一致，请先下载模板填写')

    const errors: ImportValidationError[] = []
    const items: Record<string, string>[] = []
    rows.forEach((cells, rowIndex) => {
      // 跳过整行空白；行号按 CSV 物理行计算（表头第 1 行，数据从第 2 行起）
      if (!cells.some((c) => String(c ?? '').trim() !== '')) return
      const rowNo = rowIndex + 2
      const item: Record<string, string> = {}
      for (const [prop, idx] of Object.entries(indexByProp)) {
        const value = cells[idx] ?? ''
        item[prop] = value
        const column = colByProp.get(prop)
        const type = column?.importType
        if (type && String(value ?? '').trim() !== '') {
          const message = TableIO.validateImportCell(type, value, column?.label ?? prop)
          if (message) errors.push({ row: rowNo, column: column?.label ?? prop, message })
        }
      }
      items.push(item)
    })
    return { rows: items, errors }
  }

  /**
   * 校验单个导入单元格的类型；合法返回 null，非法返回中文原因。
   * 仅对非空值调用，空值交由业务 handler / 必填规则处理。
   */
  static validateImportCell(
    type: NonNullable<TableColumn['importType']>,
    raw: string,
    label: string
  ): string | null {
    const value = String(raw ?? '').trim()
    if (!value) return null
    switch (type) {
      case 'integer':
        return /^[+-]?\d+$/.test(value)
          ? null
          : `「${label}」必须为整数，当前值「${value}」不是数字`
      case 'number':
        return /^[+-]?\d+(\.\d+)?$/.test(value)
          ? null
          : `「${label}」必须为数字，当前值「${value}」不是合法数值`
      case 'boolean': {
        const accepted = ['是', '否', 'true', 'false', '1', '0', 'yes', 'no', 'y', 'n', 'on', 'off']
        return accepted.includes(value.toLowerCase())
          ? null
          : `「${label}」必须为 是/否（或 true/false、1/0），当前值「${value}」`
      }
      case 'date':
        return /^\d{4}[-/]\d{1,2}[-/]\d{1,2}([ T]\d{1,2}:\d{2}(:\d{2})?)?$/.test(value)
          ? null
          : `「${label}」必须为日期（如 2026-12-13），当前值「${value}」`
      default:
        return null
    }
  }

  /** 读取文本文件（自动去掉 BOM） */
  static async readText(file: File): Promise<string> {
    const text = await file.text()
    return text.replace(/^\ufeff/, '')
  }

  /** 解析 CSV 文本（支持引号包裹、转义引号、CRLF） */
  static parseCsv(text: string): ParsedCsv {
    const rows: string[][] = []
    let row: string[] = []
    let cell = ''
    let quoted = false

    for (let i = 0; i < text.length; i++) {
      const ch = text[i]
      if (quoted) {
        if (ch === '"') {
          if (text[i + 1] === '"') { cell += '"'; i++ } else quoted = false
        } else {
          cell += ch
        }
        continue
      }
      if (ch === '"') { quoted = true; continue }
      if (ch === ',') { row.push(cell); cell = ''; continue }
      if (ch === '\r') continue
      if (ch === '\n') { row.push(cell); rows.push(row); row = []; cell = ''; continue }
      cell += ch
    }
    if (cell !== '' || row.length) { row.push(cell); rows.push(row) }

    if (rows.length === 0) return { headers: [], rows: [] }
    return { headers: rows[0] ?? [], rows: rows.slice(1) }
  }

  /**
   * 将任意单元格值转为可读文本（导出/模板通用）。
   * 递归处理数组与对象，避免出现 [object Object]：
   * - 数组：逐项转换后用「、」连接；
   * - 对象：优先取常见展示字段（name/label/title/text，附带 slug/code 括注），否则回退 JSON。
   */
  static display(value: unknown): string {
    if (value === null || value === undefined) return ''
    if (value instanceof Date) {
      const p = (n: number) => String(n).padStart(2, '0')
      return `${value.getFullYear()}-${p(value.getMonth() + 1)}-${p(value.getDate())} `
        + `${p(value.getHours())}:${p(value.getMinutes())}:${p(value.getSeconds())}`
    }
    if (typeof value === 'boolean') return value ? '是' : '否'
    if (typeof value === 'number' || typeof value === 'string') return String(value)
    if (Array.isArray(value)) {
      return value.map((v) => TableIO.display(v)).filter((s) => s !== '').join('、')
    }
    if (typeof value === 'object') {
      const obj = value as Record<string, unknown>
      for (const key of ['name', 'label', 'title', 'text']) {
        const v = obj[key]
        if (typeof v === 'string' || typeof v === 'number') {
          const code = obj.slug ?? obj.code
          const base = String(v)
          return typeof code === 'string' || typeof code === 'number'
            ? `${base}（${code}）`
            : base
        }
      }
      try { return JSON.stringify(value) } catch { return String(value) }
    }
    return String(value)
  }

  static escape(value: unknown): string {
    const text = String(value ?? '')
    return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
  }

  static fileName(name?: string): string {
    const d = new Date()
    const p = (n: number) => String(n).padStart(2, '0')
    const stamp = `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`
      + `${p(d.getHours())}${p(d.getMinutes())}`
    return `${name || '数据'}_${stamp}.csv`
  }

  static downloadBlob(blob: Blob, filename: string): void {
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = filename
    document.body.appendChild(a)
    a.click()
    document.body.removeChild(a)
    URL.revokeObjectURL(url)
  }
}
