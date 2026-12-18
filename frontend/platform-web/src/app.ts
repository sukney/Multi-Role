// 平台端应用装配：只声明平台侧的登录态、API 绑定、页面目录与菜单路径映射。
// 共享逻辑见 shared/src/app/application.ts。
import { createApplication } from '@shared/app/application';

import { getMyAccess } from './api/modules/base/authorization';
import { changeOwnPassword, getMe, login, updateOwnProfile } from './api/modules/base/identity';
import * as session from './store/auth';

export const application = createApplication({
  changeOwnPassword,
  getOwnProfile: getMe,
  loadAccess: getMyAccess,
  login: (data) => login(data),
  loginPages: import.meta.glob('./views/**/Login.vue'),
  loginPath: './views/base/Login.vue',
  name: 'AxBoot 管理后台',
  namespace: 'axboot',
  pageByPath: {
    '/cache-test': '/base/cache/CacheTest',
    '/dashboard': '/base/Dashboard',
    '/dictionaries': '/base/dictionary/DictionaryList',
    '/error-logs': '/base/audit/ErrorLogList',
    '/files': '/base/file/FileManager',
    '/login-logs': '/base/audit/LoginLogList',
    '/menus': '/base/authorization/MenuList',
    '/message-announcements': '/base/message/MessageAnnouncements',
    '/message-deliveries': '/base/message/MessageDeliveries',
    '/message-templates': '/base/message/MessageTemplates',
    '/messages': '/base/message/MessageInbox',
    '/operation-logs': '/base/audit/OperationLogList',
    '/orgs': '/base/organization/OrgList',
    '/roles': '/base/authorization/RoleList',
    '/scheduled-tasks': '/base/scheduler/ScheduledTaskList',
    '/settings': '/base/settings/SystemSettings',
    '/translations': '/base/translation/TranslationList',
    '/users': '/base/identity/UserList',
  },
  pages: import.meta.glob('./views/**/*.vue'),
  session,
  updateOwnProfile,
});