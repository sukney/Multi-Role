import path from 'node:path';
import { fileURLToPath, URL } from 'node:url';

import vueI18nPlugin from '@intlify/unplugin-vue-i18n/vite';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import vueJsx from '@vitejs/plugin-vue-jsx';
import ElementPlus from 'unplugin-element-plus/vite';
import type { Plugin, UserConfig } from 'vite';
import { lazyImport, VxeResolver } from 'vite-plugin-lazy-import';

interface CssLayerRule {
  layerName: string;
  packageName: string;
}

const THIRD_PARTY_CSS_LAYER_RULES: CssLayerRule[] = [
  { layerName: 'lib', packageName: 'tippy.js' },
  { layerName: 'lib', packageName: 'vue-json-pretty' },
  { layerName: 'vxe', packageName: 'vxe-pc-ui' },
  { layerName: 'vxe', packageName: 'vxe-table' },
];

const LAYER_ORDER_STATEMENT =
  '@layer properties, theme, __vitepress_base, base, antd, el, td, vxe, lib, components, utilities;';
const LAYER_ORDER_ATTRIBUTE = 'data-vben-css-layer-order';
const NON_STYLE_QUERY_RE = /[?&](?:raw|url|worker|sharedworker)(?:[=&]|$)/;
const TAILWIND_REFERENCE_LINE = '@reference "@vben/tailwind-config/theme";\n';

function escapeRegExp(value: string): string {
  return value.replaceAll(/[.*+?^${}()|[\]\\]/g, String.raw`\$&`);
}

function getStyleFile(id: string): string | undefined {
  if (id.startsWith('\0') || NON_STYLE_QUERY_RE.test(id)) {
    return undefined;
  }
  return id.split('?', 1)[0]?.replaceAll('\\', '/');
}

function wrapInLayer(layerName: string, code: string): string {
  const css = code
    .replace(/^\uFEFF/, '')
    .replace(/^@charset[^;]*;\s*/, '');
  return `@layer ${layerName} {\n${css}\n}`;
}

function injectCssLayerOrder(html: string): string {
  if (html.includes(LAYER_ORDER_ATTRIBUTE)) {
    return html;
  }
  return html.replace(
    /(<head\b[^>]*>)/i,
    `$1\n<style ${LAYER_ORDER_ATTRIBUTE}>${LAYER_ORDER_STATEMENT}</style>`,
  );
}

function viteCssLayerPlugin(
  rules: CssLayerRule | CssLayerRule[],
): Plugin[] {
  const list = Array.isArray(rules) ? rules : [rules];
  const matchers = list.map(({ layerName, packageName }) => {
    const packagePath = `(?:^|/)node_modules/${escapeRegExp(packageName)}/`;
    return {
      layerName,
      cssRegex: new RegExp(`${packagePath}.+\\.css$`, 'i'),
      scssRegex: new RegExp(`${packagePath}.+\\.s[ac]ss$`, 'i'),
    };
  });

  return [
    {
      name: 'vite-plugin-css-layer',
      enforce: 'pre',
      transform(code, id) {
        const file = getStyleFile(id);
        const matched = file
          ? matchers.find((item) => item.cssRegex.test(file))
          : undefined;
        return matched
          ? { code: wrapInLayer(matched.layerName, code), map: null }
          : undefined;
      },
      generateBundle(_options, bundle) {
        for (const file of Object.values(bundle)) {
          if (file.type !== 'asset' || !file.fileName.endsWith('.css')) {
            continue;
          }
          const css = file.source.toString();
          const matched = matchers.some((item) =>
            css.includes(`@layer ${item.layerName}`),
          );
          if (!matched || css.trimStart().startsWith(LAYER_ORDER_STATEMENT)) {
            continue;
          }
          file.source = `${LAYER_ORDER_STATEMENT}\n${css}`;
        }
      },
    },
    {
      name: 'vite-plugin-css-layer-scss',
      transform(code, id) {
        const file = getStyleFile(id);
        const matched = file
          ? matchers.find((item) => item.scssRegex.test(file))
          : undefined;
        return matched
          ? { code: wrapInLayer(matched.layerName, code), map: null }
          : undefined;
      },
    },
    {
      name: 'vite-plugin-css-layer-order',
      enforce: 'post',
      transformIndexHtml: {
        order: 'post',
        handler: injectCssLayerOrder,
      },
    },
  ];
}

