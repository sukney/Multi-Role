import { initPreferences } from '@vben/preferences';
import { unmountGlobalLoading } from '@vben/utils';

import { setApplication, setNotificationComponent } from '@shared/app/context';
import { createPreferencesOverrides } from '@shared/app/preferences';

import { application } from './app';
import MessageBell from './components/MessageBell.vue';

/**
 * 平台端入口：注入应用装配结果 → 初始化偏好 → 动态加载 shared 里的应用壳。
 * 壳（router / layouts / 适配器 / i18n）只在 shared 维护一份。
 */
async function initApplication() {
  const env = import.meta.env.PROD ? 'prod' : 'dev';
  const appVersion = import.meta.env.VITE_APP_VERSION;
  const namespace = `${application.namespace}-${appVersion}-${env}`;

  setApplication(application);
  // 顶栏消息中心铃铛：未读角标 + WS 实时刷新（菜单仍由后端下发）。
  setNotificationComponent(MessageBell);

  // app偏好设置初始化
  await initPreferences({
    namespace,
    overrides: createPreferencesOverrides(application.name),
  });

  // 启动应用并挂载
  const { bootstrap } = await import('@shared/app/bootstrap');
  await bootstrap(namespace, () => import('./styles/global.css'));

  // 移除并销毁loading
  unmountGlobalLoading();
}

void initApplication();