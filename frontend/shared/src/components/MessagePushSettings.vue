<template>
  <div class="push-settings">
    <el-alert :title="t('settings.messageSecretHint')" type="info" :closable="false" show-icon class="notice" />
    <el-collapse v-model="expanded">
      <el-collapse-item v-for="group in groups" :key="group.key" :title="t(group.label)" :name="group.key">
        <el-form label-width="145px" :disabled="disabled">
          <el-form-item :label="t('settings.enabled')"><el-switch v-model="draft[group.key].enabled" /></el-form-item>
          <template v-if="group.key === 'wecom'">
            <el-form-item :label="t('settings.webhook')"><el-input v-model="draft.wecom.webhook" type="password" show-password :placeholder="t('settings.secretPlaceholder')" /></el-form-item>
          </template>
          <template v-else-if="group.key === 'dingtalk'">
            <el-form-item :label="t('settings.webhook')"><el-input v-model="draft.dingtalk.webhook" type="password" show-password :placeholder="t('settings.secretPlaceholder')" /></el-form-item>
            <el-form-item :label="t('settings.signSecret')"><el-input v-model="draft.dingtalk.secret" type="password" show-password :placeholder="t('settings.secretPlaceholder')" /></el-form-item>
          </template>
          <template v-else-if="group.key === 'sms'">
            <el-form-item :label="t('settings.provider')">
              <el-select v-model="draft.sms.provider">
                <el-option :label="t('settings.aliyun')" value="aliyun" />
                <el-option :label="t('settings.tencent')" value="tencent" />
              </el-select>
            </el-form-item>
            <template v-if="draft.sms.provider === 'aliyun'">
              <el-form-item label="AccessKeyId"><el-input v-model="draft.sms.access_key_id" /></el-form-item>
              <el-form-item label="AccessKeySecret"><el-input v-model="draft.sms.access_key_secret" type="password" show-password :placeholder="t('settings.secretPlaceholder')" /></el-form-item>
            </template>
            <template v-else>
              <el-form-item label="SecretId"><el-input v-model="draft.sms.secret_id" /></el-form-item>
              <el-form-item label="SecretKey"><el-input v-model="draft.sms.secret_key" type="password" show-password :placeholder="t('settings.secretPlaceholder')" /></el-form-item>
              <el-form-item label="SDK AppId"><el-input v-model="draft.sms.sdk_app_id" /></el-form-item>
            </template>
            <el-form-item :label="t('settings.signName')"><el-input v-model="draft.sms.sign_name" /></el-form-item>
            <el-form-item :label="t('settings.templateCode')"><el-input v-model="draft.sms.template_code" /></el-form-item>
          </template>
          <template v-else-if="group.key === 'miniapp'">
            <el-form-item :label="t('settings.miniappAppId')">
              <el-input v-model="draft.miniapp.app_id" placeholder="wx 开头的小程序 AppID" />
            </el-form-item>
            <el-form-item :label="t('settings.miniappAppSecret')">
              <el-input v-model="draft.miniapp.app_secret" type="password" show-password :placeholder="t('settings.secretPlaceholder')" />
            </el-form-item>
            <el-form-item :label="t('settings.miniappState')">
              <el-select v-model="draft.miniapp.miniprogram_state" style="width: 100%">
                <el-option :label="t('settings.miniappStateFormal')" value="formal" />
                <el-option :label="t('settings.miniappStateTrial')" value="trial" />
                <el-option :label="t('settings.miniappStateDeveloper')" value="developer" />
              </el-select>
            </el-form-item>

            <el-form-item :label="t('settings.miniappTemplates')">
              <div class="tpl-list">
                <div v-for="(tpl, idx) in draft.miniapp.templates" :key="idx" class="tpl-card">
                  <div class="tpl-card-head">
                    <span class="tpl-card-title">{{ t('settings.miniappTemplateIndex', { n: Number(idx) + 1 }) }}</span>
                    <el-switch v-model="tpl.enabled" />
                    <span class="tpl-switch-label">{{ t('settings.miniappTemplateEnabled') }}</span>
                    <el-radio v-model="draft.miniapp.defaultCode" :value="tpl.code" :disabled="!tpl.code">
                      {{ t('settings.miniappTemplateDefault') }}
                    </el-radio>
                    <el-button link type="danger" :disabled="disabled" @click="removeTemplate(Number(idx))">
                      {{ t('settings.miniappTemplateDelete') }}
                    </el-button>
                  </div>
                  <el-row :gutter="12">
                    <el-col :span="12">
                      <el-form-item :label="t('settings.miniappTemplateName')" label-width="92px">
                        <el-input v-model="tpl.name" :placeholder="t('settings.miniappTemplateNamePlaceholder')" />
                      </el-form-item>
                    </el-col>
                    <el-col :span="12">
                      <el-form-item :label="t('settings.miniappTemplateCode')" label-width="92px">
                        <el-input v-model="tpl.code" :placeholder="t('settings.miniappTemplateCodePlaceholder')" />
                      </el-form-item>
                    </el-col>
                  </el-row>
                  <el-form-item :label="t('settings.miniappTemplateId')" label-width="92px">
                    <el-input v-model="tpl.template_id" :placeholder="t('settings.miniappTemplateIdPlaceholder')" />
                  </el-form-item>
                  <el-row :gutter="12">
                    <el-col :span="12">
                      <el-form-item :label="t('settings.miniappTemplatePage')" label-width="92px">
                        <el-input v-model="tpl.page" :placeholder="t('settings.miniappTemplatePagePlaceholder')" />
                      </el-form-item>
                    </el-col>
                    <el-col :span="12">
                      <el-form-item :label="t('settings.miniappTemplateState')" label-width="92px">
                        <el-select v-model="tpl.miniprogram_state" clearable :placeholder="t('settings.miniappTemplateStateInherit')" style="width: 100%">
                          <el-option :label="t('settings.miniappStateFormal')" value="formal" />
                          <el-option :label="t('settings.miniappStateTrial')" value="trial" />
                          <el-option :label="t('settings.miniappStateDeveloper')" value="developer" />
                        </el-select>
                      </el-form-item>
                    </el-col>
                  </el-row>
                  <el-form-item :label="t('settings.miniappTemplateFieldMap')" label-width="92px">
                    <el-input
                      v-model="tpl.field_map"
                      type="textarea"
                      :rows="2"
                      :placeholder="t('settings.miniappFieldMapPlaceholder')"
                    />
                  </el-form-item>
                </div>
                <el-button :disabled="disabled" @click="addTemplate">+ {{ t('settings.miniappTemplateAdd') }}</el-button>
                <div v-if="!draft.miniapp.templates.length" class="tpl-empty">{{ t('settings.miniappTemplateEmpty') }}</div>
              </div>
            </el-form-item>

            <el-alert :title="t('settings.miniappHint')" type="info" :closable="false" show-icon class="miniapp-hint" />
          </template>
        </el-form>
        <div v-if="testChannel" class="test-row">
          <el-button
            v-permission="permission"
            :disabled="disabled"
            :loading="testingChannel === group.key"
            @click="test(group.key)"
          >
            {{ t('settings.testChannel') }}
          </el-button>
          <span class="test-hint">{{ t('settings.testChannelHint') }}</span>
        </div>
      </el-collapse-item>
    </el-collapse>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { t } from '../i18n'