function viteTailwindReferencePlugin(): Plugin {
  return {
    name: 'vite:tailwind-reference',
    enforce: 'pre',
    transform(code, id) {
      if (
        !id.includes('.vue') ||
        !id.includes('type=style') ||
        code.includes('@reference') ||
        !code.includes('@apply')
      ) {
        return null;
      }
      return { code: TAILWIND_REFERENCE_LINE + code, map: null };
    },
  };
}

function viteDayjsPlugin(): Plugin {
  return {
    name: 'vite-dayjs-plugin',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      let target: string | undefined;
      if (source === 'dayjs') {
        target = 'dayjs/esm';
      } else {
        const plugin = source.match(/^dayjs\/plugin\/([^/]+?)(?:\.js)?$/);
        const locale = source.match(/^dayjs\/locale\/([^/]+?)(?:\.js)?$/);
        if (plugin) {
          target = `dayjs/esm/plugin/${plugin[1]}/index.js`;
        } else if (locale) {
          target = `dayjs/esm/locale/${locale[1]}.js`;
        }
      }
      return target
        ? await this.resolve(target, importer, {
            skipSelf: true,
            ...options,
          })
        : null;
    },
    config() {
      return { optimizeDeps: { exclude: ['dayjs'] } };
    },
  };
}

function viteVxeTableImportsPlugin(): Plugin {
  return lazyImport({
    resolvers: [
      VxeResolver({ libraryName: 'vxe-table' }),
      VxeResolver({ libraryName: 'vxe-pc-ui' }),
    ],
  });
}

/** 应用外壳的 Vite 配置入参：platform-web 传入自己的目录、端口与标题。 */
export interface AppShellConfigOptions {
  /** 应用目录绝对路径（含 index.html / src / dist） */
  appDir: string;
  command: 'build' | 'serve';
  /** 开发服务器端口由各应用自带，shared 不按 target 推导 */
  port: number;
  /** 页面标题由各应用自带，shared 不按 target 推导 */
  title: string;
  /**
   * 部署时的资源前缀，默认 `/`。
   * 应用挂在站点子目录下时必须传对应路径（如 platform-web 线上在 `/admin/`），
   * 否则 index.html 里的 js/css 绝对路径会打到站点根，导致 404。
   */
  base?: string;
}

/** shared/src 的绝对路径（本文件位于 shared/src/internal/app-shell/） */
const sharedSrc = fileURLToPath(new URL('../../', import.meta.url));
const normalizedSharedSrc = sharedSrc.replaceAll('\\', '/');
const sharedPackage = (path: string) => `${sharedSrc}/${path}`;
const sourcePackages = [
  ['@vben/access', 'packages/effects/access/src'],
  ['@vben/constants', 'packages/constants/src'],
  ['@vben/hooks', 'packages/effects/hooks/src'],
  ['@vben/icons', 'packages/icons/src'],
  ['@vben/layouts', 'packages/effects/layouts/src'],
  ['@vben/locales', 'packages/locales/src'],
  ['@vben/plugins', 'packages/effects/plugins/src'],
  ['@vben/preferences', 'packages/preferences/src'],
  ['@vben/request', 'packages/effects/request/src'],
  ['@vben/stores', 'packages/stores/src'],
  ['@vben/styles', 'packages/styles/src'],
  ['@vben/types', 'packages/types/src'],
  ['@vben/utils', 'packages/utils/src'],
  ['@vben-core/composables', 'packages/@core/composables/src'],
  ['@vben-core/design', 'packages/@core/base/design/src'],
  ['@vben-core/form-ui', 'packages/@core/ui-kit/form-ui/src'],
  ['@vben-core/icons', 'packages/@core/base/icons/src'],
  ['@vben-core/layout-ui', 'packages/@core/ui-kit/layout-ui/src'],
  ['@vben-core/menu-ui', 'packages/@core/ui-kit/menu-ui/src'],
  ['@vben-core/popup-ui', 'packages/@core/ui-kit/popup-ui/src'],
  ['@vben-core/preferences', 'packages/@core/preferences/src'],
  ['@vben-core/shadcn-ui', 'packages/@core/ui-kit/shadcn-ui/src'],
  ['@vben-core/tabs-ui', 'packages/@core/ui-kit/tabs-ui/src'],
  ['@vben-core/typings', 'packages/@core/base/typings/src'],
] as const;
const sourceAliases = sourcePackages.flatMap(([name, directory]) => {
  const root = sharedPackage(directory);
  return [
    { find: new RegExp(`^${name}$`), replacement: `${root}/index.ts` },
    { find: new RegExp(`^${name}/(.*)$`), replacement: `${root}/$1` },
  ];
});
const commonUiRoot = sharedPackage('packages/effects/common-ui/src');
const coreSharedRoot = sharedPackage('packages/@core/base/shared/src');
const stylesRoot = sharedPackage('packages/styles/src');

