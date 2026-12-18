<template>
  <el-form label-width="150px" class="setting-form" :disabled="disabled">
    <el-form-item v-for="field in fields" :key="field.key" :label="t(field.label)">
      <el-switch
        v-if="field.type === 'switch'"
        :model-value="Boolean(modelValue[field.key])"
        @update:model-value="(value: any) => update(field.key, value)"
      />
      <el-input-number
        v-else-if="field.type === 'number'"
        :model-value="Number(modelValue[field.key] ?? field.default ?? 0)"
        :min="field.min"
        :max="field.max"
        :precision="field.precision"
        controls-position="right"
        style="width: 180px"
        @update:model-value="(value: any) => update(field.key, value)"
      />
      <el-select
        v-else-if="field.type === 'select'"
        :model-value="modelValue[field.key]"
        :placeholder="field.placeholder"
        style="width: 100%"
        @update:model-value="(value: any) => update(field.key, value)"
      >
        <el-option v-for="option in field.options || []" :key="option.value" :label="t(option.label)" :value="option.value" />
      </el-select>
      <el-input
        v-else
        :model-value="displayValue(field)"
        :type="field.type === 'password' ? 'password' : field.type === 'textarea' ? 'textarea' : 'text'"
        :rows="field.rows || (field.type === 'textarea' ? 4 : undefined)"
        :show-password="field.type === 'password'"
        :placeholder="placeholder(field)"
        @update:model-value="(value: any) => update(field.key, value)"
      />
      <p v-if="field.hint" class="setting-field-hint">{{ t(field.hint) }}</p>
    </el-form-item>
  </el-form>
</template>

<script setup lang="ts">
import type { SettingField } from '../types/settings'
import { isMaskedSecret } from '../settings'
import { t } from '../i18n'

const props = defineProps<{
  modelValue: Record<string, any>
  fields: SettingField[]
  disabled?: boolean
}>()

const emit = defineEmits<{
  (event: 'update:modelValue', value: Record<string, any>): void
}>()

function displayValue(field: SettingField) {
  const value = props.modelValue[field.key]
  if ((field.secret || field.type === 'password') && isMaskedSecret(value)) return ''
  if (value === null || value === undefined) return ''
  return typeof value === 'object' ? JSON.stringify(value) : String(value)
}

function placeholder(field: SettingField) {
  // 密钥字段已配置时优先提示“留空沿用”，未配置时再展示字段格式说明。
  if ((field.secret || field.type === 'password') && isMaskedSecret(props.modelValue[field.key]) && props.modelValue[field.key].configured) {
    return t('settings.secretConfigured')
  }
  if (field.placeholder) return t(field.placeholder)
  return undefined
}

function update(key: string, value: unknown) {
  emit('update:modelValue', { ...props.modelValue, [key]: value })
}
</script>

<style scoped>
.setting-form :deep(.el-input),
.setting-form :deep(.el-select) {
  max-width: 480px;
}
.setting-form :deep(.el-textarea) {
  max-width: 640px;
}
.setting-form :deep(.el-textarea__inner) {
  font-family: var(--el-font-family-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 12px;
  line-height: 1.6;
}
.setting-field-hint {
  margin: 2px 0 0;
  color: var(--el-text-color-secondary);
  font-size: 12px;
  line-height: 1.6;
}
</style>
