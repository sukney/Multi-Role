<template>
  <div class="fge" :class="depth > 0 ? 'fge-child' : 'fge-root'">
    <!-- 本层：逻辑选择 + 删除分组（子分组才显示） -->
    <div class="fge-head">
      <el-radio-group v-model="node.logic" size="small">
        <el-radio-button value="And">{{ t('table.and') }}</el-radio-button>
        <el-radio-button value="Or">{{ t('table.or') }}</el-radio-button>
      </el-radio-group>
      <el-button
        v-if="depth > 0"
        link
        type="danger"
        :icon="Delete"
        class="fge-remove"
        @click="$emit('remove')"
      >
        {{ t('filter.deleteGroup') }}
      </el-button>
    </div>

    <!-- 本层叶子条件 -->
    <div v-for="(item, idx) in node.filters" :key="'f-' + idx" class="fge-row">
      <FilterRow
        :item="item"
        :columns="columns"
        :rows="rows"
        show-remove
        @remove="node.filters.splice(idx, 1)"
      />
    </div>

    <div class="fge-actions">
      <el-button link type="primary" :icon="Plus" @click="node.filters.push(newLeaf())">
        {{ t('filter.addCondition') }}
      </el-button>
      <el-button link type="primary" :icon="FolderAdd" @click="node.groups.push(newGroup())">
        {{ t('filter.addGroup') }}
      </el-button>
    </div>

    <!-- 子分组（递归） -->
    <div v-for="(child, idx) in node.groups" :key="'g-' + idx" class="fge-group">
      <FilterGroupEditor
        :node="child"
        :columns="columns"
        :rows="rows"
        :depth="depth + 1"
        @remove="node.groups.splice(idx, 1)"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import FilterRow from './FilterRow.vue'
import { Delete, FolderAdd, Plus } from '@element-plus/icons-vue'
import { newGroup, newLeaf, type FilterNode } from '../utils/dynamic-filter'
import { t } from '../i18n'

defineProps<{
  node: FilterNode
  columns: any[]
  rows: any[]
  depth: number
}>()

defineEmits<{ remove: [] }>()
</script>

<style scoped>
.fge-root {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.fge-child {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid var(--el-border-color-lighter);
  border-left: 3px solid var(--el-color-primary-light-5);
  border-radius: 6px;
  background: var(--el-fill-color-lighter);
}

.fge-head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.fge-remove {
  margin-left: auto;
}

.fge-row {
  display: flex;
}

.fge-actions {
  display: flex;
  gap: 12px;
}

.fge-group {
  margin-top: 2px;
}
</style>
