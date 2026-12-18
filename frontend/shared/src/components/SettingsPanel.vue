<template>
  <el-card shadow="never" class="settings-card" v-loading="loading">
    <template #header>
      <div class="settings-heading">
        <div>
          <h2>{{ t('settings.title') }}</h2>
          <p>{{ t('settings.description') }}</p>
        </div>
      </div>
    </template>

    <el-tabs v-model="activeCategory" class="settings-tabs" @tab-change="loadCategory">
      <el-tab-pane v-for="category in categories" :key="category.key" :label="category.label" :name="category.key" />
    </el-tabs>

    <el-alert
      v-if="activeCategory === 'payment'"
      class="setting-hint"
      type="info"
      :closable="false"
      show-icon
      :title="t('settings.paymentHint')"
    />

    <section class="setting-block">
      <h3>{{ activeCategoryLabel }}</h3>
      <SettingsForm
        v-if="activeDefinition && activeDefinition.fields"
        :model-value="form"
        :fields="activeDefinition.fields"
        @update:model-value="form = $event"
      />
      <MessagePushSettings
        v-else-if="activeDefinition?.component === 'message-push'"
        ref="pushRef"
        :config="current?.effective_config || {}"
        :override-config="current?.config || {}"
        :permission="'platform_settings:edit'"
        :test-channel="testChannel"
      />
      <StorageSettings
        v-else-if="activeDefinition?.component === 'storage'"
        ref="storageRef"
        :config="current?.effective_config || {}"
        :override-config="current?.config || {}"
        :permission="'platform_settings:edit'"
        :test-storage="testStorage"
      />
      <el-form v-else label-width="150px" class="setting-form">
        <el-form-item :label="t('settings.jsonConfig')">
          <el-input v-model="extraJson" type="textarea" :rows="10" />
        </el-form-item>
      </el-form>
      <el-collapse v-if="hasExtraFields">
        <el-collapse-item :title="t('settings.jsonConfig')" name="extra">
          <el-input v-model="extraJson" type="textarea" :rows="5" />
        </el-collapse-item>
      </el-collapse>
      <div class="setting-actions">
        <el-button
          v-permission="'platform_settings:edit'"
          type="primary"
          :loading="saving"
          :disabled="saving"
          @click="save"
        >
          {{ t('common.save') }}
        </el-button>
      </div>
    </section>
  </el-card>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import type { SettingView } from '../types/settings'
import { createSettingDefaults, getSettingCategory, isMaskedSecret, settingCategories } from '../settings'
import { t } from '../i18n'
import MessagePushSettings from './MessagePushSettings.vue'
import SettingsForm from './SettingsForm.vue'
import StorageSettings from './StorageSettings.vue'

const props = defineProps<{
  listSettings: () => Promise<SettingView[]>
  saveSetting: (category: string, config: Record<string, unknown>) => Promise<unknown>
  testStorage?: () => Promise<unknown>
  testChannel?: (channel: string) => Promise<{ success: boolean; message: string }>
}>()

const activeCategory = ref(settingCategories[0]?.key || '')
const settings = ref<SettingView[]>([])
const loading = ref(false)
let loadRequestId = 0
const saving = ref(false)
const form = ref<Record<string, any>>({})
const extraJson = ref('{}')
const pushRef = ref<any>()
const storageRef = ref<any>()
const current = computed(() => settings.value.find((item) => item.category === activeCategory.value))
const activeDefinition = computed(() => getSettingCategory(activeCategory.value))
const categories = computed(() => {
  const items = settingCategories.map((category) => ({ key: category.key, label: t(category.label) }))
  const known = new Set(items.map((item) => item.key))
  for (const item of settings.value) {
    if (!known.has(item.category)) {
      known.add(item.category)
      items.push({ key: item.category, label: item.category })
    }
  }
  return items
})
const activeCategoryLabel = computed(() => categories.value.find((item) => item.key === activeCategory.value)?.label || activeCategory.value)
const hasExtraFields = computed(() => {
  const definition = activeDefinition.value
  if (!definition?.fields) return false
  const known = new Set(definition.fields.map((field) => field.key))
  return Object.keys(current.value?.effective_config || {}).some((key) => !known.has(key))
})

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value))
}