export function createAppShellConfig({
  appDir,
  command,
  port,
  title,
  base = '/',
}: AppShellConfigOptions): UserConfig {
  const isBuild = command === 'build';
  // 归一化 base：保证以 / 开头、以 / 结尾，避免 '/admin' 拼出 '/admincss/...'。
  const normalizedBase = `/${base.replaceAll(/^\/+|\/+$/g, '')}/`.replace('//', '/');
  const frontendRoot = path.dirname(appDir);
  // 依赖树提升到 frontend 根，本文件位于 shared/src/internal/app-shell/，裸包入口需显式指向根 node_modules。
  const rootDep = (...segments: string[]) =>
    path.join(frontendRoot, 'node_modules', ...segments);
  // shared 里的代码 import 裸包时，从应用入口解析依赖（node_modules 在 frontend 根）
  const appResolveAnchor = `${appDir.replaceAll('\\', '/')}/src/main.ts`;

  return {
    root: appDir,
    base: normalizedBase,
    envDir: frontendRoot,
    publicDir: path.join(frontendRoot, 'public'),
    optimizeDeps: {
      include: ['vue-i18n'],
    },
    // Vite 8 运行时支持 tsconfigRaw，但 OxcOptions 声明尚未包含该字段。
    oxc: {
      tsconfigRaw: JSON.stringify({
        compilerOptions: {
          experimentalDecorators: true,
          jsx: 'preserve',
          jsxImportSource: 'vue',
          useDefineForClassFields: true,
          verbatimModuleSyntax: true,
        },
      }),
    } as unknown as NonNullable<UserConfig['oxc']>,
    build: {
      chunkSizeWarningLimit: 2000,
      emptyOutDir: true,
      outDir: path.join(appDir, 'dist'),
      reportCompressedSize: false,
      rolldownOptions: {
        output: {
          assetFileNames: '[ext]/[name]-[hash].[ext]',
          chunkFileNames: 'js/[name]-[hash].js',
          entryFileNames: 'jse/index-[name]-[hash].js',
          minify: isBuild ? { compress: { dropDebugger: true } } : false,
        },
      },
      sourcemap: false,
      target: 'es2015',
    },
    plugins: [
      {
        name: 'application-html',
        transformIndexHtml(html) {
          return html.replace(/<title>[^<]*<\/title>/, `<title>${title}</title>`);
        },
      },
      {
        name: 'resolve-shared-dependencies',
        enforce: 'pre',
        async resolveId(source, importer) {
          const normalizedImporter = importer?.replaceAll('\\', '/');
          if (
            !normalizedImporter?.startsWith(normalizedSharedSrc) ||
            source.startsWith('.') ||
            source.startsWith('/') ||
            source.startsWith('\0') ||
            source.startsWith('node:') ||
            source.startsWith('@shared') ||
            source.startsWith('@vben/') ||
            source.startsWith('@vben-core/')
          ) {
            return null;
          }
          return this.resolve(source, appResolveAnchor, {
            skipSelf: true,
          });
        },
      },
      viteTailwindReferencePlugin(),
      vue({ script: { defineModel: true } }),
      vueJsx(),
      tailwindcss(),
      viteDayjsPlugin(),
      viteVxeTableImportsPlugin(),
      vueI18nPlugin({
        compositionOnly: true,
        fullInstall: true,
        include: [
          '**/locales/langs/**/*.json',
          '**/packages/locales/src/langs/**/*.json',
        ],
        runtimeOnly: true,
      }),
      {
        name: 'resolve-vue-i18n-runtime',
        configResolved(config) {
          const alias = config.resolve.alias.find((item) => item.find === 'vue-i18n');
          if (alias) {
            alias.find = /^vue-i18n$/;
            alias.replacement = rootDep('vue-i18n', 'dist', 'vue-i18n.runtime.esm-bundler.js');
          }
        },
      },
      // 第三方库与 element-plus 的 css 包进独立 layer，使 Tailwind 工具类可覆盖组件样式。
      viteCssLayerPlugin(THIRD_PARTY_CSS_LAYER_RULES),
      viteCssLayerPlugin({ layerName: 'el', packageName: 'element-plus' }),
      ElementPlus({ format: 'esm' }),
    ],
    resolve: {
      alias: [
        { find: '@shared', replacement: sharedSrc },
        // createRequire 默认使用 Node 条件，Axios 需显式固定浏览器 ESM 入口。
        {
          find: /^axios$/,
          replacement: rootDep('axios', 'index.js'),
        },
        {
          find: /^@tanstack\/vue-store$/,
          replacement: rootDep('@tanstack', 'vue-store', 'dist', 'index.js'),
        },
        {
          find: /^@tanstack\/store$/,
          replacement: rootDep('@tanstack', 'store', 'dist', 'index.js'),
        },
        {
          find: '@vueuse/integrations/useQRCode',
          replacement: rootDep('@vueuse', 'integrations', 'dist', 'useQRCode.js'),
        },
        // Windows 安全策略可能阻止 sass-embedded 启动编译子进程，改用纯 JS 实现。
        { find: 'sass-embedded', replacement: 'sass' },
        {
          find: '@vben-core/shared/cache',
          replacement: `${coreSharedRoot}/cache/index.ts`,
        },
        {
          find: '@vben-core/shared/color',
          replacement: `${coreSharedRoot}/color/index.ts`,
        },
        {
          find: '@vben-core/shared/constants',
          replacement: `${coreSharedRoot}/constants/index.ts`,
        },
        {
          find: '@vben-core/shared/global-state',
          replacement: `${coreSharedRoot}/global-state.ts`,
        },
        {
          find: '@vben-core/shared/store',
          replacement: `${coreSharedRoot}/store.ts`,
        },
        {
          find: '@vben-core/shared/utils',
          replacement: `${coreSharedRoot}/utils/index.ts`,
        },
        {
          find: '@vben/styles/antd',
          replacement: `${stylesRoot}/antd/index.css`,
        },
        {
          find: '@vben/styles/antdv-next',
          replacement: `${stylesRoot}/antdv-next/index.css`,
        },
        {
          find: '@vben/styles/ele',
          replacement: `${stylesRoot}/ele/index.css`,
        },
        {
          find: '@vben/styles/naive',
          replacement: `${stylesRoot}/naive/index.css`,
        },
        {
          find: '@vben/styles/global',
          replacement: `${stylesRoot}/global/index.scss`,
        },
        {
          find: /^@vben\/common-ui\/es\/(.*)$/,
          replacement: `${commonUiRoot}/components/$1`,
        },
        {
          find: /^@vben\/common-ui$/,
          replacement: `${commonUiRoot}/index.ts`,
        },
        {
          find: /^@vben\/common-ui\/(.*)$/,
          replacement: `${commonUiRoot}/$1`,
        },
        ...sourceAliases,
      ],
      dedupe: [
        '@element-plus/icons-vue',
        'axios',
        'element-plus',
        'pinia',
        'vite',
        'vue',
        'vue-i18n',
        'vue-router',
      ],
    },
    server: {
      fs: {
        allow: [frontendRoot],
      },
      host: true,
      port,
      strictPort: true,
      proxy: {
        '/api': {
          changeOrigin: true,
          target: 'http://127.0.0.1:6010',
          ws: true,
        },
      },
      warmup: {
        clientFiles: [
          './index.html',
          './src/main.ts',
          './src/{views,components,api,store}/*.vue',
          '../shared/src/app/*.ts',
        ],
      },
    },
  };
}

