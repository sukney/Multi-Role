<template>
  <div class="storage-settings">
    <el-alert :title="t('settings.storageHint')" type="info" :closable="false" show-icon class="notice" />
    <el-form label-width="160px" :disabled="disabled">
      <el-form-item :label="t('settings.storageEnabled')"><el-switch v-model="draft.enabled" /></el-form-item>
      <el-form-item :label="t('settings.storageProvider')">
        <el-select v-model="draft.provider">
          <el-option label="MinIO" value="minio" />
          <el-option label="阿里云 OSS" value="oss" />
          <el-option label="腾讯云 COS" value="cos" />
        </el-select>
      </el-form-item>
      <el-form-item :label="t('settings.maxFileSize')">
        <el-input-number v-model="draft.maxFileSizeMiB" :min="1" :max="5120" :precision="0" />
        <span class="unit">MiB</span>
      </el-form-item>
      <el-form-item :label="t('settings.multipartThreshold')">
        <el-input-number v-model="draft.multipartThresholdMiB" :min="1" :max="5120" :precision="0" />
        <span class="unit">MiB</span>
      </el-form-item>
      <el-form-item :label="t('settings.partSize')">
        <el-input-number v-model="draft.partSizeMiB" :min="5" :max="5120" :precision="0" />
        <span class="unit">MiB</span>
      </el-form-item>
    </el-form>

    <el-collapse v-model="expanded">
      <el-collapse-item v-for="provider in providers" :key="provider" :title="providerLabel(provider)" :name="provider">
        <el-form label-width="160px" :disabled="disabled">
          <template v-if="provider === 'minio'">
            <el-form-item label="Endpoint"><el-input v-model="draft.providers.minio.endpoint" placeholder="http://127.0.0.1:9000" /></el-form-item>
            <el-form-item :label="t('settings.pathStyle')"><el-switch v-model="draft.providers.minio.pathStyle" /></el-form-item>
          </template>
          <el-form-item v-else :label="t('settings.endpoint')">
            <el-input v-model="draft.providers[provider].endpoint" :placeholder="provider === 'oss' ? 'oss-cn-hangzhou.aliyuncs.com' : 'cos.ap-shanghai.myqcloud.com'" />
          </el-form-item>
          <el-form-item :label="t('settings.bucket')"><el-input v-model="draft.providers[provider].bucket" /></el-form-item>
          <el-form-item label="Region"><el-input v-model="draft.providers[provider].region" :placeholder="provider === 'minio' ? '留空默认 us-east-1' : ''" /></el-form-item>
          <template v-if="provider === 'minio'">
            <el-form-item label="AccessKey"><el-input v-model="draft.providers.minio.accessKey" type="password" show-password :placeholder="secretPlaceholder('minio', 'accessKey')" /></el-form-item>
            <el-form-item label="SecretKey"><el-input v-model="draft.providers.minio.secretKey" type="password" show-password :placeholder="secretPlaceholder('minio', 'secretKey')" /></el-form-item>
          </template>
          <template v-else-if="provider === 'oss'">
            <el-form-item label="AccessKeyId"><el-input v-model="draft.providers.oss.accessKeyId" type="password" show-password :placeholder="secretPlaceholder('oss', 'accessKeyId')" /></el-form-item>
            <el-form-item label="AccessKeySecret"><el-input v-model="draft.providers.oss.accessKeySecret" type="password" show-password :placeholder="secretPlaceholder('oss', 'accessKeySecret')" /></el-form-item>
          </template>
          <template v-else>
            <el-form-item label="SecretId"><el-input v-model="draft.providers.cos.secretId" type="password" show-password :placeholder="secretPlaceholder('cos', 'secretId')" /></el-form-item>
            <el-form-item label="SecretKey"><el-input v-model="draft.providers.cos.secretKey" type="password" show-password :placeholder="secretPlaceholder('cos', 'secretKey')" /></el-form-item>
          </template>
        </el-form>
      </el-collapse-item>
    </el-collapse>
    <el-button v-if="testStorage" v-permission="permission" :disabled="disabled || testing" :loading="testing" class="test-button" @click="test">
      {{ t('settings.testStorage') }}
    </el-button>
    <p class="test-hint">{{ t('settings.storageTestHint') }}</p>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { t } from '../i18n'
import type { SecretValue, StorageConfig, StorageProviderKind } from '../types/storage'

const props = defineProps<{
  config: Record<string, unknown>
  overrideConfig?: Record<string, unknown>
  disabled?: boolean
  permission: string
  testStorage?: () => Promise<unknown>
}>()

