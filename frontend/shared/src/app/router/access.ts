import type {
  ComponentRecordType,
  GenerateMenuAndRoutesOptions,
} from '@vben/types';

import { generateAccessible } from '@vben/access';

import { application } from '../context';
import { BasicLayout, IFrameView } from '../layouts';

const forbiddenComponent = () =>
  import('../views/_core/fallback/forbidden.vue');

async function generateAccess(options: GenerateMenuAndRoutesOptions) {
  const pageMap: ComponentRecordType = {
    ...import.meta.glob('../views/**/*.vue'),
    ...application.pageComponents,
  };

  return await generateAccessible('backend', {
    ...options,
    fetchMenuListAsync: async () => {
      const access = await application.fetchAccess();
      return application.menuToRoutes(access.menus);
    },
    forbiddenComponent,
    layoutMap: {
      BasicLayout,
      IFrameView,
    },
    pageMap,
  });
}

export { generateAccess };
