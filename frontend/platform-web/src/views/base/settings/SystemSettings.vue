<template>
  <SettingsPanel
    :list-settings="getSystemSettings"
    :save-setting="saveSetting"
    :test-storage="testStorage"
    :test-channel="testMessageChannel"
  />
</template>

<script setup lang="ts">
import SettingsPanel from '@shared/components/SettingsPanel.vue'
import { getSystemSettings, saveSystemSetting, testStorage, testMessageChannel } from '../../../api'

function saveSetting(category: string, config: Record<string, unknown>) {
  return saveSystemSetting(category, config)
}
</script>