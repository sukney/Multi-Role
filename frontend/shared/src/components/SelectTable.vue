<template>
  <el-select
    ref="selectRef"
    :model-value="selectModel"
    class="select-table-select"
    value-key="value"
    :multiple="multiple"
    :size="size"
    :clearable="clearable"
    :disabled="disabled"
    :loading="loading"
    :filterable="filterable && !manualSearch"
    :filter-method="manualSearch ? undefined : filterMethod"
    :collapse-tags="collapseTags"
    :collapse-tags-tooltip="collapseTagsTooltip"
    :max-collapse-tags="maxCollapseTags"
    :teleported="teleported"
    :placeholder="placeholder || t('selectTable.placeholder')"
    destroy-on-close
    popper-class="select-table-dropdown"
    @visible-change="visibleChange"
    @update:model-value="updateFromSelect"
  >
    <template #label="{ value }">
      {{ selectValueLabel(value) }}
    </template>
    <template #empty>
      <div class="select-table-panel" :style="{ width: cssSize(tableWidth) }">
        <div v-if="$slots.header || showSearch || multiple || showClose" class="select-table-header">
          <div class="select-table-header-content">
            <slot
              name="header"
              :form="form"
              :keyword="keyword"
              :search="search"
              :reload="reload"
              :submit="submit"
              :close="close"
            />
            <el-input
              v-if="showSearch"
              v-model="keyword"
              class="select-table-search"
              size="small"
              clearable
              :placeholder="t('selectTable.searchPlaceholder')"
              :prefix-icon="Search"
              @input="onSearchInput"
              @keyup.enter="search()"
            />
            <el-button
              v-if="manualSearch"
              type="primary"
              size="small"
              class="select-table-query"
              @click.stop="search()"
            >{{ t('common.search') }}</el-button>
          </div>
          <el-button
            v-if="multiple || showClose"
            size="small"
            @click.stop="close"
          >{{ t('actions.close') }}</el-button>
        </div>

        <div class="select-table-table-wrap">
          <el-table
            ref="tableRef"
            v-loading="loading"
            :data="rows"
            :row-key="tableRowKey"
            :height="tableHeight"
            :tree-props="treeProps"
            :default-expand-all="true"
            :highlight-current-row="!multiple"
            :empty-text="emptyText || t('selectTable.noData')"
            @row-click="onRowClick"
            @select="onSelect"
            @select-all="onSelectAll"
            @sort-change="onSortChange"
          >
            <el-table-column
              v-if="multiple"
              type="selection"
              width="45"
              :selectable="isRowSelectable"
              reserve-selection
            />
            <el-table-column v-else type="index" width="65">
              <template #default="{ $index }">
                <span>{{ $index + (currentPage - 1) * pageSize + 1 }}</span>
              </template>
            </el-table-column>

            <el-table-column
              v-for="column in columns"
              :key="column.prop"
              :prop="column.prop"
              :label="translateTableText(column.label)"
              :width="column.width"
              :min-width="column.minWidth || 120"
              :fixed="column.fixed || false"
              :align="column.align || 'left'"
              :show-overflow-tooltip="column.overflow !== false"
              :sortable="column.sortable ? 'custom' : false"
            >
              <template #default="{ row, $index }">
                <slot
                  v-if="column.slot && $slots[`cell-${column.slot}`]"
                  :name="`cell-${column.slot}`"
                  :row="row"
                  :index="$index"
                />
                <template v-else-if="column.formatter">{{ column.formatter(row, $index) }}</template>
                <template v-else-if="column.filterType === 'date'">{{ fmtTime(row[column.prop]) }}</template>
                <template v-else>{{ row[column.prop] }}</template>
              </template>
            </el-table-column>

            <slot />
          </el-table>
          <div v-if="!loading && !rows.length" class="select-table-empty">
            <el-empty :description="loadError || emptyText || t('selectTable.noData')" :image-size="80" />
          </div>
        </div>

        <div v-if="pagination" class="select-table-footer">
          <span v-if="multiple" class="select-table-selected-count">
            {{ t('selectTable.selectedCount', { count: selectedValues.length }) }}
          </span>
          <span v-else class="select-table-footer-spacer" />
          <el-pagination
            size="small"
            :teleported="false"
            background
            layout="total, sizes, prev, pager, next"
            :total="total"
            :page-sizes="pageSizes"
            :current-page="currentPage"
            :page-size="pageSize"
            :disabled="disabled"
            @size-change="onSizeChange"
            @current-change="onPageChange"
          />
        </div>
      </div>
    </template>
  </el-select>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { Search } from '@element-plus/icons-vue'