const props = defineProps<{
  config: Record<string, any>
  overrideConfig?: Record<string, any>
  disabled?: boolean
  permission: string
  /** 传入后显示“测试通道”按钮；由平台侧注入 POST /api/platform/message-push-configs/{channel}/test */
  testChannel?: (channel: string) => Promise<{ success: boolean; message: string }>
}>()

const testingChannel = ref<string | null>(null)

async function test(channel: string) {
  if (!props.testChannel) return
  testingChannel.value = channel
  try {
    const result = await props.testChannel(channel)
    if (result?.success) ElMessage.success(result.message || t('settings.testSuccess'))
    else ElMessage.error(result?.message || t('settings.testFailed'))
  } catch {
    // 统一请求拦截器已提示错误，这里仅恢复按钮状态。
  } finally {
    testingChannel.value = null
  }
}

const groups = [
  { key: 'wecom', label: 'settings.wecom' },
  { key: 'dingtalk', label: 'settings.dingtalk' },
  { key: 'sms', label: 'settings.sms' },
  { key: 'miniapp', label: 'settings.miniappSubscribe' }
]
const secretKeys = new Set(['webhook', 'secret', 'access_key', 'access_key_id', 'access_key_secret', 'secret_id', 'secret_key', 'app_secret'])
const smsFields = ['provider', 'access_key_id', 'access_key_secret', 'secret_id', 'secret_key', 'sdk_app_id', 'sign_name', 'template_code']
// miniapp 公共标量字段；templates 数组由专属逻辑处理。
const miniappFields = ['app_id', 'app_secret', 'miniprogram_state']
const expanded = ref(['wecom'])
const draft = reactive<Record<string, any>>({})
let baseline: Record<string, any> = {}

function visibleValue(value: any) {
  return value && typeof value === 'object' && 'value' in value ? value.value : value
}

/** field_map 在表单里以 JSON 文本编辑，回显时把对象/字符串统一成规范化 JSON 文本。 */
function fieldMapToText(value: any): string {
  if (value == null || value === '') return ''
  if (typeof value === 'string') {
    try {
      return JSON.stringify(JSON.parse(value))
    } catch {
      return value
    }
  }
  try {
    return JSON.stringify(value)
  } catch {
    return ''
  }
}

