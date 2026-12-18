<template>
  <div class="data-table">
    <!-- 工具栏 -->
    <div class="dt-toolbar">
      <div class="dt-toolbar-main">
        <slot name="toolbar" />
      </div>
      <!-- 工具栏右侧动作区 -->
      <div class="dt-toolbar-actions">
        <!-- 搜索区：默认通用关键字查询 + 查询按钮；可用 #search 插槽自定义多个查询控件 -->
        <slot
          name="search"
          :keyword="keyword"
          :set-keyword="setKeyword"
          :search="onKeywordSearch"
          :reload="load"
        >
          <el-input
            v-if="filterable"
            v-model="keyword"
            class="dt-keyword-input"
            :placeholder="t('table.keyword')"
            clearable
            :prefix-icon="Search"
            @keyup.enter="onKeywordSearch"
            @clear="onKeywordSearch"
          />
          <el-button
            v-if="filterable"
            type="primary"
            :icon="Search"
            @click="onKeywordSearch"
          >{{ t('common.query') }}</el-button>
        </slot>
        <el-popover
          v-if="filterable && filterPanel"
          v-model:visible="filterVisible"
          placement="bottom-end"
          :width="groupable ? 760 : 640"
          :teleported="true"
          trigger="click"
          popper-class="filter-popper"
        >
          <template #reference>
            <el-button :icon="Filter">
              {{ t('table.filter') }}<span v-if="activeFilterCount" class="dt-badge">{{ activeFilterCount }}</span>
            </el-button>
          </template>
          <div class="filter-pop-title">{{ t('table.filter') }}</div>
          <template v-if="!groupable">
            <div class="filter-logic">
              <span class="filter-logic-label">{{ t('table.relation') }}</span>
              <el-radio-group v-model="filterLogic" size="small">
                <el-radio-button value="And">{{ t('table.and') }}</el-radio-button>
                <el-radio-button value="Or">{{ t('table.or') }}</el-radio-button>
              </el-radio-group>
              <span class="filter-tip">{{ t('table.combineHint') }}</span>
            </div>
            <el-button link type="primary" :icon="Plus" @click="addFilter">{{ t('table.addFilter') }}</el-button>
            <div v-for="(item, idx) in extraFilters" :key="'full-' + idx">
              <FilterRow
                :item="item"
                :columns="colState"
                :rows="list"
                show-remove
                @remove="removeFilterRow(idx)"
              />
            </div>
            <el-empty v-if="!extraFilters.length" :description="t('table.noFilters')" :image-size="60" />
          </template>
          <FilterGroupEditor v-else :node="draftRoot" :columns="colState" :rows="list" :depth="0" />
          <div class="filter-popper-footer">
            <el-button size="small" @click="resetFilter">{{ t('table.clear') }}</el-button>
            <el-button size="small" type="primary" @click="applyFilter">{{ t('table.apply') }}</el-button>
          </div>
        </el-popover>
        <el-button v-if="importable" :icon="Upload" @click="openImport">{{ t('table.import') }}</el-button>
        <el-button v-if="exportable" :icon="Download" :loading="exporting" @click="onExport">{{ t('table.export') }}</el-button>
         <slot name="toolbar-actions" />
      </div>
    </div>

    <!-- 表格 -->
    <div class="dt-table-wrap">
    <el-table
      v-loading="loading"
      :data="list"
      :row-key="rowKey"
      :size="tableSize"
      :border="border"
      :stripe="stripe"
      :empty-text="displayEmptyText"
      :height="maxHeight ? undefined : '100%'"
      :max-height="maxHeight"
      :style="tableMinHeightStyle"
      :default-expand-all="tree"
      :tree-props="{ children: 'children' }"
      :show-summary="showSummary || !!summaryMethod"
      :summary-method="summaryMethod || (summaryMode === 'server' ? serverSummaryMethod : defaultSummaryMethod)"
      @sort-change="onSortChange"
      @row-dblclick="emit('row-dblclick', $event)"
    >
      <el-table-column
        v-for="col in visibleColumns"
        :key="col.prop"
        :prop="col.prop"
        :label="translateTableText(col.label)"
        :width="col.width"
        :min-width="col.minWidth"
        :fixed="col.fixedRight ? 'right' : (col.fixed || false)"
        :align="col.align || 'left'"
        :show-overflow-tooltip="col.overflow !== false"
        :sortable="col.sortable ? 'custom' : false"
      >
        <template #default="scope">
          <slot
            v-if="col.slot"
            :name="`cell-${col.slot}`"
            :row="scope.row"
            :index="scope.$index"
          />
          <template v-else-if="col.formatter">{{ col.formatter(scope.row, scope.$index) }}</template>
          <template v-else-if="col.filterType === 'date'">{{ fmtTime(scope.row[col.prop]) }}</template>
          <template v-else>{{ scope.row[col.prop] }}</template>
        </template>
      </el-table-column>

      <el-table-column
        v-for="col in actionColumns"
        :key="col.prop || 'actions'"
        :label="translateTableText(col.label)"
        :width="col.width"
        :fixed="col.fixed || 'right'"
        align="center"
      >
        <template #default="scope">
          <slot :name="col.slot || 'actions'" :row="scope.row" :index="scope.$index" />
        </template>
      </el-table-column>

    </el-table>
      <div v-if="!loading && list.length === 0" class="dt-empty-overlay">
        <el-empty :description="displayEmptyText" :image-size="80" />
      </div>
    </div>

    <!-- 底部栏：分页居左 + 工具按钮居右 -->
    <div class="dt-footer">
      <el-pagination
        v-if="pageable"
        :size="tableSize"
        layout="total, sizes, prev, pager, next, jumper"
        :total="total"
        :page-sizes="pageSizes"
        v-model:current-page="page.page"
        v-model:page-size="page.pageSize"
        @size-change="onSizeChange"
        @current-change="load"
      />
      <div class="dt-tools">
        <el-popover v-model:visible="columnVisible" placement="top-end" :width="380" :teleported="true" trigger="click" popper-class="cs-popper" :popper-options="{ modifiers: [{ name: 'computeStyles', options: { gpuAcceleration: false } }] }" @show="initColumnDrafts">
          <template #reference>
            <el-button :icon="Operation" text :title="t('table.columnSettings')" />
          </template>
          <div class="cs-title">{{ t('table.columnSettings') }}</div>
          <div class="cs-header">
            <span class="cs-col cs-drag-h"></span>
            <span class="cs-col cs-show-h">{{ t('table.show') }}</span>
            <span class="cs-col cs-name-h">{{ t('table.name') }}</span>
            <span class="cs-col cs-width-h">{{ t('table.width') }}</span>
            <span class="cs-col cs-sort-h">{{ t('table.sort') }}</span>
            <span class="cs-col cs-fix-h">{{ t('table.fixed') }}</span>
          </div>
          <div class="cs-list">
            <div
              v-for="(col, idx) in draftColumns"
              :key="col.prop || col.label"
              class="cs-row"
              :class="{ 'cs-dragging': csDragIdx === idx, 'cs-drag-over': csDragOverIdx === idx && csDragIdx !== idx }"
              draggable="true"
              @dragstart="onColDragStart(idx, $event)"
              @dragover.prevent="onColDragOver(idx)"
              @dragleave="csDragOverIdx = -1"
              @drop.prevent="onColDrop(idx)"
              @dragend="onColDragEnd"
            >
              <span class="cs-col cs-drag-h">
                <span class="cs-drag-icon" @mousedown="csHandleActive = true" @mouseup="csHandleActive = false">
                  <el-icon class="cs-arrow"><ArrowUp /></el-icon>
                  <el-icon class="cs-arrow"><ArrowDown /></el-icon>
                </span>
              </span>
              <span class="cs-col cs-show-h"><el-switch v-model="col.visible" :disabled="col.action" size="small" /></span>
              <span class="cs-col cs-name-h" :class="{ muted: !col.visible }">{{ translateTableText(col.label) }}</span>
              <span class="cs-col cs-width-h">
                <el-input v-model="col.width" size="small" placeholder="auto" class="cs-width-input" />
              </span>
              <span class="cs-col cs-sort-h"><el-switch v-model="col.sortable" :disabled="col.action || col.sortableSupported === false" size="small" /></span>
              <span class="cs-col cs-fix-h"><el-switch v-model="col.fixedRight" :disabled="col.action" size="small" /></span>
            </div>
          </div>
          <div class="cs-footer">
            <el-button size="small" @click="resetColumnSetting">{{ t('common.reset') }}</el-button>
            <el-button size="small" type="primary" @click="saveColumnSetting">{{ t('common.save') }}</el-button>
          </div>
        </el-popover>
        <el-popover v-model:visible="tableVisible" placement="top-end" :width="260" :teleported="true" trigger="click" popper-class="cs-popper" :popper-options="{ modifiers: [{ name: 'computeStyles', options: { gpuAcceleration: false } }] }" @show="openTableSetting">
          <template #reference>
            <el-button :icon="Setting" text :title="t('tableSettings.title')" />
          </template>
          <div class="ts-pop-title">{{ t('tableSettings.title') }}</div>
          <div class="ts-row">
            <span class="ts-label">{{ t('tableSettings.size') }}</span>
            <el-radio-group v-model="draftSize" size="small">
              <el-radio-button value="large">{{ t('tableSettings.large') }}</el-radio-button>
              <el-radio-button value="default">{{ t('tableSettings.medium') }}</el-radio-button>
              <el-radio-button value="small">{{ t('tableSettings.small') }}</el-radio-button>
            </el-radio-group>
          </div>
          <div class="ts-row">
            <span class="ts-label">{{ t('tableSettings.style') }}</span>
            <el-checkbox v-model="draftBorder" size="small">{{ t('tableSettings.border') }}</el-checkbox>
            <el-checkbox v-model="draftStripe" size="small">{{ t('tableSettings.striped') }}</el-checkbox>
          </div>
          <div class="ts-pop-footer">
            <el-button size="small" @click="resetTableSetting">{{ t('common.reset') }}</el-button>
            <el-button size="small" type="primary" @click="saveTableSetting">{{ t('common.save') }}</el-button>
          </div>
        </el-popover>
        <el-button :icon="Refresh" text :title="t('tableSettings.refresh')" @click="reload" />
      </div>
    </div>





    <!-- 导入 -->
    <ResizableDialog v-model="importVisible" :title="t('tableSettings.importData')" width="520px" append-to-body destroy-on-close>
      <div class="import-tip">
        {{ t('tableSettings.importHint') }}
      </div>
      <div class="import-actions">
        <el-button :icon="Download" @click="downloadTemplate">{{ t('tableSettings.downloadTemplate') }}</el-button>
        <el-button :icon="FolderOpened" @click="fileInputRef?.click()">{{ t('tableSettings.chooseFile') }}</el-button>
        <span class="import-file">{{ importFile ? importFile.name : t('tableSettings.noFile') }}</span>
        <input
          ref="fileInputRef"
          type="file"
          :accept="importServerIo ? '.csv,.xlsx' : '.csv,text/csv'"
          style="display: none"
          @change="onFileChange"
        />
      </div>
      <div v-if="importServerIo && importChecking" class="import-preview">正在校验文件，请稍候…</div>
      <div v-else-if="importServerIo && importReport" class="import-report">
        <div class="import-report-line">
          共 {{ importReport.total }} 行，可导入 {{ importReport.valid }} 行
          <span v-if="importReport.failed" class="import-report-fail">，{{ importReport.failed }} 行有问题</span>
        </div>
        <div v-for="(item, index) in importReport.errors.slice(0, 5)" :key="index" class="import-error">
          第 {{ item.row }} 行 · {{ item.column || '整行' }}：{{ item.message }}
        </div>
        <div v-if="importReport.warnings.length" class="import-warn">
          提示：{{ importReport.warnings.join('；') }}
        </div>
      </div>
      <div v-else-if="importPreview.length" class="import-preview">
        {{ t('tableSettings.parsedRows', { count: importPreview.length }) }}
      </div>
      <div v-if="!importServerIo && importErrors.length" class="import-report">
        <div class="import-report-line">
          发现 {{ importErrors.length }} 处类型错误，请修正后重新选择文件
        </div>
        <div v-for="(item, index) in importErrors.slice(0, 5)" :key="index" class="import-error">
          第 {{ item.row }} 行 · {{ item.column }}：{{ item.message }}
        </div>
      </div>
      <template #footer>
        <el-button @click="importVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button
          type="primary"
          :loading="importLoading"
          :disabled="!importFile || (importServerIo ? (!importReport || importReport.valid === 0) : importErrors.length > 0)"
          @click="submitImport"
        >
          {{ t('tableSettings.startImport') }}
        </el-button>
      </template>
    </ResizableDialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import {
  ArrowDown, ArrowUp, Download, Filter, FolderOpened,
  Operation, Plus, Refresh, Search, Setting, Upload
} from '@element-plus/icons-vue'
import { TableIO, type ImportValidationError } from '../utils/table-io'
import {
  downloadGridTemplate,
  exportGridCsv,
  gridIoConfigured,
  importGrid,
  type GridImportReport
} from '../utils/grid-io'
import { t, translateServerMessage, translateTableText } from '../i18n'
import { fmtTime } from '../utils/format'
import { clearTableSettings, loadTableSettings, saveTableSettings } from '../utils/table-settings'
import type { TableSize } from '../utils/table-settings'
import type { TableColumn } from '../types/table'
import ResizableDialog from './ResizableDialog.vue'
import FilterRow from './FilterRow.vue'
import FilterGroupEditor from './FilterGroupEditor.vue'
import {
  buildLeaves,
  buildTree,
  countLeaves,
  fromDynamic,
  fromTree,
  newGroup,
  type FilterNode
} from '../utils/dynamic-filter'

