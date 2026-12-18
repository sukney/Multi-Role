<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">{{ t('menus.platform_message_announcements') }}</div>
    </template>

    <el-form ref="formRef" :model="form" :rules="rules" label-width="130px" class="announcement-form">
      <el-form-item :label="t('message.template')">
        <Select
          v-model="form.templateId"
          clearable
          filterable
          :placeholder="t('message.templatePlaceholder')"
          :fetch="fetchTemplateOptions"
          style="width: 320px"
          @itemchange="onTemplateItemChange"
        />
      </el-form-item>
      <el-form-item :label="t('message.title')" prop="title">
        <el-input v-model="form.title" maxlength="200" show-word-limit />
      </el-form-item>
      <el-form-item :label="t('message.content')" prop="content">
        <el-input v-model="form.content" type="textarea" :rows="9" maxlength="100000" show-word-limit />
      </el-form-item>
      <el-form-item :label="t('message.variables')">
        <el-input
          v-model="form.variablesText"
          type="textarea"
          :rows="3"
          :placeholder="t('message.variablesPlaceholder')"
          class="variables-input"
        />
      </el-form-item>

      <el-divider content-position="left">{{ t('message.recipient') }}</el-divider>
      <el-form-item :label="t('message.recipientType')">
        <el-radio-group v-model="form.recipient.kind" @change="onKindChange">
          <el-radio-button value="all">{{ t('message.recipientAll') }}</el-radio-button>
          <el-radio-button value="users">{{ t('message.recipientUsers') }}</el-radio-button>
          <el-radio-button value="role">{{ t('message.recipientRole') }}</el-radio-button>
          <el-radio-button value="org">{{ t('message.recipientOrg') }}</el-radio-button>
        </el-radio-group>
      </el-form-item>
      <el-form-item v-if="form.recipient.kind === 'users'" :label="t('message.selectRecipient')">
        <div class="target-groups">
          <div class="target-group">
            <div class="target-group-title">{{ t('message.recipientGroupPlatform') }}</div>
            <Select
              v-model="form.recipient.targets.platform"
              multiple
              filterable
              :fetch="fetchPlatformOptions"
              style="width: 100%"
            />
          </div>
        </div>
      </el-form-item>
      <el-form-item v-else-if="form.recipient.kind === 'role'" :label="t('message.selectRecipient')">
        <Select
          :key="'role'"
          v-model="form.recipient.ids"
          multiple
          filterable
          :fetch="fetchRoleOptions"
          style="width: 100%"
        />
      </el-form-item>
      <el-form-item v-else-if="form.recipient.kind === 'org'" :label="t('message.selectRecipient')">
        <TreeSelect
          v-model="form.recipient.ids"
          :fetch="fetchOrgOptions"
          :props="{ label: 'name', children: 'children', value: 'id' }"
          multiple
          filterable
          check-strictly
          node-key="id"
          :render-after-expand="false"
          style="width: 100%"
        />
      </el-form-item>
      <el-form-item v-if="form.recipient.kind === 'org'">
        <el-checkbox v-model="form.recipient.includeChildren">{{ t('message.includeChildren') }}</el-checkbox>
      </el-form-item>
      <el-alert class="recipient-help" :title="t('message.recipientHelp')" type="info" :closable="false" show-icon />

      <el-divider content-position="left">{{ t('message.channels') }}</el-divider>
      <el-form-item :label="t('message.channels')">
        <el-checkbox-group v-model="form.channels">
          <el-checkbox-button value="inapp">{{ t('message.channelInapp') }}</el-checkbox-button>
          <el-checkbox-button value="wecom">{{ t('settings.wecom') }}</el-checkbox-button>
          <el-checkbox-button value="dingtalk">{{ t('settings.dingtalk') }}</el-checkbox-button>
          <el-checkbox-button value="sms">{{ t('settings.sms') }}</el-checkbox-button>
          <el-checkbox-button value="miniapp">{{ t('message.channelMiniapp') }}</el-checkbox-button>
        </el-checkbox-group>
      </el-form-item>
      <el-alert
        v-if="form.channels.includes('miniapp')"
        class="channel-hint"
        :title="t('message.miniappChannelHint')"
        type="warning"
        :closable="false"
        show-icon
      />
      <el-form-item
        v-if="form.channels.includes('miniapp')"
        :label="t('message.miniappTemplate')"
      >
        <Select
          v-model="form.miniappTemplateCode"
          clearable
          filterable
          :placeholder="t('message.miniappTemplatePlaceholder')"
          :fetch="fetchMiniappTemplateOptions"
          style="width: 360px"
        />
      </el-form-item>
      <el-form-item :label="t('message.category')">
        <el-select v-model="form.category" style="width: 220px">
          <el-option v-for="item in categories" :key="item" :label="t(`message.category_${item}`)" :value="item" />
        </el-select>
      </el-form-item>
      <el-form-item :label="t('message.level')">
        <el-select v-model="form.level" style="width: 220px">
          <el-option v-for="item in levels" :key="item" :label="t(`message.level_${item}`)" :value="item" />
        </el-select>
      </el-form-item>
      <el-form-item :label="t('message.jumpUrl')">
        <el-input v-model="form.jumpUrl" :placeholder="t('message.jumpUrlPlaceholder')" maxlength="500" />
      </el-form-item>

      <el-form-item :label="t('message.expiresAt')">
        <el-date-picker
          v-model="form.expiresAt"
          type="datetime"
          :placeholder="t('message.expiresAtPlaceholder')"
          clearable
          style="width: 260px"
        />
      </el-form-item>
      <el-form-item>
        <el-button v-permission="'message:announcement'" type="primary" :loading="sending" @click="submit">
          {{ t('message.sendMessage') }}
        </el-button>
      </el-form-item>
    </el-form>

    <el-dialog v-model="resultVisible" :title="t('message.publishResultTitle')" width="520px" destroy-on-close>
      <el-descriptions v-if="result" :column="1" border>
        <el-descriptions-item :label="t('message.resultMessageId')">{{ result.messageId }}</el-descriptions-item>
        <el-descriptions-item :label="t('message.resultRecipientCount')">{{ result.recipientCount }}</el-descriptions-item>
        <el-descriptions-item :label="t('message.resultDeliveryCount')">{{ result.deliveryCount }}</el-descriptions-item>
        <el-descriptions-item :label="t('message.resultCreatedAt')">{{ fmtTime(result.createdAt) }}</el-descriptions-item>
      </el-descriptions>
      <template #footer>
        <el-button @click="resultVisible = false">{{ t('common.close') }}</el-button>
        <el-button v-permission="'message:announcement'" type="danger" :loading="revoking" @click="revokeResult">
          {{ t('message.revoke') }}
        </el-button>
      </template>
    </el-dialog>
  </el-card>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import type { FormInstance, FormRules } from 'element-plus'
