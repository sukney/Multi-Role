# ============================================================
# 平台端：platform-web 是独立 Vite 应用，应用壳与公共代码在 shared，
# 依赖树在 frontend 根（pnpm workspace）。
# 构建（在 frontend 目录执行）:
#   docker build -f platform-web/Dockerfile -t rust-admin-platform-web:latest .
# 说明: 基础镜像走 docker.m.daocloud.io 镜像源（当前网络无法直连 Docker Hub）
# ============================================================

# ---- 构建阶段 ----
FROM docker.m.daocloud.io/library/node:20-alpine AS builder
WORKDIR /app
ENV CI=true

RUN npm install -g pnpm@12.23.0 --no-audit --no-fund

COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY shared/package.json ./shared/
COPY platform-web/package.json ./platform-web/
RUN pnpm install --frozen-lockfile

COPY shared ./shared
COPY platform-web ./platform-web
COPY .env* ./
COPY public ./public
RUN pnpm build

# ---- 运行阶段: nginx 托管静态文件，并把 /api 反代到 api:3000 ----
FROM docker.m.daocloud.io/library/nginx:1.27-alpine
COPY platform-web/deploy/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=builder /app/platform-web/dist /usr/share/nginx/html
EXPOSE 80


