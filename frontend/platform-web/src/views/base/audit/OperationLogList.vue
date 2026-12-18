<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header"><span>{{ t('menus.platform_operation_logs') }}</span></div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchLogs"
      storage-key="platform.operation-logs"
      :title="t('menus.platform_operation_logs')"
      :external-filters="externalFilters"
      io-base="/logs/operation"
      @loaded="onLogsLoaded"
      @row-dblclick="openDetail"
    >
      <template #search="{ keyword, setKeyword, search }">
        <div
          style="
            display: flex;
            align-items: center;
            gap: 8px;
            flex-wrap: nowrap;
          "
        >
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
          <el-button type="primary" :icon="Search" @click="search"
            >{{ t('common.query') }}</el-button
          >
        </div>
      </template>
      <template #cell-response_status="{ row }: any">
        <el-tag
          :type="
            row.response_status >= 500
              ? 'danger'
              : row.response_status >= 400
                ? 'warning'
                : 'success'
          "
          effect="light"
        >
          {{ row.response_status }}
        </el-tag>
      </template>
      <template #toolbar-actions>
        <span class="detail-tip">{{ t('logDetail.doubleClickHint') }}</span>
      </template>
    </DataTable>

    <ResizableDialog
      v-model="detailVisible"
      :title="detail ? `${t('logDetail.title')} · ${detail.id}` : t('logDetail.title')"
      width="1000px"
      append-to-body
      destroy-on-close
    >
      <div v-if="detail" ref="detailContainerRef" class="log-detail">
        <el-descriptions :column="2" border size="small">
          <el-descriptions-item :label="t('logDetail.logId')">{{ detail.id }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.account')">{{ displayValue(detail.account) }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.requestMethod')">{{ detail.method }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.responseStatus')">{{ detail.response_status }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.requestPath')">{{ detail.path }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.duration')">{{ detail.duration_ms }} ms</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.clientIp')">{{ displayValue(detail.ip) }}</el-descriptions-item>
          <el-descriptions-item :label="translateTableText('浏览器')">{{ displayValue(detail.browser) }}</el-descriptions-item>
          <el-descriptions-item :label="translateTableText('操作系统')">{{ displayValue(detail.os) }}</el-descriptions-item>
          <el-descriptions-item :label="t('logDetail.operationTime')">{{ fmtTime(detail.created_at) }}</el-descriptions-item>
          <el-descriptions-item :label="translateTableText('接口描述')" :span="2">{{ displayValue(detail.description) }}</el-descriptions-item>
          <el-descriptions-item label="User-Agent" :span="2">{{ displayValue(detail.user_agent) }}</el-descriptions-item>
        </el-descriptions>

        <section class="detail-section">
          <div class="detail-section-title">{{ translateTableText('操作摘要') }}</div>
          <pre class="detail-text">{{ displayValue(detail.summary) }}</pre>
        </section>
        <section class="detail-section">
          <div class="detail-section-title">{{ t('logDetail.query') }}</div>
          <pre class="detail-code">{{ formatJson(detail.query) }}</pre>
        </section>
        <section class="detail-section">
          <div class="detail-section-title">{{ t('logDetail.requestBody') }}</div>
          <pre class="detail-code">{{ formatJson(detail.request_body) }}</pre>
        </section>
        <section class="detail-section">
          <div class="detail-section-title">{{ t('logDetail.responseBody') }}</div>
          <pre class="detail-code">{{ formatJson(detail.response_body) }}</pre>
        </section>
      </div>
      <template #footer>
        <div class="detail-footer">
          <div class="detail-navigation">
            <el-button
              :icon="ArrowLeft"
              :disabled="!hasPrevious"
              :loading="navigationDirection === -1"
              @click="showAdjacentLog(-1)"
            >{{ t('actions.previous') }}</el-button>
            <span v-if="detail" class="detail-position">{{ currentLogNumber }} / {{ logTotal }}</span>
            <el-button
              :icon="ArrowRight"
              :disabled="!hasNext"
              :loading="navigationDirection === 1"
              @click="showAdjacentLog(1)"
            >{{ t('actions.next') }}</el-button>
          </div>
          <el-button @click="detailVisible = false">{{ t('actions.close') }}</el-button>
        </div>
      </template>
    </ResizableDialog>
  </el-card>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { ElMessage } from "element-plus";
import DataTable from "@shared/components/DataTable.vue";
import ResizableDialog from "@shared/components/ResizableDialog.vue";
import type { TableColumn } from "@shared/types/table";
import type { OperationLog } from "../../../types/api";
import { fmtTime } from "@shared/utils/format";
import { ArrowLeft, ArrowRight, Search } from "@element-plus/icons-vue";
import { useDateRangeFilter } from "@shared/utils/log-date-filter";
import { getPlatformOperationLogs } from "../../../api";
import { t, translateTableText } from "@shared/i18n";