import { t, translateTableText } from '../i18n'
import { fmtTime } from '../utils/format'
import type { TableColumn, TableRow } from '../types/table'

type SelectionValue = string | number
type SelectTableModelValue = TableRow | TableRow[] | SelectionValue | SelectionValue[] | null | undefined

interface SelectTableQuery {
  page: number
  pageSize: number
  keyword?: string
  sortBy: string | null
  sortOrder: 'asc' | 'desc' | null
  [key: string]: any
}

interface SelectedEntry {
  key: string
  value: SelectionValue
  label: string
  row: TableRow | null
}

interface Props {
  modelValue?: SelectTableModelValue
  multiple?: boolean
  /** 默认回传完整行；开启后只回传 valueKey 和 labelKey */
  simple?: boolean
  /** 只回传主键值；优先级高于 simple */
  emitValue?: boolean
  columns?: TableColumn[]
  /** 取数函数，接收 page/pageSize/keyword/sortBy/sortOrder 和 params/form */
  fetch?: (query: SelectTableQuery) => any
  /** 兼容参考实现的 get(params) 接口 */
  apiObj?: { get: (query: SelectTableQuery) => any }
  /** 不分页时使用的本地数据；返回数组时也会按当前页切片 */
  data?: TableRow[]
  params?: Record<string, any>
  /** 外部已选行，可用于只有主键时补齐回显文字 */
  selectedRows?: TableRow[]
  rowKey?: string
  valueKey?: string
  labelKey?: string
  labelFormatter?: (row: TableRow) => string
  placeholder?: string
  emptyText?: string
  size?: 'large' | 'default' | 'small'
  clearable?: boolean
  disabled?: boolean
  filterable?: boolean
  /** 下拉面板内显示关键字搜索框 */
  showSearch?: boolean
  /** 手动查询：输入只更新关键字，点击查询或按回车后才请求 */
  manualSearch?: boolean
  collapseTags?: boolean
  collapseTagsTooltip?: boolean
  maxCollapseTags?: number
  showClose?: boolean
  teleported?: boolean
  pagination?: boolean
  pageSize?: number
  pageSizes?: number[]
  tableWidth?: number | string
  tableHeight?: number | string
  remoteSort?: boolean
  treeProps?: Record<string, any>
}

const props = withDefaults(defineProps<Props>(), {
  multiple: false,
  simple: false,
  emitValue: false,
  columns: () => [],
  data: () => [],
  params: () => ({}),
  selectedRows: () => [],
  rowKey: '',
  valueKey: 'id',
  labelKey: 'name',
  size: 'default',
  clearable: true,
  disabled: false,
  filterable: true,
  showSearch: true,
  manualSearch: false,
  collapseTags: false,
  collapseTagsTooltip: false,
  maxCollapseTags: 1,
  showClose: false,
  teleported: true,
  pagination: true,
  pageSize: 10,
  pageSizes: () => [10, 20, 50, 100],
  tableWidth: 640,
  tableHeight: 345,
  remoteSort: false,
  treeProps: () => ({ children: 'children', hasChildren: 'hasChildren' })
})

const emit = defineEmits<{
  'update:modelValue': [value: SelectTableModelValue]
  change: [value: SelectTableModelValue, rows: TableRow[]]
  cleared: []
  loaded: [payload: { items: TableRow[]; total: number }]
  error: [error: unknown]
}>()

const selectRef = ref<any>(null)
const tableRef = ref<any>(null)
const loading = ref(false)
const dropdownVisible = ref(false)
const loadError = ref('')
const keyword = ref('')
const rows = ref<TableRow[]>([])
const total = ref(0)
const currentPage = ref(1)
const pageSize = ref(Number(props.params?.pageSize || props.pageSize))
const sortBy = ref<string | null>(null)
const sortOrder = ref<'asc' | 'desc' | null>(null)
const rowCache = ref(new Map<string, SelectedEntry>())
const form = reactive<Record<string, any>>({ ...props.params })
let requestSequence = 0
let searchTimer: ReturnType<typeof setTimeout> | undefined

