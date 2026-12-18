// 平台端单应用的「应用装配」逻辑。
// 应用只需提供自己的 session（localStorage 前缀）、API 绑定、页面目录与 pageByPath，
// 菜单转路由、访问态缓存、页面 glob 归一化都集中在这里维护。
import type {
  ComponentRecordType,
  RouteRecordStringComponent,
} from '@vben/types';

import { messages } from '../i18n';
import { setOperations as setSharedOperations } from '../utils/access';

export interface ApplicationUser {
  id: string;
  username: string;
  enabled: boolean;
  name?: null | string;
  email?: null | string;
  avatar?: null | string;
  homePath?: null | string;
  role_names?: string[];
  roles?: string[];
  [key: string]: any;
}

export interface ApplicationMenu {
  id: string;
  parent_id?: null | string;
  code: string;
  name: string;
  menu_type?: string;
  path?: null | string;
  icon?: null | string;
  sort?: number;
  children?: ApplicationMenu[];
}

export interface ApplicationAccess {
  user: ApplicationUser;
  menus: ApplicationMenu[];
  permissions: string[];
}

export interface OwnProfilePayload {
  avatar?: null | string;
  email?: null | string;
  name?: null | string;
  phone?: null | string;
}

/** 平台端登录态持久化（localStorage 前缀与少量副作用由应用实现）。 */
export interface ApplicationSession {
  clearAuth(): void;
  getMenus(): ApplicationMenu[];
  getOperations(): string[];
  getToken(): string | null;
  getUser(): ApplicationUser | null;
  setMenus(menus: ApplicationMenu[]): void;
  setOperations(list: string[]): void;
  setToken(token: string): void;
  setUser(user: ApplicationUser | null): void;
}

export interface ApplicationLoginPayload {
  account: string;
  password: string;
}

export interface CreateApplicationOptions {
  changeOwnPassword: (data: {
    new_password: string;
    old_password: string;
  }) => Promise<unknown>;
  /** 拉取当前用户最新资料 */
  getOwnProfile: () => Promise<ApplicationUser>;
  /** 拉取 /my-access：用户 + 菜单树 + 按钮权限码 */
  loadAccess: () => Promise<ApplicationAccess>;
  login: (data: ApplicationLoginPayload) => Promise<{ token: string }>;
  /** Login.vue 的 glob 结果 */
  loginPages: Record<string, () => Promise<unknown>>;
  /** Login.vue 在 loginPages 中的 key */
  loginPath: string;
  name: string;
  namespace: string;
  pageByPath: Record<string, string>;
  /** views 目录的 glob 结果 */
  pages: Record<string, () => Promise<unknown>>;
  session: ApplicationSession;
  updateOwnProfile: (data: OwnProfilePayload) => Promise<ApplicationUser>;
}

const menuTranslationCodes = new Set([
  ...Object.keys(messages['zh-CN'].menus),
  ...Object.keys(messages.en.menus),
]);

const iconByBackendName: Record<string, string> = {
  Odometer: 'lucide:gauge',
  OfficeBuilding: 'lucide:building-2',
  Files: 'lucide:files',
  UserFilled: 'lucide:users',
  User: 'lucide:user',
  Avatar: 'lucide:shield-check',
  Menu: 'lucide:menu',
  Document: 'lucide:file-text',
  Setting: 'lucide:settings',
  Timer: 'lucide:timer',
  Coin: 'lucide:database',
  Message: 'lucide:message-square',
  Bell: 'lucide:bell',
  Tickets: 'lucide:receipt-text',
  Collection: 'lucide:book-open',
  DocumentChecked: 'lucide:file-check-2',
  Lock: 'lucide:lock-keyhole',
  List: 'lucide:list',
  Warning: 'lucide:triangle-alert',
  WarningFilled: 'lucide:triangle-alert',
  Unlock: 'lucide:log-in',
  Operation: 'lucide:clipboard-list',
  Position: 'lucide:send',
  Shop: 'lucide:store',
};

function menuIcon(icon?: null | string): string | undefined {
  if (!icon) {
    return undefined;
  }
  if (icon.startsWith('lucide:')) {
    return icon;
  }
  return iconByBackendName[icon] || 'lucide:circle';
}

function firstLeafPath(items: ApplicationMenu[]): string {
  const sortedItems = [...items].sort((a, b) => (a.sort ?? 0) - (b.sort ?? 0));
  for (const item of sortedItems) {
    if (item.children?.length) {
      const childPath = firstLeafPath(item.children);
      if (childPath) {
        return childPath;
      }
    } else if (item.path) {
      return item.path;
    }
  }
  return '/dashboard';
}

