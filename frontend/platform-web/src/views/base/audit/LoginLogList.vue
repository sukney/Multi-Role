<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header"><span>{{ t('menus.platform_login_logs') }}</span></div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchLogs"
      storage-key="platform.login-logs"
      :title="t('menus.platform_login_logs')"
      :external-filters="externalFilters"
      io-base="/logs/login"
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
        <el-tag :type="row.status === 'success' ? 'success' : 'danger'" effect="light">
          {{ row.status === 'success' ? t('status.success') : t('status.failed') }}
        </el-tag>
      </template>
    </DataTable>
  </el-card>
</template>

<script setup lang="ts">
import DataTable from '@shared/components/DataTable.vue'
import type { TableColumn } from '@shared/types/table'
import { fmtTime } from '@shared/utils/format'
import { Search } from '@element-plus/icons-vue'
import { useDateRangeFilter } from '@shared/utils/log-date-filter'
import { t } from '@shared/i18n'
import { getPlatformLoginLogs } from '../../../api'

const { dateRange, externalFilters } = useDateRangeFilter('created_at')

const columns: TableColumn[] = [
  { prop: 'account', label: '账号', minWidth: 150 },
  {
    prop: 'status',
    label: '结果',
    width: 90,
    align: 'center',
    slot: 'status',
    filterType: 'enum',
    filterOptions: [
      { label: '成功', value: 'success' },
      { label: '失败', value: 'failed' }
    ]
  },
  { prop: 'ip', label: 'IP', minWidth: 130 },
  { prop: 'browser', label: '浏览器', minWidth: 150 },
  { prop: 'os', label: '操作系统', width: 120 },
  { prop: 'duration_ms', label: '耗时(ms)', width: 100, align: 'right' },
  { prop: 'message', label: '说明', minWidth: 200, overflow: true, sortable: false },
  { prop: 'created_at', label: '时间', minWidth: 165, filterType: 'date', formatter: (row: any) => fmtTime(row.created_at) }
]

const fetchLogs = (q: any) => getPlatformLoginLogs(q)
</script>
