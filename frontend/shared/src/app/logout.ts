import { LOGIN_PATH } from '@vben/constants';
import { resetAllStores } from '@vben/stores';
import { resetStaticRoutes } from '@vben/utils';

import { application } from './context';
import { router } from './router';
import { routes } from './router/routes';

/**
 * 退出登录：清本端登录态 → 重置 Vben store 与静态路由 → 回登录页（携带回跳地址）。
 * 原先挂在 admin 的 pinia auth store 上，登录/用户信息已由 application 直接提供，store 只剩这一个职责。
 */
async function logout(): Promise<void> {
  application.clearAuth();
  resetAllStores();
  resetStaticRoutes(router, routes);
  const currentRoute = router.currentRoute.value;
  await router.replace({
    path: LOGIN_PATH,
    query:
      currentRoute.path === LOGIN_PATH
        ? {}
        : { redirect: encodeURIComponent(currentRoute.fullPath) },
  });
}

export { logout };
