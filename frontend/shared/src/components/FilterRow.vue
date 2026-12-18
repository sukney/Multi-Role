<template>
  <div class="filter-row" :class="{ 'filter-row--compact': compact }">
    <el-select
      :model-value="item.field"
      :placeholder="t('filter.field')"
      :teleported="dropTeleported"
      :style="{ width: W(160, 120) }"
      @change="onFieldChange"
    >
      <el-option v-for="col in filterFields" :key="col.prop" :label="translateTableText(col.label)" :value="col.prop" />
    </el-select>

    <el-select
      :model-value="item.operator"
      :teleported="dropTeleported"
      :style="{ width: W(150, 110) }"
      @change="onOperatorChange"
    >
      <el-option v-for="op in operatorOptions" :key="op.value" :label="op.label" :value="op.value" />
    </el-select>

    <!-- 日期范围：value = [start, end] -->
    <el-date-picker
      v-if="isDateRangeOp(item.operator)"
      v-model="item.value"
      type="daterange"
      value-format="YYYY-MM-DD"
      :range-separator="t('table.and')"
      :start-placeholder="t('filter.startDate')"
      :end-placeholder="t('filter.endDate')"
      :teleported="dropTeleported"
      :style="{ width: W(260, 210) }"
      @change="emit('change')"
    />
    <!-- 数值范围：value = [min, max] -->
    <template v-else-if="isRangeOp(item.operator) && fieldKind !== 'id'">
      <el-input-number v-model="item.value[0]" :controls="false" :placeholder="t('filter.min')" :style="{ width: W(110, 90) }" @change="emit('change')" />
      <span class="filter-sep">~</span>
      <el-input-number v-model="item.value[1]" :controls="false" :placeholder="t('filter.max')" :style="{ width: W(110, 90) }" @change="emit('change')" />
    </template>
    <!-- ID 范围：保留完整字符串，不经过 el-input-number -->
    <template v-else-if="isRangeOp(item.operator)">
      <el-input v-model="item.value[0]" :placeholder="t('filter.min')" :style="{ width: W(190, 130) }" @change="emit('change')" />
      <span class="filter-sep">~</span>
      <el-input v-model="item.value[1]" :placeholder="t('filter.max')" :style="{ width: W(190, 130) }" @change="emit('change')" />
    </template>
    <!-- 属于 / 不属于：枚举字段用多选，其余逗号分隔 -->
    <el-select
      v-else-if="isListOp(item.operator) && enumOptions"
      v-model="item.value"
      multiple
      collapse-tags
      collapse-tags-tooltip
      clearable
      :placeholder="t('filter.multiSelect')"
      :teleported="dropTeleported"
      :style="{ width: W(220, 170) }"
      @change="emit('change')"
    >
      <el-option v-for="opt in enumOptions" :key="opt.value" :label="translateTableText(opt.label)" :value="opt.value" />
    </el-select>
    <el-input
      v-else-if="isListOp(item.operator)"
      v-model="item.value"
      :placeholder="t('filter.commaSeparated')"
      clearable
      :style="{ width: W(200, 150) }"
      @change="emit('change')"
      @keyup.enter="emit('change')"
    />
    <!-- 布尔：是/否 -->
    <el-select
      v-else-if="fieldKind === 'bool'"
      v-model="item.value"
      :placeholder="t('filter.select')"
      :teleported="dropTeleported"
      :style="{ width: W(120, 100) }"
      @change="emit('change')"
    >
      <el-option :label="t('filter.yes')" :value="true" />
      <el-option :label="t('filter.no')" :value="false" />
    </el-select>
    <!-- 枚举下拉 -->
    <el-select
      v-else-if="enumOptions"
      v-model="item.value"
      clearable
      :placeholder="t('filter.select')"
      :teleported="dropTeleported"
      :style="{ width: W(190, 150) }"
      @change="emit('change')"
    >
      <el-option v-for="opt in enumOptions" :key="opt.value" :label="translateTableText(opt.label)" :value="opt.value" />
    </el-select>
    <!-- 日期（单值） -->
    <el-date-picker
      v-else-if="fieldKind === 'date'"
      v-model="item.value"
      type="datetime"
      value-format="YYYY-MM-DD HH:mm:ss"
      :placeholder="t('filter.selectDate')"
      :teleported="dropTeleported"
      :style="{ width: W(200, 160) }"
      @change="emit('change')"
    />
    <!-- 数值（单值） -->
    <el-input-number
      v-else-if="fieldKind === 'number'"
      v-model="item.value"
      :controls="false"
      :placeholder="t('filter.number')"
      :style="{ width: W(190, 130) }"
      @change="emit('change')"
    />
    <!-- 文本 -->
    <el-input
      v-else
      v-model="item.value"
      :placeholder="t('filter.value')"
      clearable
      :style="{ width: W(190, 150) }"
      @change="emit('change')"
      @keyup.enter="emit('change')"
    />

    <el-button v-if="showRemove" :icon="Delete" circle size="small" @click="emit('remove')" />
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { Delete } from '@element-plus/icons-vue'
import { t, translateTableText } from '../i18n'
import {
  defaultOperatorFor, emptyValueFor, filterColumn, isDateRangeOp,
  isListOp, isRangeOp, kindOf, operatorsFor
} from '../utils/dynamic-filter'
import type { FilterRowItem } from '../utils/dynamic-filter'

const props = defineProps<{
  item: FilterRowItem
  columns: any[]
  rows: any[]
  compact?: boolean
  showRemove?: boolean
}>()

const emit = defineEmits<{ change: []; remove: [] }>()

const W = (full: number, small: number) => `${props.compact ? small : full}px`

// 内联快捷条件（compact，位于工具栏）下拉照常 teleport 到 body，避免被工具栏裁剪；
// 过滤器 Popover 内（非 compact）关闭 teleport，使下拉渲染在 popover 内部，
// 否则点击选项会被 el-popover 判定为“点击外部”而整体关闭。
const dropTeleported = computed(() => !!props.compact)

const filterFields = computed(() =>
  props.columns.filter((c) => !c.action && c.filterable !== false && c.visible)
)

const operatorOptions = computed(() =>
  operatorsFor(props.item, props.columns, props.rows).map((option) => ({
    ...option,
    label: t(`filter.${option.value}`)
  }))
)

const fieldKind = computed(() => kindOf(props.item.field, props.columns, props.rows))

const enumOptions = computed(() => filterColumn(props.item.field, props.columns)?.filterOptions)

const onFieldChange = (val: string) => {
  props.item.field = val
  const col = filterColumn(val, props.columns)
  props.item.operator = defaultOperatorFor(col, props.rows)
  props.item.value = emptyValueFor(props.item.operator)
  emit('change')
}

const onOperatorChange = (val: string) => {
  props.item.operator = val
  const v = props.item.value
  if (isRangeOp(val) || isDateRangeOp(val)) {
    props.item.value = Array.isArray(v) ? [v[0] ?? null, v[1] ?? null] : [null, null]
  } else if (isListOp(val)) {
    props.item.value = Array.isArray(v) ? v.join(',') : (v ?? '')
  } else {
    props.item.value = Array.isArray(v) ? '' : (v ?? '')
  }
  emit('change')
}
</script>

<style scoped>
.filter-row {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
  flex-wrap: wrap;
}

.filter-row--compact {
  margin-bottom: 0;
  gap: 6px;
}

.filter-sep {
  color: #909399;
}
</style>