const cssSize = (value: number | string) => typeof value === 'number' ? `${value}px` : value
const keyOf = (value: SelectionValue) =>
  typeof value === 'number' ? `number:${value}` : `string:${value}`

const valueOf = (row: any): SelectionValue | null => {
  if (row === null || row === undefined) return null
  const value = typeof row === 'object' ? (row[props.valueKey] ?? row.value) : row
  return typeof value === 'string' || typeof value === 'number' ? value : null
}

const rowLabel = (row: TableRow | null, fallback: SelectionValue) => {
  if (!row || typeof row !== 'object') return String(fallback)
  if (props.labelFormatter) return props.labelFormatter(row)
  const label = row[props.labelKey] ?? row.label
  return label === null || label === undefined || label === '' ? String(fallback) : String(label)
}

const modelItems = computed<any[]>(() => {
  const value = props.modelValue
  if (value === null || value === undefined || value === '') return []
  const items = props.multiple
    ? (Array.isArray(value) ? value : [value])
    : (Array.isArray(value) ? value.slice(0, 1) : [value])
  return items.filter((item) => item !== null && item !== undefined && item !== '')
})

const selectedValues = computed<SelectionValue[]>(() => {
  const values = modelItems.value
    .map(valueOf)
    .filter((value): value is SelectionValue => value !== null)
  return Array.from(new Map(values.map((value) => [keyOf(value), value])).values())
})

const selectedKeys = computed(() => selectedValues.value.map(keyOf))

const selectedEntries = computed<SelectedEntry[]>(() =>
  selectedValues.value.map((value) => {
    const key = keyOf(value)
    const cached = rowCache.value.get(key)
    const modelRow = modelItems.value.find((item) => valueOf(item) === value)
    const current = rows.value.find((row) => valueOf(row) === value)
    const row = cached?.row || (typeof modelRow === 'object' ? modelRow : null) || current || null
    return { key, value, label: cached?.label || rowLabel(row, value), row }
  })
)

/** el-select 用对象标签回显，避免依赖其内部 selectedLabel 状态 */
const selectModel = computed(() => {
  const entries = selectedEntries.value.map(({ value, label }) => ({ value, label }))
  return props.multiple ? entries : (entries[0] || undefined)
})

const selectValueLabel = (entry: any) => {
  if (entry && typeof entry === 'object') {
    return entry.label ?? entry[props.labelKey] ?? String(entry.value ?? entry[props.valueKey] ?? '')
  }
  return entry === null || entry === undefined ? '' : String(entry)
}

const selectableRows = computed(() =>
  flattenRows(rows.value).filter((row) => valueOf(row) !== null && row.selectable !== false)
)

const tableRowKey = (row: TableRow) => {
  const value = row?.[props.rowKey || props.valueKey] ?? valueOf(row)
  return value === null || value === undefined ? '' : keyOf(value)
}

const isRowSelectable = (row: TableRow) => !props.disabled && row.selectable !== false && valueOf(row) !== null

function flattenRows(list: TableRow[]): TableRow[] {
  const result: TableRow[] = []
  const walk = (items: TableRow[]) => {
    for (const item of items) {
      result.push(item)
      if (Array.isArray(item[props.treeProps.children])) walk(item[props.treeProps.children])
    }
  }
  walk(list)
  return result
}

const rememberRows = (values: SelectionValue[]) => {
  const allowed = new Set(values.map(keyOf))
  const candidates = [
    ...flattenRows(rows.value),
    ...props.selectedRows,
    ...modelItems.value.filter((item) => item !== null && typeof item === 'object')
  ]
  for (const row of candidates) {
    const value = valueOf(row)
    if (value === null || !allowed.has(keyOf(value))) continue
    const key = keyOf(value)
    rowCache.value.set(key, { key, value, label: rowLabel(row, value), row })
  }
}

const syncTableSelection = async () => {
  await nextTick()
  const table = tableRef.value
  if (!table) return
  const selected = new Set(selectedKeys.value)
  for (const row of flattenRows(rows.value)) {
    const value = valueOf(row)
    table.toggleRowSelection(row, value !== null && selected.has(keyOf(value)))
  }
}

watch(selectedKeys, (keys) => {
  const allowed = new Set(keys)
  for (const key of rowCache.value.keys()) {
    if (!allowed.has(key)) rowCache.value.delete(key)
  }
  rememberRows(selectedValues.value)
  void syncTableSelection()
}, { immediate: true, deep: true })