interface Props {
  /** 列定义 */
  columns: TableColumn[]
  /** 取数函数：({ page, pageSize, sortBy, sortOrder, filters, ...params }) => { items, total } | [] */
  fetch: (query?: any) => any
  /** 额外查询参数（如关键字），变化时自动重新加载 */
  params?: Record<string, any>
  rowKey?: string
  /** 本地设置持久化的唯一键（按页面区分，如 platform.users） */
  storageKey: string
  /** 导出/模板文件名 */
  title?: string
  pageable?: boolean
  /** 树形表格：数据行通过 children 字段嵌套展示 */
  tree?: boolean
  pageSizes?: number[]
  exportable?: boolean
  importable?: boolean
  /**
   * 服务端导入导出基地址（如 `/users/grid`）。
   * 设置后导出/模板/导入都走 `${ioBase}/export|import-template|import`，由后端流式生成，
   * 浏览器不再拼 CSV；不设置则沿用前端本地 CSV 逻辑。
   */
  ioBase?: string
  /**
   * 导入专用服务端基地址（如 `/users/grid`）。
   * 设置后模板下载 / 上传导入走 `${importIoBase}/import-template|import`；不设置时回退 ioBase。
   * 导出仍只由 ioBase 决定，二者解耦，适用于「导入走业务专用端点、但没有 grid 导出」的页面。
   */
  importIoBase?: string
  /** 导入处理函数：(rows) => Promise<void|{ success, failed }>；不传则只抛出 import 事件 */
  importHandler?: ((rows: any[]) => Promise<any>) | null
  /**
   * 导入专用列定义（本地 CSV 模式的模板表头与解析映射依据）。
   * 不传时回退到当前可见列；用于导入字段多于列表展示列（如有效期起止、电话、备注）的场景。
   * 服务端 ioBase 模式由后端模板决定，此属性不生效。
   */
  importColumns?: TableColumn[]
  filterable?: boolean
  /**
   * 是否显示「过滤器」弹层。用于后端接口不认通用 filters 的页面（如消息中心 / 翻译 /
   * 小程序账号等自定义查询接口）：保留关键字搜索，但不再暴露注定无效的字段过滤入口。
   */
  filterPanel?: boolean
  /** 表格最大高度（如 '65vh' / 数字 px）；设置后表头固定、行内容在表格内滚动，适用于弹窗等无界高容器 */
  maxHeight?: number | string
  /** 表格最小高度（如 '50vh' / 数字 px）；行数较少时仍保留该高度，避免弹窗等容器随内容塌陷 */
  minHeight?: number | string
  /** 外部注入的过滤叶子条件（与内置 Popover 过滤以 AND 合并），供列表页自定义查询使用 */
  externalFilters?: Array<{ Field: string; Operator: string; Value: any }>
  /** 过滤器是否启用分组（任意嵌套 AND/OR）；默认 false 保持单层过滤 */
  groupable?: boolean
  emptyText?: string
  /** 显示表格底部合计行（el-table show-summary）；列用 summary 标记汇总方式 */
  showSummary?: boolean
  /** 合计行最左侧标签，默认「合计」 */
  summaryLabel?: string
  /**
   * 合计数据源：
   * - client（默认）：前端对当前页 list 求和（el-table 原生口径，跨页不累计）；
   * - server：使用 fetch 响应里的 `summary`（服务端跨页/按筛选聚合），列用 summaryFormatter 格式化。
   */
  summaryMode?: 'client' | 'server'
  /** 完全自定义合计方法，传入后优先于内置声明式汇总（签名同 el-table summary-method） */
  summaryMethod?: ((param: { columns: any[]; data: any[] }) => string[]) | null
}