interface MiniappTemplateRow {
  code: string
  name: string
  template_id: string
  page: string
  miniprogram_state: string
  field_map: string
  enabled: boolean
  is_default: boolean
}

function emptyTemplate(): MiniappTemplateRow {
  return { code: '', name: '', template_id: '', page: '', miniprogram_state: '', field_map: '', enabled: true, is_default: false }
}

/** 把后端 templates（field_map 为对象/字符串）或旧顶层单模板规范化为编辑行。 */
function normalizeTemplatesForEdit(templates: any, legacy: any): MiniappTemplateRow[] {
  const rows: MiniappTemplateRow[] = []
  if (Array.isArray(templates)) {
    for (const item of templates) {
      if (!item || typeof item !== 'object') continue
      rows.push({
        code: String(item.code ?? ''),
        name: String(item.name ?? ''),
        template_id: String(item.template_id ?? ''),
        page: String(item.page ?? ''),
        miniprogram_state: String(item.miniprogram_state ?? ''),
        field_map: fieldMapToText(item.field_map),
        enabled: item.enabled !== false,
        is_default: item.is_default === true
      })
    }
  }
  // 旧版单模板配置（顶层 template_id）首次打开时迁移为一个默认模板行，避免丢配置。
  if (!rows.length && legacy && legacy.template_id) {
    rows.push({
      code: 'default',
      name: '默认模板',
      template_id: String(legacy.template_id),
      page: String(legacy.page ?? ''),
      miniprogram_state: String(legacy.miniprogram_state ?? ''),
      field_map: fieldMapToText(legacy.field_map),
      enabled: true,
      is_default: true
    })
  }
  return rows
}

/** 把编辑行规范化为提交给后端的 templates 数组；校验必填与编码唯一，解析 field_map JSON。 */
function canonicalTemplates(rows: any[], defaultCode: string): Record<string, any>[] {
  const result: Record<string, any>[] = []
  for (const row of rows || []) {
    const code = String(row.code ?? '').trim()
    const templateId = String(row.template_id ?? '').trim()
    const name = String(row.name ?? '').trim()
    const page = String(row.page ?? '').trim()
    const state = String(row.miniprogram_state ?? '').trim()
    const fieldMapText = String(row.field_map ?? '').trim()
    // 完全空白的行直接丢弃。
    if (!code && !templateId && !name && !page && !fieldMapText) continue
    if (!code || !templateId) throw new Error(t('settings.miniappTemplateCodeRequired'))
    let fieldMap: Record<string, any> = {}
    if (fieldMapText) {
      let parsed: any
      try {
        parsed = JSON.parse(fieldMapText)
      } catch {
        throw new Error(t('settings.miniappFieldMapInvalid'))
      }
      if (typeof parsed !== 'object' || Array.isArray(parsed) || parsed === null) {
        throw new Error(t('settings.miniappFieldMapInvalid'))
      }
      fieldMap = parsed
    }
    result.push({
      code,
      name: name || code,
      template_id: templateId,
      page,
      miniprogram_state: state,
      field_map: fieldMap,
      enabled: row.enabled !== false,
      is_default: code === defaultCode
    })
  }
  const codes = result.map((item) => item.code)
  if (new Set(codes).size !== codes.length) {
    const dup = codes.find((code, index) => codes.indexOf(code) !== index) || ''
    throw new Error(t('settings.miniappTemplateCodeDuplicate', { code: dup }))
  }
  // 没有显式默认项时，把第一个启用模板标记为默认，保证后端/测试通道有兜底。
  if (result.length && !result.some((item) => item.is_default)) {
    const firstEnabled = result.find((item) => item.enabled) || result[0]
    if (firstEnabled) firstEnabled.is_default = true
  }
  return result
}

function cloneChannel(value: any, groupKey?: string) {
  if (groupKey === 'miniapp') {
    const templates = normalizeTemplatesForEdit(value?.templates, value)
    const defaultCode = templates.find((item) => item.is_default)?.code || templates[0]?.code || ''
    return {
      enabled: Boolean(value?.enabled),
      app_id: visibleValue(value?.app_id) ?? '',
      app_secret: '',
      miniprogram_state: visibleValue(value?.miniprogram_state) || 'formal',
      templates,
      defaultCode
    }
  }
  const result: Record<string, any> = { enabled: Boolean(value?.enabled) }
  const keys = new Set([...secretKeys, ...smsFields, ...miniappFields])
  for (const key of keys) {
    if (key === 'field_map') {
      result[key] = fieldMapToText(visibleValue(value?.[key]))
    } else {
      result[key] = secretKeys.has(key) ? '' : (visibleValue(value?.[key]) ?? '')
    }
  }
  if ('provider' in result) result.provider ||= 'aliyun'
  if ('miniprogram_state' in result && !result.miniprogram_state) result.miniprogram_state = 'formal'
  return result
}