const tableRef = ref();
const detailVisible = ref(false);
const detail = ref<OperationLog | null>(null);
const detailContainerRef = ref<HTMLElement | null>(null);
const logRows = ref<OperationLog[]>([]);
const logTotal = ref(0);
const logPage = ref(1);
const logPageSize = ref(20);
const navigationDirection = ref(0);
const { dateRange, externalFilters } = useDateRangeFilter("created_at");

const detailIndex = computed(() =>
  detail.value
    ? logRows.value.findIndex((row: any) => String(row.id) === String(detail.value?.id))
    : -1
);
const currentLogNumber = computed(() =>
  detailIndex.value >= 0 ? (logPage.value - 1) * logPageSize.value + detailIndex.value + 1 : 0
);
const hasPrevious = computed(() => currentLogNumber.value > 1);
const hasNext = computed(() => currentLogNumber.value > 0 && currentLogNumber.value < logTotal.value);

const displayValue = (value: unknown) =>
  value === null || value === undefined || value === "" ? "—" : String(value);

const formatJson = (value: unknown) => {
  if (value === null || value === undefined || value === "") return "—";
  const text = String(value);
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
};

const onLogsLoaded = (payload: { items: OperationLog[]; total: number }) => {
  logRows.value = payload.items;
  logTotal.value = payload.total;
  const pagination = tableRef.value?.getPagination?.();
  if (pagination) {
    logPage.value = pagination.page;
    logPageSize.value = pagination.pageSize;
  }
};

const openDetail = (row: OperationLog) => {
  detail.value = row;
  detailVisible.value = true;
};

const showAdjacentLog = async (direction: -1 | 1) => {
  if (!detail.value || navigationDirection.value) return;
  const targetNumber = currentLogNumber.value + direction;
  if (targetNumber < 1 || targetNumber > logTotal.value) return;

  navigationDirection.value = direction;
  try {
    const targetPage = Math.floor((targetNumber - 1) / logPageSize.value) + 1;
    const targetIndex = (targetNumber - 1) % logPageSize.value;
    if (targetPage !== logPage.value) {
      await tableRef.value?.goToPage?.(targetPage);
    }
    const rows = (tableRef.value?.getRows?.() || logRows.value) as OperationLog[];
    const target = rows[targetIndex];
    if (!target) {
      ElMessage.warning(t('logDetail.recordNotFound'));
      return;
    }
    detail.value = target;
    await nextTick();
    detailContainerRef.value?.closest(".dialog-body")?.scrollTo({ top: 0, behavior: "smooth" });
  } catch {
    ElMessage.error(t('logDetail.switchFailed'));
  } finally {
    navigationDirection.value = 0;
  }
};

const columns: TableColumn[] = [
  {
    prop: "method",
    label: "方法",
    width: 90,
    align: "center",
    filterType: "enum",
    filterOptions: [
      { label: "POST", value: "POST" },
      { label: "PUT", value: "PUT" },
      { label: "DELETE", value: "DELETE" },
    ],
  },
  { prop: "path", label: "路径", minWidth: 220, overflow: true },
  { prop: "description", label: "接口描述", minWidth: 180, overflow: true },
  { prop: "summary", label: "操作摘要", minWidth: 220, overflow: true },
  { prop: "account", label: "账号", minWidth: 140 },
  {
    prop: "response_status",
    label: "状态",
    width: 90,
    align: "center",
    slot: "response_status",
    filterType: "number",
  },
  { prop: "duration_ms", label: "耗时(ms)", width: 100, align: "right" },
  { prop: "ip", label: "IP", minWidth: 130 },
  { prop: "browser", label: "浏览器", minWidth: 150 },
  { prop: "os", label: "操作系统", width: 110 },
  {
    prop: "request_body",
    label: "入参",
    minWidth: 220,
    overflow: true,
    sortable: false, filterable: false },
  {
    prop: "response_body",
    label: "返回",
    minWidth: 220,
    overflow: true,
    sortable: false, filterable: false },
  {
    prop: "created_at",
    label: "时间",
    minWidth: 165,
    filterType: "date",
    formatter: (row: any) => fmtTime(row.created_at),
  },
];

const fetchLogs = (q: any) => getPlatformOperationLogs(q);
</script>

<style scoped>
.detail-tip {
  color: var(--el-text-color-secondary);
  font-size: 12px;
}

.detail-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.detail-navigation {
  display: flex;
  align-items: center;
  gap: 12px;
}

.detail-position {
  min-width: 64px;
  color: var(--el-text-color-secondary);
  font-size: 13px;
  text-align: center;
  font-variant-numeric: tabular-nums;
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
  max-height: 320px;
  overflow: auto;
}
</style>