const props = withDefaults(defineProps<Props>(), {
  params: () => ({}),
  rowKey: 'id',
  title: '数据',
  pageable: true,
  tree: false,
  pageSizes: () => [20, 50, 100, 500, 1000],
  exportable: true,
  importable: false,
  ioBase: '',
  importIoBase: '',
  importHandler: null,
  importColumns: () => [],
  filterable: true,
  filterPanel: true,
  externalFilters: () => [],
  groupable: false,
  emptyText: '暂无数据',
  showSummary: false,
  summaryLabel: '合计',
  summaryMode: 'client',
  summaryMethod: null
})

const emit = defineEmits<{
  import: [rows: any[]]
  loaded: [payload: any]
  'row-dblclick': [row: any]
}>()

const list = ref<any[]>([])
const total = ref(0)
// server 模式下由 fetch 响应带回的服务端合计（键 = 列 prop 或 summaryKey）
const serverSummary = ref<Record<string, number> | null>(null)
const loading = ref(false)
const exporting = ref(false)
const page = reactive({ page: 1, pageSize: 20 })
const sort = reactive<{ sortBy: string | null; sortOrder: 'asc' | 'desc' | null }>({
  sortBy: null,
  sortOrder: null
})
const filters = ref<any>(null) // 应用后的 DynamicFilterInfo 对象（{ Logic, Filters:[...] }）或 null
const filterLogic = ref('And')
const keyword = ref('') // 关键字模糊查询（名称 / 编码），随 queryArgs 下发

