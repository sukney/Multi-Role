// 壳模块（router / layouts / views）不能直接依赖具体应用：
// 平台端 main.ts 先 setApplication(application) 再动态加载壳，壳内统一通过 context 取。
import type { Component } from 'vue';

import type { Application } from './application';

let current: Application | undefined;
let notificationComponent: Component | undefined;

export function setApplication(value: Application): void {
  current = value;
}

export function useApplication(): Application {
  if (!current) {
    throw new Error(
      '[app-shell] application 尚未注入：请在平台端 main.ts 中先调用 setApplication() 再加载壳',
    );
  }
  return current;
}

/**
 * 壳内以 `application.xxx` 的方式访问注入的应用实例：
 * 属性在访问时才解析，避免模块求值阶段就依赖注入顺序。
 */
export const application: Application = new Proxy({} as Application, {
  get(_target, prop) {
    const value = (useApplication() as unknown as Record<PropertyKey, unknown>)[
      prop
    ];
    return typeof value === 'function' ? value.bind(useApplication()) : value;
  },
});

/** 顶栏通知入口这类可选组件，由平台端启动时注册。 */
export function setNotificationComponent(component?: Component): void {
  notificationComponent = component;
}

export function useNotificationComponent(): Component | undefined {
  return notificationComponent;
}
