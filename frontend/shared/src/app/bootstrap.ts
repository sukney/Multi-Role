import { createApp, watchEffect } from 'vue';

import { registerAccessDirective } from '@vben/access';
import { registerLoadingDirective } from '@vben/common-ui';
import { preferences } from '@vben/preferences';
import { initStores } from '@vben/stores';
// 组件样式由 unplugin-element-plus 按 import 自动注入，这里不再引全量 index.css（355KB）
import '@vben/styles';
import '@vben/styles/ele';
import '../styles/theme.css';

import { useTitle } from '@vueuse/core';

import { permission } from '../directives/permission';
import { setOperations } from '../utils/access';
import App from './app.vue';
import { initComponentAdapter } from './adapter/component';
import { initSetupVbenForm } from './adapter/form';
import { toBasicUser } from './application';
import { useApplication } from './context';
import { installElementPlus } from './element';
import { $t, setupI18n } from './locales';
import { router } from './router';

/**
 * 启动应用壳。
 * @param namespace pinia / 偏好缓存的隔离前缀（由 main.ts 计算）
 * @param loadStyles 平台端全局样式（styles/global.css）
 */
async function bootstrap(
  namespace: string,
  loadStyles: () => Promise<unknown>,
) {
  const application = useApplication();

  // 初始化组件适配器
  await initComponentAdapter();

  // 初始化表单组件
  await initSetupVbenForm();

  await loadStyles();

  // // 设置弹窗的默认配置
  // setDefaultModalProps({
  //   fullscreenButton: true,
  // });
  // // 设置抽屉的默认配置
  // setDefaultDrawerProps({
  //   zIndex: 2000,
  // });
  const app = createApp(App);

  // 业务页面沿用 Element Plus 全局组件标签：按需注册组件、v-loading 与图标白名单。
  installElementPlus(app);
  app.directive('permission', permission);
  setOperations(application.getOperations());

  // Element Plus 的 v-loading 已由 installElementPlus 注册，Vben 仅补充 spinning。
  registerLoadingDirective(app, {
    loading: false, // Vben提供的v-loading指令和Element Plus提供的v-loading指令二选一即可，此处false表示不注册Vben提供的v-loading指令
    spinning: 'spinning',
  });

  // 国际化 i18n 配置
  await setupI18n(app);

  // 配置 pinia-tore
  await initStores(app, { namespace });

  // 兼容既有登录态：admin 的权限 Store 与业务 API 使用同一份 token。
  const { useAccessStore, useUserStore } = await import('@vben/stores');
  const accessStore = useAccessStore();
  const userStore = useUserStore();
  const token = application.getToken();
  const user = application.getUser();
  if (token) {
    accessStore.setAccessToken(token);
  }
  if (user) {
    userStore.setUserInfo(toBasicUser(user));
  }
  if (token) {
    accessStore.setAccessCodes(application.getOperations());
  }

  // 安装权限指令
  registerAccessDirective(app);

  // 初始化 tippy
  const { initTippy } = await import('@vben/common-ui/es/tippy');
  initTippy(app);

  // 配置路由及路由守卫
  app.use(router);

  // 配置Motion插件
  const { MotionPlugin } = await import('@vben/plugins/motion');
  app.use(MotionPlugin);

  // 动态更新标题
  watchEffect(() => {
    if (preferences.app.dynamicTitle) {
      const routeTitle = router.currentRoute.value.meta?.title;
      const pageTitle =
        (routeTitle ? `${$t(routeTitle)} - ` : '') + preferences.app.name;
      useTitle(pageTitle);
    }
  });

  app.mount('#app');
}

export { bootstrap };