watch(() => props.selectedRows, () => rememberRows(selectedValues.value), { deep: true })

const setValues = (values: SelectionValue[]) => {
  const unique = Array.from(new Map(values.map((value) => [keyOf(value), value])).values())
  if (unique.length === selectedValues.value.length
    && unique.every((value, index) => keyOf(value) === selectedKeys.value[index])) return

  rememberRows(unique)
  const entries = unique.map((value) => {
    const key = keyOf(value)
    return rowCache.value.get(key)
      || {
        key,
        value,
        label: String(value),
        row: rows.value.find((row) => valueOf(row) === value)
          || props.selectedRows.find((row) => valueOf(row) === value)
          || null
      }
  })

  let output: SelectTableModelValue
  if (props.emitValue) {
    output = props.multiple ? entries.map((entry) => entry.value) : (entries[0]?.value ?? null)
  } else if (props.simple) {
    const simpleRows = entries.map((entry) => ({
      [props.valueKey]: entry.value,
      [props.labelKey]: entry.label
    }))
    output = props.multiple ? simpleRows : (simpleRows[0] || null)
  } else {
    const fullRows = entries.map((entry) => entry.row || {
      [props.valueKey]: entry.value,
      [props.labelKey]: entry.label
    })
    output = props.multiple ? fullRows : (fullRows[0] || null)
  }

  emit('update:modelValue', output)
  emit('change', output, entries
    .map((entry) => entry.row)
    .filter((row): row is TableRow => row !== null))
  void syncTableSelection()
}

const updateFromSelect = (value: any) => {
  const hadValue = selectedValues.value.length > 0
  let nextValues: SelectionValue[]
  if (props.multiple) {
    nextValues = (Array.isArray(value) ? value : [])
      .map(valueOf)
      .filter((item): item is SelectionValue => item !== null)
  } else {
    const selected = valueOf(value)
    nextValues = selected === null ? [] : [selected]
  }
  setValues(nextValues)
  if (hadValue && nextValues.length === 0) emit('cleared')
}

const clearSelection = () => {
  if (props.disabled) return
  if (selectedValues.value.length) setValues([])
  emit('cleared')
}

const close = () => selectRef.value?.blur()
const focus = () => selectRef.value?.focus()

const onRowClick = (row: TableRow) => {
  if (props.multiple || props.disabled || row.selectable === false) return
  const value = valueOf(row)
  if (value === null) return
  setValues([value])
  close()
}

const onSelect = (selection: TableRow[], row: TableRow) => {
  const value = valueOf(row)
  if (value === null || props.disabled) return
  const key = keyOf(value)
  const checked = selection.some((item) => {
    const itemValue = valueOf(item)
    return itemValue !== null && keyOf(itemValue) === key
  })
  const next = new Map(selectedValues.value.map((item) => [keyOf(item), item]))
  if (checked) next.set(key, value)
  else next.delete(key)
  setValues(Array.from(next.values()))
}

const onSelectAll = (selection: TableRow[]) => {
  if (props.disabled) return
  const selectionKeys = new Set(selection.map(valueOf).filter((value): value is SelectionValue => value !== null).map(keyOf))
  const pageKeys = selectableRows.value.map((row) => keyOf(valueOf(row)!))
  const checked = pageKeys.length > 0 && pageKeys.every((key) => selectionKeys.has(key))
  const next = new Map(selectedValues.value.map((item) => [keyOf(item), item]))
  for (const row of selectableRows.value) {
    const value = valueOf(row)!
    if (checked) next.set(keyOf(value), value)
    else next.delete(keyOf(value))
  }
  setValues(Array.from(next.values()))
}

const normalizeResult = (result: any): { items: TableRow[]; total: number } => {
  if (Array.isArray(result)) {
    const start = (currentPage.value - 1) * pageSize.value
    return {
      items: result.slice(start, start + pageSize.value),
      total: result.length
    }
  }
  const items = Array.isArray(result?.items) ? result.items : []
  return { items, total: Number(result?.total ?? items.length) }
}

const localResult = (): { items: TableRow[]; total: number } => {
  const text = keyword.value.trim().toLowerCase()
  const filtered = text
    ? flattenRows(props.data).filter((row) => {
      const value = valueOf(row)
      return rowLabel(row, value ?? '').toLowerCase().includes(text)
        || (value !== null && String(value).toLowerCase().includes(text))
    })
    : flattenRows(props.data)
  const start = (currentPage.value - 1) * pageSize.value
  return {
    items: props.pagination ? filtered.slice(start, start + pageSize.value) : filtered,
    total: filtered.length
  }
}

