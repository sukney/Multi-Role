import type { App, Component } from 'vue';

import {
  ElAlert,
  ElAvatar,
  ElBadge,
  ElButton,
  ElCard,
  ElCheckbox,
  ElCheckboxButton,
  ElCheckboxGroup,
  ElCol,
  ElCollapse,
  ElCollapseItem,
  ElConfigProvider,
  ElDatePicker,
  ElDescriptions,
  ElDescriptionsItem,
  ElDialog,
  ElDivider,
  ElDrawer,
  ElDropdown,
  ElDropdownItem,
  ElDropdownMenu,
  ElEmpty,
  ElForm,
  ElFormItem,
  ElIcon,
  ElImage,
  ElInput,
  ElInputNumber,
  ElLoading,
  ElMenu,
  ElMenuItem,
  ElOption,
  ElPagination,
  ElPopover,
  ElProgress,
  ElRadio,
  ElRadioButton,
  ElRadioGroup,
  ElRow,
  ElSelect,
  ElSlider,
  ElSwitch,
  ElTabPane,
  ElTable,
  ElTableColumn,
  ElTabs,
  ElTag,
  ElTimePicker,
  ElTooltip,
  ElTree,
  ElTreeSelect,
  ElUpload,
} from 'element-plus';
import {
  Avatar,
  Bell,
  Coin,
  Collection,
  Document,
  DocumentChecked,
  Files,
  Grid,
  List,
  Lock,
  Menu,
  Message,
  Monitor,
  Odometer,
  OfficeBuilding,
  Operation,
  Position,
  Setting,
  Shop,
  Tickets,
  Timer,
  Unlock,
  User,
  UserFilled,
  Warning,
  WarningFilled,
} from '@element-plus/icons-vue';

/**
 * 业务模板里实际用到的 Element Plus 组件（45 个 el-* 标签 + 适配器里用到的 ElImage）。
 * 原先用 app.use(ElementPlus) 全量注册，会把 80+ 个组件全部打进首屏 chunk；
 * 这份清单按实际用量维护，新增组件时记得往这里加。
 */
const COMPONENTS = [
  ElAlert,
  ElAvatar,
  ElBadge,
  ElButton,
  ElCard,
  ElCheckbox,
  ElCheckboxButton,
  ElCheckboxGroup,
  ElCol,
  ElCollapse,
  ElCollapseItem,
  ElConfigProvider,
  ElDatePicker,
  ElDescriptions,
  ElDescriptionsItem,
  ElDialog,
  ElDivider,
  ElDrawer,
  ElDropdown,
  ElDropdownItem,
  ElDropdownMenu,
  ElEmpty,
  ElForm,
  ElFormItem,
  ElIcon,
  ElImage,
  ElInput,
  ElInputNumber,
  ElMenu,
  ElMenuItem,
  ElOption,
  ElPagination,
  ElPopover,
  ElProgress,
  ElRadio,
  ElRadioButton,
  ElRadioGroup,
  ElRow,
  ElSelect,
  ElSlider,
  ElSwitch,
  ElTabPane,
  ElTable,
  ElTableColumn,
  ElTabs,
  ElTag,
  ElTimePicker,
  ElTooltip,
  ElTree,
  ElTreeSelect,
  ElUpload,
];

/**
 * 图标白名单：模板里全部图标都是显式 import，只有「按名字解析」的场景需要全局注册 ——
 * 菜单管理表格的 row.icon、仪表盘的 icon 字段、登录页 logoIcon，以及 application.ts 里
 * iconByBackendName 认识的菜单图标名。后端菜单新增未知图标名时会退化不显示，但侧边栏
 * 走 lucide 映射不受影响。
 */
const ICONS: Record<string, Component> = {
  Avatar,
  Bell,
  Coin,
  Collection,
  Document,
  DocumentChecked,
  Files,
  Grid,
  List,
  Lock,
  Menu,
  Message,
  Monitor,
  Odometer,
  OfficeBuilding,
  Operation,
  Position,
  Setting,
  Shop,
  Tickets,
  Timer,
  Unlock,
  User,
  UserFilled,
  Warning,
  WarningFilled,
};

/**
 * 安装 Element Plus：组件按需注册 + v-loading 指令 + 图标白名单。
 * 组件样式由 vite 配置里的 unplugin-element-plus 在 import 处自动注入，
 * 因此不要再引 element-plus/dist/index.css（那是 355KB 的全量样式）。
 */
function installElementPlus(app: App): void {
  for (const component of COMPONENTS) {
    const name = (component as { name?: string }).name;
    if (name) {
      app.component(name, component);
    }
  }

  // app.use(ElementPlus) 才会注册 v-loading，这里单独补上
  app.directive('loading', ElLoading.directive);

  for (const [name, component] of Object.entries<Component>(ICONS)) {
    app.component(name, component);
  }
}

export { installElementPlus };