// el-table 无原生 min-height，通过根元素 style 强制最小高度（数字按 px 处理）
const tableMinHeightStyle = computed(() => {
  const v = props.minHeight
  if (v === undefined || v === null || v === '') return undefined
  return { minHeight: typeof v === 'number' ? `${v}px` : v }
})

const colState = ref<any[]>([])
const tableSize = ref<TableSize>('small')
const border = ref(false)
const stripe = ref(true)

const columnVisible = ref(false)
const tableVisible = ref(false)
const filterVisible = ref(false)
const draftColumns = ref<any[]>([])
const draftSize = ref<TableSize>('small')
const draftBorder = ref(false)
const draftStripe = ref(true)
const draftFilters = ref<any[]>([])
// 分组模式下的过滤编辑模型（根节点）
const draftRoot = ref<FilterNode>(newGroup())

const importVisible = ref(false)
const importFile = ref<File | null>(null)
const importPreview = ref<Record<string, any>[]>([])
const importLoading = ref(false)
const importChecking = ref(false)
const importReport = ref<GridImportReport | null>(null)
const importErrors = ref<ImportValidationError[]>([])
const fileInputRef = ref<any>(null)

/* ---- 动态过滤：纯逻辑见 utils/dynamic-filter，行编辑 UI 见 FilterRow.vue ---- */
const activeFilterCount = computed(() =>
  props.groupable ? countLeaves(filters.value) : filters.value?.Filters?.length || 0
)

const visibleColumns = computed(() => colState.value.filter((c) => c.visible && !c.action))
const actionColumns = computed(() => colState.value.filter((c) => c.action))

// ── 底部合计（通用声明式）─────────────────────────────────────
// el-table summary-method：columns 为实际渲染列（含操作列），data 为当前页行。
// 列定义在 props.columns 上（colState 只保留可见性/宽度，不带 summary 配置）。
function summarizeColumn(cfg: TableColumn, rows: any[]): string {
  const values = rows.map((r) => Number(r[cfg.prop])).filter((n) => Number.isFinite(n))
  const mode = cfg.summary === true || cfg.summary === 'sum' ? 'sum' : cfg.summary
  let value = 0
  if (mode === 'avg') {
    value = values.length ? values.reduce((a, b) => a + b, 0) / values.length : 0
  } else if (mode === 'max') {
    value = values.length ? Math.max(...values) : 0
  } else if (mode === 'min') {
    value = values.length ? Math.min(...values) : 0
  } else {
    value = values.reduce((a, b) => a + b, 0)
  }
  if (typeof cfg.summaryFormatter === 'function') return cfg.summaryFormatter(value, rows)
  return Number.isInteger(value) ? String(value) : value.toFixed(2)
}

function defaultSummaryMethod({ columns, data }: { columns: any[]; data: any[] }): string[] {
  const rows = Array.isArray(data) ? data : []
  const result: string[] = columns.map(() => '')
  // 先填各标记列的汇总值
  columns.forEach((col, idx) => {
    const cfg = props.columns.find((c) => c.prop === col.property)
    if (cfg && cfg.summary) result[idx] = summarizeColumn(cfg, rows)
  })
  // 「合计」标签放在第一个未参与汇总的数据列（跳过操作列）；找不到则放第一个数据列
  const isDataCol = (col: any) => !!col.property && col.property !== 'actions'
  const labelIdx = columns.findIndex(
    (col) => isDataCol(col) && !props.columns.find((c) => c.prop === col.property)?.summary,
  )
  const target = labelIdx >= 0 ? labelIdx : columns.findIndex(isDataCol)
  if (target >= 0) result[target] = props.summaryLabel
  return result
}

// server 模式：数值来自 fetch 响应的 summary（服务端跨页聚合），列只负责显示与格式化。
function serverSummaryMethod({ columns }: { columns: any[]; data: any[] }): string[] {
  // 后端尚未返回 summary（如旧接口）时兜底回退当前页求和，避免合计行空白。
  if (!serverSummary.value) return defaultSummaryMethod({ columns, data: list.value })
  const result: string[] = columns.map(() => '')
  columns.forEach((col, idx) => {
    const cfg = props.columns.find((c) => c.prop === col.property)
    if (cfg && cfg.summary) {
      const key = cfg.summaryKey || cfg.prop
      const raw = Number(serverSummary.value?.[key] ?? 0)
      result[idx] =
        typeof cfg.summaryFormatter === 'function'
          ? cfg.summaryFormatter(raw, [])
          : Number.isInteger(raw)
            ? String(raw)
            : raw.toFixed(2)
    }
  })
  const isDataCol = (col: any) => !!col.property && col.property !== 'actions'
  const labelIdx = columns.findIndex(
    (col) => isDataCol(col) && !props.columns.find((c) => c.prop === col.property)?.summary,
  )
  const target = labelIdx >= 0 ? labelIdx : columns.findIndex(isDataCol)
  if (target >= 0) result[target] = props.summaryLabel
  return result
}
const displayEmptyText = computed(() =>
  props.emptyText === '暂无数据' ? t('common.noData') : props.emptyText
)

/** 合并默认列定义与本地设置 */
const initColumns = () => {
  const saved = loadTableSettings(props.storageKey)
  const savedCols = saved?.columns || {}
  // 旧快照（无版本号）在升级时重新套用新默认（可排序 / 小尺寸），保留列宽/顺序/显隐等自定义
  const upgraded = ((saved as any)?.__v ?? 0) < 2
  const defaults = props.columns.map((col, idx) => ({
    ...col,
    visible: col.visible ?? true,
    width: col.width,
    sortable: col.action ? false : (col.sortable ?? true),
    sortableSupported: col.action ? false : col.sortable !== false,
    fixedRight: (col.fixed || null) === 'right',
    order: idx
  }))
  colState.value = defaults
    .map((col) => {
      const s: any = (savedCols as any)[col.prop || col.label] || {}
      return {
        ...col,
        visible: col.action ? true : (s.visible ?? col.visible),
        width: s.width ?? col.width,
        sortable:
          col.action || col.sortableSupported === false
            ? false
            : upgraded
              ? col.sortable
              : (s.sortable ?? col.sortable),
        fixedRight: col.action ? true : (s.fixedRight ?? col.fixedRight),
        order: s.order ?? col.order
      }
    })
    .sort((a, b) => a.order - b.order)

  tableSize.value = upgraded ? 'small' : (saved?.size ?? 'small')
  border.value = saved?.border ?? false
  stripe.value = saved?.stripe ?? true
}