function fill() {
  baseline = JSON.parse(JSON.stringify(props.config || {}))
  for (const group of groups) draft[group.key] = cloneChannel(props.config?.[group.key], group.key)
}
watch(() => props.config, fill, { immediate: true, deep: true })

function addTemplate() {
  const list = draft.miniapp.templates as MiniappTemplateRow[]
  list.push(emptyTemplate())
}

function removeTemplate(index: number) {
  const list = draft.miniapp.templates as MiniappTemplateRow[]
  const removed = list[index]
  list.splice(index, 1)
  if (removed && draft.miniapp.defaultCode === removed.code) {
    draft.miniapp.defaultCode = list[0]?.code || ''
  }
}

/** 保留当前层级已有覆盖，仅提交相对生效配置的实际变化；空密钥由后端沿用原值。 */
function build() {
  const output: Record<string, any> = Object.fromEntries(
    Object.entries(props.overrideConfig || {}).filter(([key]) => !groups.some((group) => group.key === key))
  )
  for (const group of groups) {
    const current = draft[group.key]
    const base = baseline[group.key] || {}
    const existing = props.overrideConfig?.[group.key]
    const patch: Record<string, any> = {}
    if (existing && typeof existing === 'object' && !Array.isArray(existing)) {
      for (const [key, value] of Object.entries(existing)) {
        patch[key] = secretKeys.has(key) ? '' : visibleValue(JSON.parse(JSON.stringify(value)))
      }
    }
    if (current.enabled !== Boolean(base.enabled)) patch.enabled = current.enabled

    if (group.key === 'miniapp') {
      for (const key of ['app_id', 'miniprogram_state']) {
        const value = current[key] ?? ''
        if (value !== (visibleValue(base[key]) ?? '')) patch[key] = value
      }
      if (current.app_secret) patch.app_secret = current.app_secret
      const submitted = canonicalTemplates(current.templates, current.defaultCode)
      const baseRows = normalizeTemplatesForEdit(base.templates, base)
      const baseDefault = baseRows.find((item) => item.is_default)?.code || baseRows[0]?.code || ''
      const baseCanonical = canonicalTemplates(baseRows, baseDefault)
      if (JSON.stringify(submitted) !== JSON.stringify(baseCanonical)) {
        patch.templates = submitted
      }
      if (Object.keys(patch).length) output.miniapp = patch
      continue
    }

    const fields = group.key === 'sms'
      ? smsFields
      : group.key === 'wecom'
        ? ['webhook']
        : group.key === 'miniapp'
          ? miniappFields
          : ['webhook', 'secret']
    for (const key of fields) {
      const value = current[key]
      if (secretKeys.has(key)) {
        if (value) patch[key] = value
        continue
      }
      if (key === 'field_map') {
        const text = String(value ?? '').trim()
        const baseText = fieldMapToText(base[key])
        if (text) {
          let parsed: any
          try {
            parsed = JSON.parse(text)
          } catch {
            throw new Error(t('settings.miniappFieldMapInvalid'))
          }
          if (JSON.stringify(parsed) !== baseText) patch[key] = parsed
        } else if (baseText) {
          // 清空自定义映射：提交空串，后端回退默认 title/content → thing1/thing2。
          patch[key] = ''
        }
        continue
      }
      if (value !== (visibleValue(base[key]) ?? '')) {
        patch[key] = value
      }
    }
    if (Object.keys(patch).length) output[group.key] = patch
  }
  return output
}

defineExpose({ build })
</script>

<style scoped>
.notice { margin-bottom: 12px; }
.push-settings { padding-top: 4px; }
.push-settings :deep(.el-form-item) { margin-bottom: 16px; }
.test-row { display: flex; align-items: center; gap: 12px; padding: 0 0 16px 145px; }
.test-hint { font-size: 12px; color: var(--el-text-color-secondary); }
.miniapp-hint { margin: 0 0 16px 145px; }
.tpl-list { width: 100%; display: flex; flex-direction: column; gap: 10px; }
.tpl-card { border: 1px solid var(--el-border-color); border-radius: 8px; padding: 12px 12px 0; background: var(--el-fill-color-blank); }
.tpl-card-head { display: flex; align-items: center; gap: 10px; margin-bottom: 10px; }
.tpl-card-title { font-weight: 600; font-size: 13px; color: var(--el-text-color-primary); }
.tpl-switch-label { font-size: 12px; color: var(--el-text-color-regular); }
.tpl-card-head .el-radio { margin-right: 0; }
.tpl-card-head .el-button { margin-left: auto; }
.tpl-empty { font-size: 12px; color: var(--el-text-color-secondary); }
</style>
