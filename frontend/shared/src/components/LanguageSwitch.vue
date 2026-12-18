<template>
  <el-dropdown trigger="click" @command="changeLocale">
    <el-button link class="language-button" :class="{ 'is-compact': compact }">
      <el-icon><CollectionTag /></el-icon>
      <span v-if="!compact" class="language-label">{{ locale === 'en' ? 'English' : '简体中文' }}</span>
      <el-icon v-if="!compact" class="caret"><ArrowDown /></el-icon>
    </el-button>
    <template #dropdown>
      <el-dropdown-menu>
        <el-dropdown-item :disabled="locale === 'zh-CN'" command="zh-CN">简体中文</el-dropdown-item>
        <el-dropdown-item :disabled="locale === 'en'" command="en">English</el-dropdown-item>
      </el-dropdown-menu>
    </template>
  </el-dropdown>
</template>

<script setup lang="ts">
import { CollectionTag, ArrowDown } from '@element-plus/icons-vue'
import { i18n as vbenI18n } from '@vben/locales'
import { updatePreferences } from '@vben/preferences'
import { locale, setLocale, type AppLocale } from '../i18n'

withDefaults(defineProps<{
  compact?: boolean
}>(), {
  compact: false,
})

function changeLocale(value: AppLocale) {
  setLocale(value)
  const vbenLocale = value === 'en' ? 'en-US' : 'zh-CN'
  vbenI18n.global.locale.value = vbenLocale
  updatePreferences({ app: { locale: vbenLocale } })
}
</script>

<style scoped>
.language-button { height: 34px; }
.language-button.is-compact { justify-content: center; width: 32px; padding: 0; }
.caret { margin-left: 4px; color: var(--text-secondary); }
</style>
