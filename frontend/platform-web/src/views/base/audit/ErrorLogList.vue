<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header"><span>{{ t('menus.platform_error_logs') }}</span></div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchLogs"
      storage-key="platform.error-logs"
      :title="t('menus.platform_error_logs')"
      :external-filters="externalFilters"
      io-base="/logs/error"
      @row-dblclick="openDetail"
    >
      <template #search="{ keyword, setKeyword, search }">
        <div style="display: flex; align-items: center; gap: 8px; flex-wrap: nowrap">
          <el-date-picker
            v-model="dateRange"
            type="daterange"
            value-format="YYYY-MM-DD"
            unlink-panels
            :range-separator="t('filter.to')"
            :start-placeholder="t('filter.startDate')"
            :end-placeholder="t('filter.endDate')"
            clearable
            style="width: 240px; flex: 0 0 auto"
          />
          <el-input
            :model-value="keyword"
            :placeholder="t('table.keyword')"
            clearable
            :prefix-icon="Search"
            style="width: 200px; flex: 0 0 auto"
            @update:model-value="setKeyword"
            @keyup.enter="search"
            @clear="search"
          />
          <el-button type="primary" :icon="Search" @click="search">{{ t('common.query') }}</el-button>
        </div>
      </template>
      <template #cell-status="{ row }: any">
        <el-tag :type="row.status >= 500 ? 'danger' : 'warning'" effect="light">{{ row.status }}</el-tag>
      </template>
      <template #cell-detail="{ row }: any">
        <el-button link type="primary" @click.stop="openDetail(row)">
          {{ t('errorDetail.view') }}
        </el-button>
      </template>
      <template #toolbar-actions>
        <span class="detail-tip">{{ t('errorDetail.doubleClickHint') }}</span>
      </template>
    </DataTable>

    <ResizableDialog
      v-model="detailVisible"
      :title="detail ? `${t('errorDetail.title')} · ${detail.id}` : t('errorDetail.title')"
      width="1000px"
      append-to-body
      destroy-on-close
    >
      <div v-if="detail" class="log-detail">
        <el-descriptions :column="2" border size="small">
          <el-descriptions-item :label="t('errorDetail.logId')">{{ detail.id }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.level')">{{ detail.level }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.method')">{{ detail.method }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.status')">{{ detail.status }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.path')" :span="2">{{ detail.path }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.ip')">{{ displayValue(detail.ip) }}</el-descriptions-item>
          <el-descriptions-item :label="t('errorDetail.time')">{{ fmtTime(detail.created_at) }}</el-descriptions-item>
        </el-descriptions>

        <section class="detail-section">
          <div class="detail-section-title">{{ t('errorDetail.summary') }}</div>
          <pre class="detail-text">{{ displayValue(detail.message) }}</pre>
        </section>
        <section class="detail-section">
          <div class="detail-section-heading">
            <div class="detail-section-title">{{ t('errorDetail.detail') }}</div>
            <el-button
              link
              type="primary"
              :icon="CopyDocument"
              :disabled="!detail.detail"
              @click="copyDetail"
            >
              {{ t('errorDetail.copy') }}
            </el-button>
          </div>
          <pre class="detail-code">{{ displayValue(detail.detail) }}</pre>
        </section>
      </div>
      <template #footer>
        <el-button @click="detailVisible = false">{{ t('actions.close') }}</el-button>
      </template>
    </ResizableDialog>
  </el-card>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { ElMessage } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import ResizableDialog from '@shared/components/ResizableDialog.vue'
import type { TableColumn } from '@shared/types/table'
import type { ErrorLog } from '../../../types/api'
import { fmtTime } from '@shared/utils/format'
import { CopyDocument, Search } from '@element-plus/icons-vue'
import { useDateRangeFilter } from '@shared/utils/log-date-filter'
import { t } from '@shared/i18n'
import { getPlatformErrorLogs } from '../../../api'
import { FILTER_OPTIONS } from '@shared/constants/filter-options'

const detailVisible = ref(false)
const detail = ref<ErrorLog | null>(null)
const { dateRange, externalFilters } = useDateRangeFilter('created_at')

const displayValue = (value: unknown) =>
  value === null || value === undefined || value === '' ? '—' : String(value)

const openDetail = (row: ErrorLog) => {
  detail.value = row
  detailVisible.value = true
}

const copyDetail = async () => {
  if (!detail.value?.detail) return
  try {
    if (!navigator.clipboard) throw new Error('clipboard unavailable')
    await navigator.clipboard.writeText(detail.value.detail)
    ElMessage.success(t('errorDetail.copied'))
  } catch {
    ElMessage.error(t('errorDetail.copyFailed'))
  }
}

const columns: TableColumn[] = [
  {
    prop: 'level',
    label: '级别',
    width: 90,
    align: 'center',
    filterType: 'enum',
    filterOptions: [{ label: 'error', value: 'error' }]
  },
  { prop: 'method', filterOptions: FILTER_OPTIONS.httpMethod, label: '方法', width: 90, align: 'center' },
  { prop: 'path', label: '路径', minWidth: 220, overflow: true },
  { prop: 'status', label: '状态', width: 90, align: 'center', slot: 'status' },
  { prop: 'message', label: '摘要', minWidth: 200, overflow: true, sortable: false },
  { prop: 'detail', label: '程序异常', width: 110, align: 'center', slot: 'detail', sortable: false, filterable: false },
  { prop: 'ip', label: 'IP', minWidth: 130 },
  { prop: 'created_at', label: '时间', minWidth: 165, filterType: 'date', formatter: (row: any) => fmtTime(row.created_at) }
]

const fetchLogs = (q: any) => getPlatformErrorLogs(q)
</script>

<style scoped>
.detail-tip {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.log-detail {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.detail-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.detail-section-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.detail-section-title {
  color: var(--el-text-color-primary);
  font-size: 13px;
  font-weight: 600;
}

.detail-text,
.detail-code {
  margin: 0;
  padding: 12px;
  border: 1px solid var(--el-border-color-lighter);
  border-radius: 6px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-regular);
  font-family: Consolas, Monaco, "Courier New", monospace;
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.detail-code {
  max-height: 480px;
  overflow: auto;
}
</style>