const snapshot = () => ({
  __v: 2,
  size: tableSize.value,
  border: border.value,
  stripe: stripe.value,
  columns: Object.fromEntries(
    colState.value.map((c, idx) => [
      c.prop || c.label,
      { visible: c.visible, width: c.width, sortable: c.sortable, fixedRight: c.fixedRight, order: idx }
    ])
  )
})

const normalize = (res: any) => {
  if (Array.isArray(res)) return { items: res, total: res.length, summary: null }
  return {
    items: res?.items || [],
    total: res?.total || 0,
    summary: res?.summary ?? null,
  }
}

/** 展示列 prop 与后端过滤字段不一致时，把过滤条件映射回真实字段。 */
const remapFilterFields = (node: any): any => {
  if (!node) return node
  const fieldMap = new Map(
    props.columns.filter((col) => col.filterProp).map((col) => [col.prop, col.filterProp])
  )
  return {
    ...node,
    Filters: (node.Filters || []).map((leaf: any) => ({
      ...leaf,
      Field: fieldMap.get(leaf.Field) || leaf.Field
    })),
    Groups: (node.Groups || []).map(remapFilterFields)
  }
}

const queryArgs = () => {
  // 内置 Popover 过滤与外部注入条件（列表页自定义查询）合并
  const external = props.externalFilters || []
  const uiFilters = remapFilterFields(filters.value)
  let dyn: any = null
  if (props.groupable) {
    // 分组模式：外部自定义搜索叶子始终作为顶层 AND 精修，独立于用户分组根 Logic。
    // 同时存在时把用户整棵树括号化放进 Groups，外部叶子置于顶层 Filters。
    const root = uiFilters
    const hasRoot = root && ((root.Filters?.length || 0) + (root.Groups?.length || 0) > 0)
    if (hasRoot && external.length) {
      dyn = { Logic: 'And', Filters: external, Groups: [root] }
    } else if (hasRoot) {
      dyn = root
    } else if (external.length) {
      dyn = { Logic: 'And', Filters: external, Groups: [] }
    }
  } else {
    const leaves = [...(uiFilters?.Filters || []), ...external]
    dyn = leaves.length ? { Logic: uiFilters?.Logic || 'And', Filters: leaves } : null
  }
  return {
    page: page.page,
    pageSize: page.pageSize,
    sortBy: sort.sortBy,
    sortOrder: sort.sortOrder,
    filters: dyn ? JSON.stringify(dyn) : null,
    keyword: keyword.value.trim() || undefined,
    ...props.params
  }
}

const load = async () => {
  loading.value = true
  try {
    const data = normalize(await props.fetch(queryArgs()))
    list.value = data.items
    total.value = data.total
    serverSummary.value = data.summary ?? null
    emit('loaded', data)
  } finally {
    loading.value = false
  }
}

const reload = () => load()

const refresh = () => {
  page.page = 1
  load()
}

const onSortChange = ({ prop, order }: { prop?: string; order?: string | null }) => {
  sort.sortBy = order && prop ? prop : null
  sort.sortOrder = order === 'ascending' ? 'asc' : order === 'descending' ? 'desc' : null
  page.page = 1
  load()
}

const onSizeChange = () => {
  page.page = 1
  load()
}

/* ---------------- 列设置 ---------------- */
/* ---------------- 列设置拖拽排序 ---------------- */
const csHandleActive = ref(false)
const csDragIdx = ref(-1)
const csDragOverIdx = ref(-1)

const onColDragStart = (idx: number, e: any) => {
  // 只有从拖拽手柄 mousedown 发起的才允许拖拽
  if (!csHandleActive.value) { e.preventDefault(); return }
  csDragIdx.value = idx
  e.dataTransfer.effectAllowed = 'move'
  e.dataTransfer.setData('text/plain', String(idx))
}

const onColDragOver = (idx: number) => {
  if (csDragIdx.value < 0) return
  csDragOverIdx.value = idx
}

const onColDrop = (idx: number) => {
  if (csDragIdx.value < 0 || csDragIdx.value === idx) return
  const arr = [...draftColumns.value]
  const [moved] = arr.splice(csDragIdx.value, 1)
  arr.splice(idx, 0, moved)
  draftColumns.value = arr
  csDragIdx.value = -1
  csDragOverIdx.value = -1
}

const onColDragEnd = () => {
  csDragIdx.value = -1
  csDragOverIdx.value = -1
  csHandleActive.value = false
}

const initColumnDrafts = () => {
  draftColumns.value = colState.value.map((c) => ({ ...c }))
}

const resetColumnSetting = () => {
  clearTableSettings(props.storageKey)
  initColumns()
  draftColumns.value = colState.value.map((c) => ({ ...c }))
  ElMessage.success(t('tableSettings.resetColumnSuccess'))
}

const saveColumnSetting = () => {
  colState.value = draftColumns.value.map((c) => ({ ...c }))
  if (sort.sortBy) {
    const col = colState.value.find((c) => c.prop === sort.sortBy)
    if (!col || !col.sortable) {
      sort.sortBy = null
      sort.sortOrder = null
    }
  }
  saveTableSettings(props.storageKey, snapshot())
  columnVisible.value = false
  load()
}

/* ---------------- 表格设置 ---------------- */
const openTableSetting = () => {
  draftSize.value = tableSize.value
  draftBorder.value = border.value
  draftStripe.value = stripe.value
}

const applyTableSetting = () => {
  tableSize.value = draftSize.value
  border.value = draftBorder.value
  stripe.value = draftStripe.value
}

const saveTableSetting = () => {
  applyTableSetting()
  saveTableSettings(props.storageKey, snapshot())
  tableVisible.value = false
}

const resetTableSetting = () => {
  draftSize.value = 'default'
  draftBorder.value = false
  draftStripe.value = true
}

/* ---------------- 关键字查询 ---------------- */
const setKeyword = (v: string) => {
  keyword.value = v ?? ''
}
const onKeywordSearch = () => {
  page.page = 1
  load()
}