import { t } from '@shared/i18n'
import { fmtTime } from '@shared/utils/format'
import Select from '@shared/components/Select.vue'
import TreeSelect from '@shared/components/TreeSelect.vue'
import { getRoles, getOrgs } from '../../../api'
import {
  getMessageTemplates,
  getMiniappTemplates,
  getRecipientOptions,
  publishAnnouncement,
  revokeMessage,
  type AnnouncementRequest,
  type MessageTemplate,
  type PublishResult,
  type RecipientOptionsView
} from '../../../api/modules/base/message'

const formRef = ref<FormInstance>()
const sending = ref(false)
const revoking = ref(false)
const resultVisible = ref(false)
const result = ref<PublishResult | null>(null)
const levels = ['info', 'warning', 'critical']
const categories = ['system', 'announcement', 'todo']

const form = reactive<{
  templateId: string
  variablesText: string
  title: string
  content: string
  category: string
  level: string
  channels: string[]
  miniappTemplateCode: string
  jumpUrl: string
  expiresAt: Date | null
  recipient: {
    kind: string
    ids: string[]
    includeChildren: boolean
    targets: { platform: string[] }
  }
}>({
  templateId: '',
  variablesText: '{}',
  title: '',
  content: '',
  category: 'system',
  level: 'info',
  channels: ['inapp'],
  miniappTemplateCode: '',
  jumpUrl: '',
  expiresAt: null,
  recipient: {
    kind: 'all',
    ids: [],
    includeChildren: false,
    targets: { platform: [] }
  }
})

const rules: FormRules = {
  title: [{ required: true, message: t('message.titleRequired'), trigger: 'blur' }],
  content: [{ required: true, message: t('message.contentRequired'), trigger: 'blur' }]
}

/** shared TreeSelect 每次展开时重新拉部门树。 */
async function fetchOrgOptions() {
  const items = await getOrgs()
  const nodes = new Map<string, any>(items.map((item) => [String(item.id), { ...item, children: [] }]))
  const roots: any[] = []
  nodes.forEach((node) => {
    const parent = node.parent_id ? nodes.get(String(node.parent_id)) : null
    if (parent) parent.children.push(node)
    else roots.push(node)
  })
  return roots
}

function onKindChange() {
  form.recipient.ids = []
  form.recipient.includeChildren = false
  form.recipient.targets.platform = []
  if (form.recipient.kind === 'users') {
    // 每次进入指定人员模式都重新拉取，避免漏掉刚创建的账号。
    recipientOptions.value = null
  }
}

/** shared Select 每次展开时重新拉模板，保证新建模板即时可选。 */
async function fetchTemplateOptions() {
  const rows = await getMessageTemplates()
  return (rows || [])
    .filter((item) => item.enabled)
    .map((item) => ({
      label: item.name,
      value: String(item.id),
      template: item
    }))
}

/** 小程序订阅模板选项（勾选 miniapp 渠道后下拉选择，值为模板 code）。 */
async function fetchMiniappTemplateOptions() {
  const rows = await getMiniappTemplates()
  return (rows || [])
    .filter((item) => item.enabled !== false)
    .map((item) => ({
      label: `${item.name}（${item.templateId}）`,
      value: item.code
    }))
}

