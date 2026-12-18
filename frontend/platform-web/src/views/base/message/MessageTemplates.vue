<template>
  <el-card shadow="never" class="page-card">
    <template #header>
      <div class="card-header">
        <span>{{ t('menus.platform_message_templates') }}</span>
        <el-button v-permission="'message:template'" type="primary" :icon="Plus" @click="openCreate">
          {{ t('message.createTemplate') }}
        </el-button>
      </div>
    </template>

    <DataTable
      ref="tableRef"
      :columns="columns"
      :fetch="fetchTemplates"
      storage-key="platform.message-templates"
      :title="t('menus.platform_message_templates')"
      :pageable="false"
      io-base="/message-templates"
      importable
    >
      <template #cell-category="{ row }: any">{{ row.category || '-' }}</template>
      <template #cell-defaultChannels="{ row }: any">
        <el-tag v-for="channel in row.defaultChannels || []" :key="channel" size="small" class="channel-tag">
          {{ channelLabel(channel) }}
        </el-tag>
        <span v-if="!(row.defaultChannels || []).length">-</span>
      </template>
      <template #cell-enabled="{ row }: any">
        <el-tag :type="row.enabled ? 'success' : 'info'" effect="light">
          {{ row.enabled ? t('common.enabled') : t('common.disabled') }}
        </el-tag>
      </template>
      <template #cell-updatedAt="{ row }: any">{{ fmtTime(row.updatedAt) }}</template>
      <template #actions="{ row }: any">
        <el-button v-permission="'message:template'" link type="primary" @click="openEdit(row)">{{ t('common.edit') }}</el-button>
        <el-button v-permission="'message:template'" link type="danger" @click="remove(row)">{{ t('common.delete') }}</el-button>
      </template>
    </DataTable>

    <el-dialog v-model="dialogVisible" :title="editingId ? t('message.editTemplate') : t('message.createTemplate')" width="680px" destroy-on-close @closed="onDialogClosed">
      <el-alert :title="t('message.templateHint', { example: '{name}' })" type="info" :closable="false" show-icon class="hint" />
      <el-form ref="formRef" :model="form" :rules="rules" label-width="120px">
        <el-form-item :label="t('message.templateCode')" prop="code">
          <el-input v-model="form.code" :disabled="!!editingId" maxlength="100" />
        </el-form-item>
        <el-form-item :label="t('message.templateName')" prop="name">
          <el-input v-model="form.name" maxlength="100" />
        </el-form-item>
        <el-form-item :label="t('message.category')" prop="category">
          <el-input v-model="form.category" maxlength="50" placeholder="system" />
        </el-form-item>
        <el-form-item :label="t('message.titleTemplate')" prop="titleTemplate">
          <el-input v-model="form.titleTemplate" maxlength="200" />
        </el-form-item>
        <el-form-item :label="t('message.contentTemplate')" prop="contentTemplate">
          <el-input v-model="form.contentTemplate" type="textarea" :rows="8" maxlength="100000" />
        </el-form-item>
        <el-form-item :label="t('message.defaultChannels')">
          <el-checkbox-group v-model="form.defaultChannels">
            <el-checkbox value="wecom">{{ t('settings.wecom') }}</el-checkbox>
            <el-checkbox value="dingtalk">{{ t('settings.dingtalk') }}</el-checkbox>
            <el-checkbox value="sms">{{ t('settings.sms') }}</el-checkbox>
            <el-checkbox value="miniapp">{{ t('message.channelMiniapp') }}</el-checkbox>
          </el-checkbox-group>
        </el-form-item>
        <el-form-item :label="t('message.enabled')">
          <el-switch v-model="form.enabled" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialogVisible = false">{{ t('common.cancel') }}</el-button>
        <el-button type="primary" :loading="saving" @click="save">{{ t('common.save') }}</el-button>
      </template>
    </el-dialog>
  </el-card>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus } from '@element-plus/icons-vue'