/* ---------------- 过滤器 ---------------- */
// draftFilters 为 Popover 内的编辑模型；关键字已独立于工具栏。
const extraFilters = computed(() => draftFilters.value)

const newFilterRow = () => ({ field: '', operator: 'Contains', value: '' })

// 由当前 draftFilters 生成 DynamicFilterInfo 并重新取数
const commitFilters = () => {
  if (props.groupable) {
    const tree = buildTree(draftRoot.value, colState.value, list.value)
    filters.value = tree.Filters.length || tree.Groups.length ? tree : null
  } else {
    const leaves = buildLeaves(draftFilters.value, colState.value, list.value)
    filters.value = leaves.length ? { Logic: filterLogic.value, Filters: leaves } : null
  }
  page.page = 1
  load()
}

const addFilter = () => {
  draftFilters.value.push(newFilterRow())
}

const removeFilterRow = (idx: number) => {
  draftFilters.value.splice(idx, 1)
}

const applyFilter = () => {
  commitFilters()
  filterVisible.value = false
}

const resetFilter = () => {
  if (props.groupable) draftRoot.value = newGroup()
  else draftFilters.value = []
  commitFilters()
}

/* ---------------- 导出 / 导入 ---------------- */
const fetchAllRows = async () => {
  const data = normalize(await props.fetch({ ...queryArgs(), page: 1, all: true }))
  return data.items
}

const onExport = async () => {
  exporting.value = true
  try {
    if (serverIo.value) {
      // 复用列表同一套查询参数（关键字 / 排序 / 过滤），分页参数由后端忽略
      const { page: _page, pageSize: _pageSize, ...query } = queryArgs()
      await exportGridCsv(props.ioBase, query, props.title)
      ElMessage.success(t('tableSettings.exportSuccess', { count: total.value }))
      return
    }
    const rows = await fetchAllRows()
    TableIO.exportCsv({ columns: visibleColumns.value, rows, filename: props.title })
    ElMessage.success(t('tableSettings.exportSuccess', { count: rows.length }))
  } finally {
    exporting.value = false
  }
}

/** 服务端导出是否可用：传了 ioBase 且应用已注入 HTTP 客户端 */
const serverIo = computed(() => Boolean(props.ioBase) && gridIoConfigured())

/** 导入专用基地址：优先 importIoBase（导入走业务专用端点），否则回退 ioBase。 */
const importBase = computed(() => props.importIoBase || props.ioBase || '')

/**
 * 导入是否走服务端 grid multipart：有导入基地址且未传业务 importHandler 时走后端；
 * 传了 importHandler 时改走本地 CSV 解析 + handler 调业务 JSON 接口。导出仍由 ioBase 决定。
 */
const importServerIo = computed(
  () => Boolean(importBase.value) && gridIoConfigured() && !props.importHandler
)

/** 本地 CSV 导入使用的列：优先导入专用列，否则回退当前可见列 */
const importColumnList = computed(() =>
  props.importColumns && props.importColumns.length ? props.importColumns : visibleColumns.value
)

const openImport = () => {
  importVisible.value = true
  importFile.value = null
  importPreview.value = []
  importReport.value = null
  importErrors.value = []
  if (fileInputRef.value) fileInputRef.value.value = ''
}

const downloadTemplate = async () => {
  if (importServerIo.value) {
    await downloadGridTemplate(importBase.value, props.title)
    return
  }
  TableIO.downloadTemplate({ columns: importColumnList.value, filename: props.title })
}

const onFileChange = async (event: any) => {
  const file = event.target.files?.[0]
  if (!file) return
  importFile.value = file
  importReport.value = null
  // 服务端模式：先 dryRun 校验，把逐行错误展示出来，避免用户提交后才发现问题
  if (importServerIo.value) {
    importChecking.value = true
    try {
      importReport.value = await importGrid(importBase.value, file, true)
      if (!importReport.value.total) ElMessage.warning(t('tableSettings.noImportData'))
    } catch (err: any) {
      importReport.value = null
      ElMessage.error(err?.message ? translateServerMessage(err.message) : t('tableSettings.parseFailed'))
    } finally {
      importChecking.value = false
    }
    return
  }
  try {
    const result = await TableIO.importFile({ file, columns: importColumnList.value })
    importErrors.value = result.errors
    importPreview.value = result.rows
    if (result.errors.length) {
      ElMessage.error(`发现 ${result.errors.length} 处类型错误，请修正后重新选择文件`)
    } else if (!result.rows.length) {
      ElMessage.warning(t('tableSettings.noImportData'))
    }
  } catch (err: any) {
    importErrors.value = []
    importPreview.value = []
    ElMessage.error(err.message ? translateServerMessage(err.message) : t('tableSettings.parseFailed'))
  }
}

const submitImport = async () => {
  if (!importFile.value) return
  importLoading.value = true
  try {
    if (importServerIo.value) {
      const report = await importGrid(importBase.value, importFile.value, false)
      importReport.value = report
      const failed = report.failed || 0
      ElMessage.success(failed
        ? t('tableSettings.importResult', { success: report.inserted + report.skipped, failed })
        : t('tableSettings.imported', { count: report.inserted }))
      if (report.dry_run) return
      importVisible.value = false
      refresh()
      return
    }
    let rows = importPreview.value
    if (!rows.length) {
      const result = await TableIO.importFile({ file: importFile.value, columns: importColumnList.value })
      importErrors.value = result.errors
      rows = result.rows
    }
    if (importErrors.value.length) {
      ElMessage.error('存在类型错误，请修正后再导入')
      return
    }

    if (props.importHandler) {
      const result = await props.importHandler(rows)
      const failed = result?.failed || 0
      ElMessage.success(failed
        ? t('tableSettings.importResult', { success: rows.length - failed, failed })
        : t('tableSettings.imported', { count: rows.length }))
    } else {
      emit('import', rows)
      ElMessage.success(t('tableSettings.parsedSuccess', { count: rows.length }))
    }
    importVisible.value = false
    refresh()
  } finally {
    importLoading.value = false
  }
}

/* ---------------- 生命周期 ---------------- */
watch(
  () => props.params,
  () => {
    page.page = 1
    load()
  },
  { deep: true }
)