/** 选中模板后回填标题/正文/默认渠道，变量留给用户填写。 */
function onTemplateItemChange(_value: unknown, item: any) {
  const template = item?.template as MessageTemplate | undefined
  if (!template) return
  form.title = template.titleTemplate
  form.content = template.contentTemplate
  if (template.defaultChannels?.length) {
    form.channels = [...template.defaultChannels]
  }
  if (template.category === 'system' || template.category === 'announcement' || template.category === 'todo') {
    form.category = template.category
  }
  ElMessage.success(t('message.templateApplied', { name: template.name }))
}

/** 收件人选项缓存（平台后台用户）。 */
const recipientOptions = ref<RecipientOptionsView | null>(null)

async function loadRecipientOptions() {
  if (recipientOptions.value) return recipientOptions.value
  recipientOptions.value = await getRecipientOptions()
  return recipientOptions.value
}

function boundTag(bound: boolean) {
  return bound ? t('message.openidBound') : t('message.openidUnbound')
}

async function fetchPlatformOptions() {
  const data = await loadRecipientOptions()
  return data.platform.map((item) => ({
    label: `${item.name || item.phone || item.id}（${boundTag(item.openidBound)}）`,
    value: String(item.id)
  }))
}

/** 角色收件人选项（kind=role）。 */
async function fetchRoleOptions() {
  const page = await getRoles({ page: 1, pageSize: 1000, all: true })
  return page.items.map((item) => ({
    label: item.enabled === false ? `${item.name}（已停用）` : item.name,
    value: String(item.id),
    disabled: item.enabled === false
  }))
}

/** 解析模板变量 JSON；空文本视为 {}，非法 JSON 返回 null。 */
function parseVariables(): Record<string, unknown> | null {
  const text = form.variablesText.trim()
  if (!text) return {}
  try {
    const parsed = JSON.parse(text)
    if (parsed === null) return {}
    if (typeof parsed !== 'object' || Array.isArray(parsed)) return null
    return parsed as Record<string, unknown>
  } catch {
    return null
  }
}

async function submit() {
  await formRef.value?.validate()
  if (!form.channels.length) {
    ElMessage.warning(t('message.channelsRequired'))
    return
  }
  if (form.recipient.kind === 'users') {
    const targetCount = form.recipient.targets.platform.length
    if (!targetCount) {
      ElMessage.warning(t('message.recipientRequired'))
      return
    }
  } else if (form.recipient.kind !== 'all' && !form.recipient.ids.length) {
    ElMessage.warning(t('message.recipientRequired'))
    return
  }
  const variables = parseVariables()
  if (variables === null) {
    ElMessage.warning(t('message.variablesInvalid'))
    return
  }
  const payload: AnnouncementRequest = {
    title: form.title,
    content: form.content,
    category: form.category,
    level: form.level,
    channels: [...form.channels],
    miniappTemplateCode:
      form.channels.includes('miniapp') && form.miniappTemplateCode
        ? form.miniappTemplateCode
        : null,
    jumpUrl: form.jumpUrl.trim() || null,
    variables,
    recipient: {
      kind: form.recipient.kind,
      ids: form.recipient.kind === 'users' ? [] : [...form.recipient.ids],
      includeChildren: form.recipient.kind === 'org' ? form.recipient.includeChildren : false,
      targets:
        form.recipient.kind === 'users'
          ? [{ userType: 'platform', ids: [...form.recipient.targets.platform] }].filter(
              (target) => target.ids.length > 0
            )
          : []
    },
    expiresAt: form.expiresAt ? form.expiresAt.toISOString() : null
  }
  sending.value = true
  try {
    const published = await publishAnnouncement(payload)
    result.value = published
    resultVisible.value = true
    if (published.deliveryCount > 0) {
      ElMessage.success(t('message.announcementSuccessWithDelivery', { count: published.recipientCount, deliveries: published.deliveryCount }))
    } else {
      ElMessage.info(t('message.inAppOnly', { count: published.recipientCount }))
    }
    form.templateId = ''
    form.title = ''
    form.content = ''
    form.variablesText = '{}'
    form.miniappTemplateCode = ''
  } finally {
    sending.value = false
  }
}

async function revokeResult() {
  if (!result.value) return
  revoking.value = true
  try {
    await revokeMessage(result.value.messageId)
    ElMessage.success(t('message.revokeSuccess'))
    resultVisible.value = false
  } finally {
    revoking.value = false
  }
}
</script>

<style scoped>
.card-header { font-weight: 600; }
.announcement-form { max-width: 900px; }
.announcement-form .el-alert { margin-bottom: 18px; }
.recipient-help { margin: 4px 0 18px 130px; }
.channel-hint { margin: -8px 0 18px 130px; }
.target-groups { display: flex; flex-direction: column; gap: 12px; width: 100%; }
.target-group-title { font-size: 13px; color: var(--el-text-color-secondary); margin-bottom: 4px; }
</style>
