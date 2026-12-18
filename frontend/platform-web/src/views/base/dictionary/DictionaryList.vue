<template>
  <DictionaryPanel
    :list-types="getDictionaryTypes"
    :list-items="getDictionaryItems"
    :create-type="createDictionaryType"
    :update-type="updateDictionaryType"
    :delete-type="deleteDictionaryType"
    :create-item="createDictionaryItem"
    :update-item="updateDictionaryItem"
    :delete-item="deleteDictionaryItem"
  />
</template>

<script setup lang="ts">
import DictionaryPanel from '@shared/components/DictionaryPanel.vue'
import {
  createDictionaryItem, createDictionaryType, deleteDictionaryItem, deleteDictionaryType,
  getDictionaryItems, getDictionaryTypes, updateDictionaryItem, updateDictionaryType
} from '../../../api'
</script>