const load = async () => {
  const sequence = ++requestSequence
  loading.value = true
  loadError.value = ''
  try {
    const query: SelectTableQuery = {
      page: currentPage.value,
      pageSize: pageSize.value,
      keyword: keyword.value.trim() || undefined,
      sortBy: sortBy.value,
      sortOrder: sortOrder.value,
      ...props.params,
      ...form
    }
    let result: any
    if (props.fetch) result = await props.fetch(query)
    else if (props.apiObj?.get) result = await props.apiObj.get(query)
    else result = localResult()
    if (sequence !== requestSequence) return

    const normalized = normalizeResult(result)
    rows.value = normalized.items
    total.value = normalized.total
    rememberRows(selectedValues.value)
    emit('loaded', normalized)
    await syncTableSelection()
  } catch (error) {
    if (sequence !== requestSequence) return
    rows.value = []
    total.value = 0
    loadError.value = t('selectTable.loadFailed')
    emit('error', error)
  } finally {
    if (sequence === requestSequence) loading.value = false
  }
}

const reload = () => load()

const clearSearchTimer = () => {
  if (searchTimer) clearTimeout(searchTimer)
  searchTimer = undefined
}

const runSearch = () => {
  currentPage.value = 1
  load()
}

const search = (value?: string) => {
  clearSearchTimer()
  if (value !== undefined) keyword.value = value
  runSearch()
}

const onSearchInput = (value: string) => {
  keyword.value = value
  if (!props.manualSearch) filterMethod(value)
}

const filterMethod = (value: string) => {
  clearSearchTimer()
  const text = value.trim()
  keyword.value = text
  if (!text) {
    runSearch()
    return
  }
  searchTimer = setTimeout(runSearch, 300)
}

const submit = () => {
  keyword.value = ''
  runSearch()
}

const visibleChange = (visible: boolean) => {
  dropdownVisible.value = visible
  clearSearchTimer()
  if (!visible) return
  currentPage.value = 1
  keyword.value = ''
  sortBy.value = null
  sortOrder.value = null
  Object.assign(form, props.params)
  reload()
}

const onPageChange = (value: number) => {
  currentPage.value = value
  load()
}

const onSizeChange = (value: number) => {
  pageSize.value = value
  currentPage.value = 1
  load()
}

const onSortChange = ({ prop, order }: { prop: string; order: string | null }) => {
  if (!props.remoteSort) return
  sortBy.value = order ? prop : null
  sortOrder.value = order === 'ascending' ? 'asc' : order === 'descending' ? 'desc' : null
  currentPage.value = 1
  load()
}

watch(() => props.data, () => {
  if (dropdownVisible.value) load()
}, { deep: true })

watch(() => props.params, (value) => {
  Object.assign(form, value)
  const size = Number(value?.pageSize)
  if (size > 0) pageSize.value = size
  if (dropdownVisible.value) load()
}, { deep: true })

onBeforeUnmount(() => {
  clearSearchTimer()
  requestSequence += 1
})

defineExpose({
  reload,
  search,
  submit,
  clear: clearSelection,
  focus,
  close
})
</script>

<style scoped>
.select-table-select {
  width: 100%;
}

.select-table-panel {
  box-sizing: border-box;
  padding: 12px;
}

.select-table-header {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 10px;
}

.select-table-header-content {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.select-table-search {
  flex: 1 1 180px;
  width: auto;
  max-width: 280px;
}

.select-table-query {
  flex: 0 0 auto;
}

.select-table-table-wrap {
  position: relative;
  overflow: hidden;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: var(--el-border-radius-base);
}

.select-table-table-wrap :deep(.el-table) {
  width: 100%;
}

.select-table-empty {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
  background: var(--el-bg-color);
}

.select-table-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding-top: 12px;
}

.select-table-selected-count {
  flex: 0 0 auto;
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.select-table-footer-spacer {
  flex: 1;
}

.select-table-dropdown .el-select-dropdown__empty {
  width: auto;
  padding: 0;
}

.select-table-dropdown .el-select-dropdown__wrap {
  max-height: none;
  overflow: visible;
}

.select-table-dropdown .el-select-dropdown__list {
  padding: 0;
}
</style>