function buildMenuItems(items: ApplicationMenu[]): ApplicationMenu[] {
  return items.flatMap((item) =>
    item.menu_type === 'button'
      ? []
      : [item, ...buildMenuItems(item.children ?? [])],
  );
}

function buildMenuTree(items: ApplicationMenu[]): ApplicationMenu[] {
  const visibleItems = items.flatMap((item) =>
    item.menu_type === 'button'
      ? []
      : [item, ...buildMenuItems(item.children ?? [])],
  );
  const nodes: ApplicationMenu[] = visibleItems.map((item) => ({
    ...item,
    children: [],
  }));
  const byId = new Map(nodes.map((item) => [item.id, item]));
  const roots: ApplicationMenu[] = [];

  for (const node of nodes) {
    const parent = node.parent_id ? byId.get(node.parent_id) : undefined;
    if (parent) {
      parent.children!.push(node);
    } else {
      roots.push(node);
    }
  }

  return roots
    .filter((item) => item.menu_type !== 'dir' || item.children?.length)
    .sort((a, b) => (a.sort ?? 0) - (b.sort ?? 0));
}

export function toBasicUser(user: ApplicationUser) {
  return {
    avatar: user.avatar || '',
    homePath: user.homePath || '/dashboard',
    realName: user.name || user.username,
    roles: user.roles || user.role_names || [],
    userId: user.id,
    username: user.username,
  };
}

/** 把 `./views/base/Dashboard.vue` 归一化成路由表使用的 `/base/Dashboard`。 */
export function normalizePageMap(
  pages: Record<string, () => Promise<unknown>>,
): ComponentRecordType {
  return Object.fromEntries(
    Object.entries(pages).map(([path, component]) => {
      const viewPath = path.replace(/^.*\/views\//, '/');
      return [
        viewPath.endsWith('.vue') ? viewPath : `${viewPath}.vue`,
        component as () => Promise<never>,
      ];
    }),
  );
}

export function createApplication({
  changeOwnPassword,
  getOwnProfile: getOwnProfileRequest,
  loadAccess,
  login,
  loginPages,
  loginPath,
  name,
  namespace,
  pageByPath,
  pages,
  session,
  updateOwnProfile: updateOwnProfileRequest,
}: CreateApplicationOptions) {
  const pageComponents: ComponentRecordType = normalizePageMap(pages);

  function menuToRoutes(
    items: ApplicationMenu[],
  ): RouteRecordStringComponent[] {
    return buildMenuTree(items)
      .map((item) => {
        const children = menuToRoutes(item.children ?? []).sort(
          (a, b) => (a.meta?.order ?? 0) - (b.meta?.order ?? 0),
        );
        const path = item.path || `/${item.code}`;
        const component = children.length
          ? 'BasicLayout'
          : pageByPath[path] || '/_core/fallback/not-found';
        return {
          component,
          name: item.code,
          path,
          redirect: children.length ? firstLeafPath(item.children ?? []) : undefined,
          meta: {
            hideInMenu: false,
            icon: menuIcon(item.icon),
            keepAlive: true,
            order: item.sort,
            title: menuTranslationCodes.has(item.code)
              ? `menus.${item.code}`
              : item.name,
          },
          children,
        };
      });
  }

  function persistAccess(access: ApplicationAccess): void {
    session.setUser(access.user);
    session.setMenus(access.menus);
    session.setOperations(access.permissions);
    setSharedOperations(access.permissions);
  }

  async function fetchAccess(): Promise<ApplicationAccess> {
    const cachedUser = session.getUser();
    const cachedMenus = session.getMenus();
    if (cachedUser && cachedMenus.length) {
      return {
        user: cachedUser,
        menus: cachedMenus,
        permissions: session.getOperations(),
      };
    }
    const access = await loadAccess();
    persistAccess(access);
    return access;
  }

  async function getOwnProfile(): Promise<ApplicationUser> {
    const user = await getOwnProfileRequest();
    session.setUser(user);
    return user;
  }

  async function updateOwnProfile(data: OwnProfilePayload): Promise<ApplicationUser> {
    const user = await updateOwnProfileRequest(data);
    session.setUser(user);
    return user;
  }

  function loginComponent() {
    const component = loginPages[loginPath];
    if (!component) {
      throw new Error(`Login page not found: ${loginPath}`);
    }
    return component();
  }

  return {
    changeOwnPassword,
    clearAuth: () => session.clearAuth(),
    fetchAccess,
    getOperations: () => session.getOperations(),
    getOwnProfile,
    getToken: () => session.getToken(),
    getUser: () => session.getUser(),
    login,
    loginComponent,
    menuToRoutes,
    name,
    namespace,
    pageComponents,
    persistAccess,
    setToken: (token: string) => session.setToken(token),
    updateOwnProfile,
  };
}

export type Application = ReturnType<typeof createApplication>;
