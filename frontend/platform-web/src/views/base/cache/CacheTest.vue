<template>
  <el-card shadow="never" class="cache-page">
    <template #header>
      <div class="page-header">
        <div>
          <div class="page-title">{{ t('menus.platform_cache_test') }}</div>
          <div class="page-subtitle">验证 Redis 共享缓存命中、TTL、删除与跨实例计数</div>
        </div>
        <el-button :loading="statusLoading" @click="loadStatus">刷新状态</el-button>
      </div>
    </template>

    <el-descriptions :column="3" border size="small">
      <el-descriptions-item label="Redis 状态">
        <el-tag :type="status?.available ? 'success' : 'danger'" effect="light">
          {{ status?.available ? '可用' : '降级' }}
        </el-tag>
      </el-descriptions-item>
      <el-descriptions-item label="键前缀">{{ status?.key_prefix || '-' }}</el-descriptions-item>
      <el-descriptions-item label="默认 TTL">{{ status ? `${status.default_ttl_seconds} 秒` : '-' }}</el-descriptions-item>
    </el-descriptions>

    <el-alert
      v-if="status && !status.available"
      class="degraded-alert"
      type="warning"
      :closable="false"
      show-icon
      :title="status.message"
      description="缓存读写会返回降级状态，字典等业务查询仍会直接访问 PostgreSQL。"
    />

    <el-divider content-position="left">缓存读取效果</el-divider>
    <el-form inline @submit.prevent="readDemo">
      <el-form-item label="缓存键">
        <el-input v-model="readKey" maxlength="64" clearable placeholder="例如 cache-demo" />
      </el-form-item>
      <el-form-item>
        <el-button type="primary" :loading="reading" @click="readDemo">读取 / 回源</el-button>
        <el-button
          v-permission="'cache:manage'"
          type="danger"
          plain
          :loading="deleting"
          @click="removeDemo"
        >
          删除
        </el-button>
      </el-form-item>
    </el-form>

    <el-table :data="readHistory" border size="small" max-height="240" empty-text="点击“读取 / 回源”开始测试">
      <el-table-column label="时间" width="110" prop="read_at" />
      <el-table-column label="缓存键" min-width="140" prop="key" />
      <el-table-column label="来源" width="100">
        <template #default="{ row }: any">
          <el-tag :type="sourceTag(row.source)" size="small" effect="light">{{ sourceLabel(row.source) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="TTL（秒）" width="100">
        <template #default="{ row }: any">{{ row.ttl_seconds ?? '-' }}</template>
      </el-table-column>
      <el-table-column label="耗时（ms）" width="110">
        <template #default="{ row }: any">{{ row.elapsed_ms }}</template>
      </el-table-column>
    </el-table>
    <pre v-if="latestRead?.value" class="cache-value">{{ prettyValue(latestRead.value) }}</pre>

    <el-divider content-position="left">写入缓存</el-divider>
    <el-form label-width="80px" class="block-form">
      <el-form-item label="缓存键">
        <el-input v-model="writeKey" maxlength="64" placeholder="例如 cache-demo" />
      </el-form-item>
      <el-form-item label="JSON 值">
        <el-input
          v-model="writeValue"
          type="textarea"
          :rows="4"
          placeholder='{"message":"hello redis"}'
        />
      </el-form-item>
      <el-form-item label="TTL（秒）">
        <el-input-number v-model="writeTtl" :min="1" :max="86400" :step="10" />
      </el-form-item>
      <el-form-item>
        <el-button v-permission="'cache:manage'" type="primary" :loading="writing" @click="writeDemo">
          写入缓存
        </el-button>
      </el-form-item>
    </el-form>

    <el-divider content-position="left">分布式计数器</el-divider>
    <el-alert
      class="counter-tip"
      type="info"
      :closable="false"
      show-icon
      title="多个后端实例连接同一个 Redis 时，INCR 结果会持续共享累加。"
    />
    <el-form inline @submit.prevent="incrementCounter">
      <el-form-item label="计数器键">
        <el-input v-model="counterKey" maxlength="64" placeholder="例如 demo_counter" />
      </el-form-item>
      <el-form-item>
        <el-button v-permission="'cache:manage'" type="primary" :loading="counting" @click="incrementCounter">
          计数 +1
        </el-button>
      </el-form-item>
      <el-form-item label="当前值">
        <span class="counter-value">{{ counterResult?.value ?? '-' }}</span>
      </el-form-item>
    </el-form>
  </el-card>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { t } from '@shared/i18n'
import {
  deleteCacheDemo,
  getCacheStatus,
  incrementCacheCounter,
  readCacheDemo,
  writeCacheDemo,
  type CacheCounterResult,
  type CacheDemoResult,
  type CacheStatus
} from '../../../api'

const status = ref<CacheStatus | null>(null)
const statusLoading = ref(false)
const readKey = ref('cache-demo')
const reading = ref(false)
const deleting = ref(false)
const readHistory = ref<Array<CacheDemoResult & { read_at: string }>>([])
const latestRead = computed(() => readHistory.value[0])
const writeKey = ref('cache-demo')
const writeValue = ref('{"message":"hello redis"}')
const writeTtl = ref(60)
const writing = ref(false)
const counterKey = ref('demo_counter')
const counting = ref(false)
const counterResult = ref<CacheCounterResult | null>(null)

onMounted(loadStatus)

async function loadStatus() {
  statusLoading.value = true
  try {
    status.value = await getCacheStatus()
  } catch {
    // 拦截器已提示
  } finally {
    statusLoading.value = false
  }
}

async function readDemo() {
  if (!readKey.value.trim()) {
    ElMessage.warning('请输入缓存键')
    return
  }
  reading.value = true
  try {
    const result = await readCacheDemo(readKey.value.trim())
    readHistory.value.unshift({
      ...result,
      read_at: new Date().toLocaleTimeString('zh-CN', { hour12: false })
    })
    readHistory.value = readHistory.value.slice(0, 8)
  } catch {
    // 拦截器已提示
  } finally {
    reading.value = false
  }
}

async function writeDemo() {
  if (!writeKey.value.trim()) {
    ElMessage.warning('请输入缓存键')
    return
  }
  let value: unknown
  try {
    value = JSON.parse(writeValue.value)
  } catch {
    ElMessage.warning('缓存值必须是合法 JSON')
    return
  }
  writing.value = true
  try {
    const result = await writeCacheDemo({
      key: writeKey.value.trim(),
      value,
      ttl_seconds: writeTtl.value
    })
    ElMessage[result.success ? 'success' : 'warning'](result.message)
  } catch {
    // 拦截器已提示
  } finally {
    writing.value = false
  }
}

async function removeDemo() {
  if (!readKey.value.trim()) {
    ElMessage.warning('请输入缓存键')
    return
  }
  try {
    await ElMessageBox.confirm(`确认删除缓存键「${readKey.value.trim()}」？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  deleting.value = true
  try {
    const result = await deleteCacheDemo(readKey.value.trim())
    ElMessage[result.success ? 'success' : 'warning'](result.message)
  } catch {
    // 拦截器已提示
  } finally {
    deleting.value = false
  }
}

async function incrementCounter() {
  if (!counterKey.value.trim()) {
    ElMessage.warning('请输入计数器键')
    return
  }
  counting.value = true
  try {
    counterResult.value = await incrementCacheCounter(counterKey.value.trim())
  } catch {
    // 拦截器已提示
  } finally {
    counting.value = false
  }
}

function sourceLabel(source: CacheDemoResult['source']) {
  if (source === 'hit') return '命中'
  if (source === 'miss') return '未命中'
  return '数据库回源'
}

function sourceTag(source: CacheDemoResult['source']): 'success' | 'warning' | 'info' {
  if (source === 'hit') return 'success'
  if (source === 'miss') return 'warning'
  return 'info'
}

function prettyValue(value: string) {
  try {
    return JSON.stringify(JSON.parse(value), null, 2)
  } catch {
    return value
  }
}
</script>

<style scoped>
.cache-page {
  max-width: 1180px;
}

.page-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.page-title {
  font-size: 16px;
  font-weight: 600;
}

.page-subtitle,
.counter-tip {
  margin-top: 6px;
  color: var(--el-text-color-secondary);
  font-size: 13px;
}

.degraded-alert {
  margin-top: 14px;
}

.cache-value {
  margin: 10px 0 0;
  padding: 12px;
  overflow: auto;
  border-radius: 6px;
  background: var(--el-fill-color-light);
  color: var(--el-text-color-primary);
  font: 12px/1.6 Consolas, Monaco, monospace;
}

.block-form {
  max-width: 760px;
}

.counter-value {
  font-size: 20px;
  font-weight: 600;
  color: var(--el-color-primary);
}
</style>