import type { FormInstance, FormRules } from 'element-plus'
import DataTable from '@shared/components/DataTable.vue'
import type { TableColumn } from '@shared/types/table'
import { fmtTime } from '@shared/utils/format'
import { t } from '@shared/i18n'
import {
  createMessageTemplate,
  deleteMessageTemplate,
  getMessageTemplates,
  updateMessageTemplate,
  type MessageTemplate,
  type TemplateRequest
} from '../../../api/modules/base/message'

const tableRef = ref<any>()
const formRef = ref<FormInstance>()
const dialogVisible = ref(false)
const saving = ref(false)
const editingId = ref<string | null>(null)

const form = reactive<TemplateRequest>({
  code: '',
  name: '',
  category: 'system',
  titleTemplate: '',
  contentTemplate: '',
  defaultChannels: [],
  enabled: true
})

const rules: FormRules = {
  code: [{ required: true, message: t('message.templateCodeRequired'), trigger: 'blur' }],
  name: [{ required: true, message: t('message.templateNameRequired'), trigger: 'blur' }],
  titleTemplate: [{ required: true, message: t('message.titleTemplateRequired'), trigger: 'blur' }],
  contentTemplate: [{ required: true, message: t('message.contentTemplateRequired'), trigger: 'blur' }]
}

const columns: TableColumn[] = [
  { prop: 'name', label: t('message.templateName'), minWidth: 160 },
  { prop: 'code', label: t('message.templateCode'), width: 180 },
  { prop: 'category', label: t('message.category'), width: 120, slot: 'category' },
  { prop: 'defaultChannels', label: t('message.defaultChannels'), width: 240, slot: 'defaultChannels', filterable: false },
  { prop: 'enabled', label: t('message.enabled'), width: 90, slot: 'enabled' },
  { prop: 'updatedAt', label: t('message.updatedAt'), width: 170, slot: 'updatedAt', filterable: false },
  { prop: 'actions', label: t('common.actions'), action: true, width: 130, fixed: 'right' }
]

const fetchTemplates = () => getMessageTemplates()

function channelLabel(channel: string) {
  return ({
    wecom: t('settings.wecom'),
    dingtalk: t('settings.dingtalk'),
    sms: t('settings.sms'),
    miniapp: t('message.channelMiniapp')
  } as Record<string, string>)[channel] || channel
}

function resetForm() {
  Object.assign(form, {
    code: '',
    name: '',
    category: 'system',
    titleTemplate: '',
    contentTemplate: '',
    defaultChannels: [],
    enabled: true
  })
}

/** 关闭弹窗即丢弃未保存的编辑，下次打开从行数据重建。 */
function onDialogClosed() {
  resetForm()
  editingId.value = null
  formRef.value?.clearValidate()
}

function openCreate() {
  editingId.value = null
  resetForm()
  dialogVisible.value = true
}

function openEdit(row: MessageTemplate) {
  editingId.value = row.id
  resetForm()
  Object.assign(form, {
    code: row.code,
    name: row.name,
    category: row.category,
    titleTemplate: row.titleTemplate,
    contentTemplate: row.contentTemplate,
    defaultChannels: [...(row.defaultChannels || [])],
    enabled: row.enabled
  })
  dialogVisible.value = true
}

async function save() {
  await formRef.value?.validate()
  saving.value = true
  try {
    if (editingId.value) {
      await updateMessageTemplate(editingId.value, { ...form })
    } else {
      await createMessageTemplate({ ...form })
    }
    ElMessage.success(t('common.saveSuccess'))
    dialogVisible.value = false
    tableRef.value?.reload()
  } finally {
    saving.value = false
  }
}

async function remove(row: MessageTemplate) {
  await ElMessageBox.confirm(t('message.deleteTemplateConfirm', { name: row.name }), t('common.confirm'), { type: 'warning' })
  await deleteMessageTemplate(row.id)
  ElMessage.success(t('common.deleteSuccess'))
  tableRef.value?.reload()
}
</script>

<style scoped>
.card-header { display: flex; align-items: center; justify-content: space-between; font-weight: 600; }
.hint { margin-bottom: 16px; }
.channel-tag { margin-right: 6px; }
</style>