async function loadSettings() {
  const requestId = ++loadRequestId
  loading.value = true
  try {
    const loaded = await props.listSettings()
    if (requestId !== loadRequestId) return
    settings.value = loaded
    if (!categories.value.some((item) => item.key === activeCategory.value)) {
      activeCategory.value = categories.value[0]?.key || ''
    }
    fillForm()
  } finally {
    if (requestId === loadRequestId) loading.value = false
  }
}

function loadCategory() {
  fillForm()
}

function fillForm() {
  const definition = activeDefinition.value
  const values = current.value?.effective_config || {}
  if (definition?.fields) {
    const next = { ...createSettingDefaults(definition), ...clone(values) }
    for (const field of definition.fields) {
      if ((field.secret || field.type === 'password') && isMaskedSecret(next[field.key])) next[field.key] = ''
      // 旧数据里 select 可能是空字符串或不在选项内的历史值（如旧版自由文本支付提供商），
      // 统一回退到字段默认值，避免下拉框空白或提交无效渠道。
      if (field.type === 'select') {
        const validValues = new Set((field.options || []).map((option) => option.value))
        const current = next[field.key]
        const isEmpty = current === '' || current === null || current === undefined
        const isInvalid = (validValues.size > 0 && !validValues.has(current as any)) as boolean
        if (isEmpty || isInvalid) next[field.key] = field.default ?? ''
      }
    }
    form.value = next
    const known = new Set(definition.fields.map((field) => field.key))
    const extra = Object.fromEntries(Object.entries(values).filter(([key]) => !known.has(key)))
    extraJson.value = JSON.stringify(extra, null, 2)
    return
  }
  form.value = {}
  extraJson.value = JSON.stringify(values, null, 2)
}

function buildFieldConfig() {
  const definition = activeDefinition.value
  if (!definition?.fields) return {}
  const base = current.value?.config || {}
  const output: Record<string, any> = clone(base)
  for (const field of definition.fields) {
    const value = form.value[field.key]
    if (field.secret || field.type === 'password') {
      if (value !== '') output[field.key] = value
      else if (Object.prototype.hasOwnProperty.call(base, field.key)) output[field.key] = ''
      else delete output[field.key]
      continue
    }
    output[field.key] = value
  }
  return output
}

async function save() {
  let extra: Record<string, unknown> = {}
  try {
    extra = JSON.parse(extraJson.value || '{}')
    if (!extra || Array.isArray(extra) || typeof extra !== 'object') throw new Error()
  } catch {
    ElMessage.error(t('settings.invalidJson'))
    return
  }
  saving.value = true
  try {
    let config: Record<string, unknown>
    if (
      activeDefinition.value?.component === 'message-push' ||
      activeDefinition.value?.component === 'storage'
    ) {
      const componentRef =
        activeDefinition.value.component === 'storage' ? storageRef.value : pushRef.value
      const build = componentRef?.build
      if (typeof build !== 'function') {
        ElMessage.error(t('settings.formNotReady'))
        return
      }
      config = build()
    } else if (activeDefinition.value?.fields) {
      config = { ...buildFieldConfig(), ...extra }
    } else {
      config = extra
    }
    await props.saveSetting(activeCategory.value, config)
    ElMessage.success(t('settings.saved'))
    await loadSettings()
  } catch (error) {
    ElMessage.error(error instanceof Error ? error.message : t('auth.requestFailed'))
    // 保存失败后回到服务器上的已保存配置，避免失败的输入残留在表单里被再次提交。
    await loadSettings().catch(() => {})
  } finally {
    saving.value = false
  }
}

onMounted(() => {
  void loadSettings()
})
</script>

<style scoped>
.settings-heading, .setting-actions { display: flex; justify-content: space-between; align-items: center; gap: 16px; }
.settings-heading h2, .setting-block h3 { margin: 0 0 6px; color: var(--text-primary); }
.settings-heading p { margin: 0; color: var(--text-secondary); font-size: 13px; }
.settings-tabs { margin-top: 18px; }
.setting-hint { margin-top: 14px; max-width: 850px; }
.setting-block { max-width: 850px; padding: 20px; border: 1px solid var(--border-color); border-radius: 10px; background: var(--bg-subtle); }
.setting-form { margin-top: 22px; }
.setting-form .el-input, .setting-form .el-select { max-width: 480px; }
.setting-actions { justify-content: flex-end; margin-top: 24px; }
</style>
