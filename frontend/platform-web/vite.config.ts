import { fileURLToPath } from 'node:url';

import { defineConfig } from 'vite';

import { createAppShellConfig } from '../shared/src/internal/app-shell/vite-config.ts';

export default defineConfig(({ command }) =>
  createAppShellConfig({
    appDir: fileURLToPath(new URL('.', import.meta.url)),
    command,
    port: 6011,
    title: 'AxBoot 管理后台',
    // 线上挂在站点 /admin 目录下（可按部署需要调整）；开发时仍在根路径，避免本地输入 /admin/ 才能进页面。
    base: command === 'build' ? '/admin/' : '/',
  }),
);