watch(
  () => props.externalFilters,
  () => {
    page.page = 1
    load()
  },
  { deep: true }
)

watch(
  () => props.columns.map((c) => c.prop || c.label).join(','),
  () => initColumns()
)

// 列定义里的候选项可能在异步选项加载后变化，同步到 colState，避免过滤器仍用空候选。
watch(
  () => props.columns.map((c) => `${c.prop}:${JSON.stringify(c.filterOptions || [])}`).join('|'),
  () => {
    for (const col of props.columns) {
      const target = colState.value.find((item) => item.prop === col.prop)
      if (!target) continue
      target.filterOptions = col.filterOptions
      target.filterProp = col.filterProp
      target.filterType = col.filterType
    }
  }
)

onMounted(() => {
  initColumns()
  draftFilters.value = fromDynamic(filters.value)
  draftRoot.value = filters.value ? fromTree(filters.value) : newGroup()
  load()
})

defineExpose({
  reload,
  refresh,
  load,
  getFilters: () => filters.value,
  getRows: () => list.value,
  getPagination: () => ({ page: page.page, pageSize: page.pageSize, total: total.value }),
  goToPage: async (targetPage: number) => {
    const maxPage = Math.max(1, Math.ceil(total.value / page.pageSize))
    const nextPage = Math.trunc(targetPage)
    if (nextPage < 1 || nextPage > maxPage) return false
    if (nextPage !== page.page) {
      page.page = nextPage
      await load()
    }
    return true
  }
})
</script>

<style scoped>
.data-table {
  position: relative;
  width: 100%;
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.dt-toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
  flex-wrap: wrap;
  flex-shrink: 0;
}

.dt-table-wrap {
  position: relative;
  width: 100%;
  min-width: 0;
  flex: 1;
  min-height: 0;
  border: 1px solid var(--border-color, #e6edf7);
  border-radius: 8px;
  background: var(--bg-surface, #fff);
  overflow: hidden;
}

/* 空数据：隐藏 EP 默认空块，改用覆盖层 el-empty 在表格区域内居中（覆盖层位于 .dt-table-wrap，不受表格滚动容器裁剪） */
.data-table :deep(.el-table__empty-block) {
  display: none;
}
.dt-empty-overlay {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}
.dt-empty-overlay :deep(.el-empty__description) {
  margin-top: 6px;
  color: var(--el-text-color-secondary);
}

.dt-toolbar-main {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}

.dt-toolbar-actions {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.dt-tools .el-button {
  margin: 0;
  padding: 6px;
  color: var(--el-text-color-secondary);
}

.dt-tools .el-button:hover {
  color: var(--el-color-primary);
}

.dt-badge {
  display: inline-block;
  min-width: 16px;
  height: 16px;
  line-height: 16px;
  padding: 0 4px;
  margin-left: 4px;
  border-radius: 8px;
  background: var(--el-color-primary);
  color: #fff;
  font-size: 11px;
  text-align: center;
}

.dt-footer {
  display: flex;
  align-items: center;
  margin-top: 14px;
  padding-top: 2px;
  flex-shrink: 0;
}

/* 合计行：加粗 + 浅底，与数据行区分（el-table footer 由组件内部渲染，需 :deep 穿透） */
:deep(.el-table__footer-wrapper .el-table__cell) {
  font-weight: 600;
  background: var(--el-fill-color-light);
}

/* 分页输入框（跳页/每页条数）跟随最小尺寸，覆盖全局 36px 撑高 */
.dt-footer :deep(.el-pagination .el-input__wrapper),
.dt-footer :deep(.el-pagination .el-select__wrapper) {
  min-height: 24px;
}

.dt-footer :deep(.el-pagination .el-input__inner) {
  height: 24px;
  line-height: 24px;
}

.dt-tools {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-left: auto;
}

/* 列设置 */
.cs-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  margin-bottom: 10px;
}

.cs-header {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 4px;
  font-size: 12px;
  color: var(--el-text-color-primary);
  font-weight: 700;
}

.cs-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 0;
  transition: opacity .2s, border-color .2s;
  border-left: 3px solid transparent;
}

.cs-row.cs-dragging {
  opacity: 0.4;
}

.cs-row.cs-drag-over {
  border-left-color: var(--el-color-primary);
  background: var(--el-color-primary-light-9);
}

.cs-col { flex-shrink: 0; }
.cs-drag-h { width: 28px; text-align: center; }
.cs-show-h { width: 40px; }
.cs-name-h { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--el-text-color-primary); }
.cs-name-h.muted { color: var(--el-text-color-placeholder); }
.cs-width-h { width: 52px; }
.cs-sort-h { width: 40px; }
.cs-fix-h { width: 40px; }

.cs-drag-icon {
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 4px;
  background: var(--el-color-primary-light-9);
  cursor: grab;
  gap: 0;
  user-select: none;
}

.cs-drag-icon:active {
  cursor: grabbing;
}

.cs-drag-icon:hover {
  background: var(--el-color-primary-light-8);
}

.cs-arrow {
  font-size: 9px;
  line-height: 10px;
  color: var(--el-color-primary);
  cursor: pointer;
}

.cs-arrow.disabled {
  color: var(--el-text-color-disabled);
  cursor: not-allowed;
}

.cs-width-input {
  width: 52px;
}

.cs-width-input :deep(.el-input__wrapper) {
  padding: 0 4px;
  min-height: 24px;
  height: 24px;
  border-radius: 4px;
  box-shadow: 0 0 0 1px var(--el-border-color) inset;
}

.cs-width-input :deep(.el-input__inner) {
  text-align: center;
  height: 24px;
  line-height: 24px;
}

.cs-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}

.cs-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 10px;
  padding-top: 8px;
}

/* 表格设置 Popover */
.ts-pop-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  margin-bottom: 12px;
}

.ts-row {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
}

.ts-label {
  width: 42px;
  font-size: 13px;
  color: var(--el-text-color-regular);
  flex-shrink: 0;
}

.ts-pop-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
  padding-top: 8px;
  border-top: 1px solid var(--el-border-color-lighter);
}

/* 过滤器 */
.filter-pop-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--el-text-color-primary);
  margin-bottom: 12px;
}

.filter-logic {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 10px;
}

.filter-logic-label {
  font-size: 13px;
  color: #303133;
}