const providers: StorageProviderKind[] = ['minio', 'oss', 'cos']
const secretFields: Record<StorageProviderKind, string[]> = {
  minio: ['accessKey', 'secretKey'], oss: ['accessKeyId', 'accessKeySecret'], cos: ['secretId', 'secretKey'],
}
const plainFields: Record<StorageProviderKind, string[]> = {
  minio: ['endpoint', 'bucket', 'region', 'pathStyle'], oss: ['endpoint', 'bucket', 'region'], cos: ['endpoint', 'bucket', 'region'],
}
const expanded = ref<StorageProviderKind[]>(['minio'])
const testing = ref(false)
const draft = reactive({
  enabled: false,
  provider: 'minio' as StorageProviderKind,
  maxFileSizeMiB: 5120,
  multipartThresholdMiB: 20,
  partSizeMiB: 10,
  providers: {} as StorageConfig['providers'],
})
let baseline: Record<string, any> = {}
const configuredSecrets = reactive({ minio: {} as Record<string, boolean>, oss: {} as Record<string, boolean>, cos: {} as Record<string, boolean> })

function clone<T>(value: T): T { return JSON.parse(JSON.stringify(value)) }
function secretPlaceholder(provider: StorageProviderKind, field: string): string {
  return configuredSecrets[provider][field] ? t('settings.secretConfigured') : ''
}
function providerLabel(provider: StorageProviderKind) { return provider === 'minio' ? 'MinIO' : provider === 'oss' ? '阿里云 OSS' : '腾讯云 COS' }

function fill() {
  baseline = clone(props.config || {})
  const config = baseline as Partial<StorageConfig>
  draft.enabled = Boolean(config.enabled)
  draft.provider = config.provider || 'minio'
  draft.maxFileSizeMiB = Math.round((config.maxFileSize || 5120 * 1024 * 1024) / 1024 / 1024)
  draft.multipartThresholdMiB = Math.round((config.multipartThreshold || 20 * 1024 * 1024) / 1024 / 1024)
  draft.partSizeMiB = Math.round((config.partSize || 10 * 1024 * 1024) / 1024 / 1024)
  for (const provider of providers) {
    const effective = config.providers?.[provider] || {}
    draft.providers[provider] = { ...clone(effective) } as any
    ;(configuredSecrets as any)[provider] = {}
    for (const field of secretFields[provider]) {
      const value = (draft.providers[provider] as any)[field]
      ;(configuredSecrets as any)[provider][field] = !!(value && typeof value === 'object' && (value as SecretValue).configured)
      ;(draft.providers[provider] as any)[field] = ''
    }
  }
  expanded.value = [draft.provider]
}
watch(() => props.config, fill, { immediate: true, deep: true })

async function test() {
  testing.value = true
  try {
    await props.testStorage?.()
    ElMessage.success(t('settings.testSuccess'))
  } finally { testing.value = false }
}

/** 只提交当前层级的覆盖项；空密钥不覆盖已加密保存的服务端凭据。 */
function build(): Record<string, unknown> {
  if (draft.multipartThresholdMiB > draft.maxFileSizeMiB) throw new Error(t('settings.storageThresholdInvalid'))
  if (draft.enabled) {
    const provider = draft.providers[draft.provider]
    const required = draft.provider === 'minio' ? ['endpoint', 'bucket'] : ['bucket', 'region']
    if (required.some((field) => !String((provider as any)[field] || '').trim())) throw new Error(t('settings.storageProviderRequired'))
    if (secretFields[draft.provider].some((field) => !(provider as any)[field] && !configuredSecrets[draft.provider][field])) {
      throw new Error(t('settings.storageProviderRequired'))
    }
  }
  const output: Record<string, any> = { ...clone(props.overrideConfig || {}) }
  const values = {
    enabled: draft.enabled,
    provider: draft.provider,
    maxFileSize: draft.maxFileSizeMiB * 1024 * 1024,
    multipartThreshold: draft.multipartThresholdMiB * 1024 * 1024,
    partSize: draft.partSizeMiB * 1024 * 1024,
  }
  // 后端按层级整体替换 config（不是深合并）：这里绝不能把"没有变化"的键从 output 里删掉，
  // 否则 provider / enabled 这类未改动字段会从库里消失，回落默认值（如 provider 变 minio）后校验报错。
  for (const [field, value] of Object.entries(values)) {
    if (JSON.stringify(value) !== JSON.stringify(baseline[field])) output[field] = value
  }
  for (const provider of providers) {
    const existing = output.providers?.[provider]
    const patch: Record<string, any> = existing && typeof existing === 'object' ? clone(existing) : {}
    for (const field of plainFields[provider]) {
      const value = (draft.providers[provider] as any)[field]
      if (value !== baseline.providers?.[provider]?.[field]) patch[field] = value
    }
    for (const field of secretFields[provider]) {
      const value = (draft.providers[provider] as any)[field]
      if (value) patch[field] = value
      else if (Object.prototype.hasOwnProperty.call(existing || {}, field)) patch[field] = ''
      else delete patch[field]
    }
    if (Object.keys(patch).length) {
      output.providers ||= {}
      output.providers[provider] = patch
    }
  }
  return output
}
defineExpose({ build })
</script>

<style scoped>
.notice { margin-bottom: 16px; }
.unit { margin-left: 8px; }
.test-button { margin-top: 16px; }
.test-hint { color: var(--el-text-color-secondary); font-size: 12px; margin-top: 8px; }
</style>