.filter-tip {
  color: #909399;
  font-size: 13px;
}

/* 关键字查询输入框（位于工具栏右侧，紧靠过滤器） */
.dt-keyword-input {
  width: 220px;
}

/* Popover 底部按钮栏 */
.filter-popper-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--el-border-color-lighter);
}

/* 导入 */
.import-tip {
  color: #909399;
  font-size: 13px;
  line-height: 1.6;
  margin-bottom: 14px;
}

.import-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.import-file {
  color: #606266;
  font-size: 13px;
}

/* 服务端导入校验报告 */
.import-report {
  margin-top: 12px;
  padding: 10px 12px;
  border-radius: 6px;
  background: #f7f8fa;
  font-size: 13px;
  line-height: 1.7;
}

.import-report-line {
  color: #303133;
  font-weight: 600;
}

.import-report-fail {
  color: var(--el-color-danger);
}

.import-error {
  color: var(--el-color-danger);
}

.import-warn {
  color: #b88230;
}

.import-preview {
  margin-top: 12px;
  color: var(--el-color-primary);
  font-size: 13px;
}
</style>

<!-- 非 scoped：强制 Popover 贴紧视口右侧（popper 元素被 teleport 到 body，scoped 无法作用） -->
<style>
.cs-popper.el-popper {
  left: auto !important;
  right: 0 !important;
  border-radius: 8px !important;
  border-color: var(--border-color, #e6edf7) !important;
  box-shadow: var(--shadow-md, 0 10px 28px rgba(16, 31, 52, 0.09)) !important;
}
.cs-popper .el-popover__content {
  max-height: calc(100vh - 120px);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding: 14px 16px;
}
.filter-popper.el-popper {
  left: auto !important;
  right: 0 !important;
  border-radius: 8px !important;
  border-color: var(--border-color, #e6edf7) !important;
  box-shadow: var(--shadow-md, 0 10px 28px rgba(16, 31, 52, 0.09)) !important;
}
/* 过滤条件过多时限高并滚动，底部按钮栏吸底保证“应用/清空”始终可见 */
.filter-popper .el-popover__content {
  max-height: calc(100vh - 140px);
  overflow-y: auto;
  padding: 14px 16px;
}
.filter-popper .filter-popper-footer {
  position: sticky;
  bottom: -14px;
  background: var(--el-bg-color-overlay, #fff);
  margin: 0 -16px;
  padding: 10px 16px 4px;
}

/* H5：工具栏纵向排列，表格保留横向滚动，分页只保留核心翻页控件。 */
@media (max-width: 768px) {
  .dt-toolbar {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    margin-bottom: 10px;
  }

  .dt-toolbar-main,
  .dt-toolbar-actions {
    width: 100%;
    margin-left: 0;
    gap: 8px;
  }

  .dt-toolbar-actions > div {
    width: 100%;
    flex-wrap: wrap !important;
    gap: 8px;
  }

  .dt-toolbar-main {
    width: 100%;
    min-width: 0;
  }

  .dt-toolbar-main > * {
    max-width: 100%;
  }

  .dt-toolbar-actions > * {
    max-width: 100%;
  }

  .dt-toolbar .el-select,
  .dt-toolbar .el-date-editor,
  .dt-toolbar .el-input,
  .dt-toolbar .el-input-number {
    width: 100% !important;
    max-width: 100%;
    flex: 1 1 100% !important;
    margin-left: 0 !important;
  }

  .dt-toolbar .el-button {
    flex: 0 0 auto;
    margin-left: 0;
  }

  .dt-toolbar-actions .el-button--primary {
    flex: 1 1 auto;
  }

  .dt-table-wrap {
    min-height: 280px;
    border-radius: 6px;
  }

  .dt-table-wrap .el-table {
    font-size: 12px;
    --el-table-border-color: var(--border-color);
  }

  .dt-table-wrap .el-table__cell {
    padding: 8px 0;
  }

  .dt-table-wrap .el-table .cell {
    padding: 0 10px;
  }

  .dt-table-wrap .el-table__fixed-right {
    box-shadow: -4px 0 8px rgba(15, 23, 42, 0.04);
  }

  .dt-footer {
    flex-wrap: wrap;
    gap: 8px;
  }

  .dt-footer .el-pagination {
    width: 100%;
    flex-wrap: wrap;
    justify-content: center;
    row-gap: 8px;
  }

  .dt-footer .el-pagination__total,
  .dt-footer .el-pagination__sizes,
  .dt-footer .el-pagination__jump {
    display: none !important;
  }

  .dt-footer .el-pager {
    max-width: 100%;
    flex-wrap: wrap;
    justify-content: center;
    row-gap: 4px;
  }

  .dt-footer .el-pager li {
    min-width: 28px;
  }

  .dt-tools .el-button {
    min-width: 36px;
    min-height: 36px;
  }

  .dt-tools {
    width: 100%;
    margin-left: 0;
    justify-content: flex-end;
  }

  .cs-popper.el-popper,
  .filter-popper.el-popper {
    width: calc(100vw - 24px) !important;
    max-width: calc(100vw - 24px) !important;
    left: 12px !important;
    right: 12px !important;
  }

  .filter-popper .el-popover__content,
  .cs-popper .el-popover__content {
    max-height: calc(100dvh - 32px);
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .filter-popper .filter-row {
    flex-direction: column;
    align-items: stretch;
  }

  .filter-popper .filter-row > * {
    width: 100% !important;
    max-width: 100% !important;
    margin-left: 0 !important;
  }

  .filter-popper .filter-sep {
    display: none;
  }

  .filter-popper .filter-logic {
    flex-wrap: wrap;
  }

  .filter-popper .filter-popper-footer .el-button,
  .cs-popper .cs-footer .el-button {
    flex: 1;
    margin-left: 0;
  }

  .cs-popper .cs-header {
    display: none;
  }

  .cs-popper .cs-row {
    display: grid;
    grid-template-columns: 28px 40px minmax(0, 1fr) 52px;
    gap: 6px;
  }

  .cs-popper .cs-sort-h,
  .cs-popper .cs-fix-h {
    display: none;
  }

  .cs-popper .cs-list {
    max-height: calc(100dvh - 240px);
    overflow-y: auto;
  }

  .cs-popper .ts-row {
    flex-wrap: wrap;
  }
}
</style>
