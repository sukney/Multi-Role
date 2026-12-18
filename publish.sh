#!/usr/bin/env bash
# ============================================================
# AxBoot 打包发布（Linux / macOS）
#
# 用法:
#   ./publish.sh            默认 release：Docker musl 构建 Linux x64 静态二进制
#                           + 前端 dist + 部署文件，打成 tar.gz
#   ./publish.sh native     当前平台 cargo build --release（不需要 Docker）
#                           + 前端 dist + 部署文件，打成 tar.gz
#   ./publish.sh docker     构建 api / web 镜像并导出 tar，附 docker-compose.yml
#
# 产物统一落在 out/ 下；脚本只读取源码，不修改工作区。
# ============================================================
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$ROOT/out"
MODE="${1:-release}"
TS="$(date +%Y%m%d-%H%M%S)"

say() { printf '\n\033[36m==> %s\033[0m\n' "$*"; }
ok()  { printf '    OK  %s\n' "$*"; }
die() { printf '\n\033[31m[错误] %s\033[0m\n' "$*" >&2; exit 1; }

case "$MODE" in
  release|native|docker) ;;
  -h|--help|help) sed -n '2,13p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) die "未知模式：$MODE（可用：release / native / docker）" ;;
esac

command -v node >/dev/null 2>&1 || die "未找到 node，请先安装 Node.js 20+"
command -v pnpm >/dev/null 2>&1 || die "未找到 pnpm，请执行：npm i -g pnpm@12"
if [ "$MODE" != "native" ]; then
  command -v docker >/dev/null 2>&1 || die "未找到 docker，请安装并启动 Docker（或用 ./publish.sh native）"
  docker info >/dev/null 2>&1 || die "Docker 引擎未运行，请先启动"
fi

mkdir -p "$OUT"

# ------------------------------------------------------------
# 前端：pnpm build -> platform-web/dist
# ------------------------------------------------------------
build_web() {
  local dest="$1"
  say "前端构建（Vite / base=/admin/）"
  if [ ! -d "$ROOT/frontend/node_modules" ]; then
    ( cd "$ROOT/frontend" && pnpm install --frozen-lockfile --prefer-offline )
  fi
  ( cd "$ROOT/frontend" && pnpm build )
  [ -f "$ROOT/frontend/platform-web/dist/index.html" ] || die "前端构建失败：platform-web/dist 未生成"
  mkdir -p "$dest"
  cp -a "$ROOT/frontend/platform-web/dist/." "$dest/"
  ok "web/ <- frontend/platform-web/dist（$(du -sh "$dest" | cut -f1)）"
}

# ------------------------------------------------------------
# 后端：release 走 Docker musl，native 走本机 cargo
# ------------------------------------------------------------
build_api_binary() {
  local dest="$1"
  mkdir -p "$dest"
  if [ "$MODE" = "native" ]; then
    say "后端构建（本机 cargo --release）"
    ( cd "$ROOT/backend" && cargo build --release )
    if [ -f "$ROOT/backend/target/release/axboot.exe" ]; then
      cp "$ROOT/backend/target/release/axboot.exe" "$dest/"
      ok "api/axboot.exe <- target/release（当前平台 Windows）"
    else
      cp "$ROOT/backend/target/release/axboot" "$dest/"
      ok "api/axboot <- target/release"
    fi
  else
    say "后端构建（Docker musl 静态二进制，首次编译较慢）"
    DOCKER_BUILDKIT=1 docker build \
      --target export \
      --output "type=local,dest=$dest" \
      "$ROOT/backend"
    [ -f "$dest/axboot" ] || die "后端构建失败：未生成 axboot 二进制"
    ok "api/axboot（$(du -h "$dest/axboot" | cut -f1)）"
  fi
}

copy_deploy_files() {
  local rel="$1"
  cp "$ROOT/backend/.env.example"        "$rel/api/.env.example"
  cp "$ROOT/backend/deploy/start.sh"     "$rel/api/start.sh"
  cp "$ROOT/backend/deploy/axboot.service" "$rel/api/axboot.service"
  chmod +x "$rel/api/start.sh" "$rel/api/axboot" 2>/dev/null || true
  cp "$ROOT/README.md" "$rel/README.md"
  cp "$ROOT/LICENSE"   "$rel/LICENSE"
  ok "api/.env.example、api/start.sh、api/axboot.service"
}

# ------------------------------------------------------------
# 模式一 / 二：二进制发布包
# ------------------------------------------------------------
if [ "$MODE" != "docker" ]; then
  REL="$OUT/release-$TS"
  mkdir -p "$REL/api" "$REL/web"
  say "输出目录：$REL"

  build_api_binary "$REL/api"
  build_web "$REL/web"
  copy_deploy_files "$REL"

  say "打包 tar.gz"
  PKG="$OUT/axboot-release-$TS.tar.gz"
  tar -czf "$PKG" -C "$REL" .
  ok "$PKG（$(du -h "$PKG" | cut -f1)）"

  cat <<EOF

============================================================
  发布完成
  目录  : $REL
  压缩包: $PKG
  结构  : api/axboot  api/.env.example  api/axboot.service  web/
============================================================
  服务器部署：
    tar -xzf $(basename "$PKG") -C /opt/axboot
    cd /opt/axboot/api
    cp .env.example .env && vi .env
      # 必改：DATABASE_URL、PLATFORM_JWT_SECRET、MESSAGE_ENCRYPTION_KEY
      # 容器/服务器：SERVER_HOST=0.0.0.0，SERVER_PORT=6010
    cp axboot.service /etc/systemd/system/   # WorkingDirectory 按实际路径调整
    systemctl enable --now axboot

  前端：把 web/ 交给 nginx，站点挂在 /admin/（构建 base 固定），
        /api 反代到 http://127.0.0.1:6010，参考
        frontend/platform-web/deploy/nginx.conf（需把 api:3000 换成本机地址）
============================================================
EOF
  exit 0
fi

# ------------------------------------------------------------
# 模式三：Docker 镜像
# ------------------------------------------------------------
REL="$OUT/docker-$TS"
mkdir -p "$REL"
say "输出目录：$REL"

say "构建 API 镜像 axboot-api:latest"
DOCKER_BUILDKIT=1 docker build --target runtime -t axboot-api:latest "$ROOT/backend"
ok "axboot-api:latest"

say "构建前端镜像 axboot-web:latest"
docker build -f "$ROOT/frontend/platform-web/Dockerfile" -t axboot-web:latest "$ROOT/frontend"
ok "axboot-web:latest"

say "导出镜像（docker save）"
IMG="$REL/axboot-images-$TS.tar"
docker save -o "$IMG" axboot-api:latest axboot-web:latest
ok "$IMG（$(du -h "$IMG" | cut -f1)）"

cp "$ROOT/docker-compose.yml"      "$REL/docker-compose.yml"
cp "$ROOT/backend/.env.example"    "$REL/api.env"
ok "docker-compose.yml、api.env"

cat <<EOF

============================================================
  Docker 镜像打包完成
  目录    : $REL
  镜像文件: $(basename "$IMG")
  部署文件: docker-compose.yml、api.env（必须改数据库与密钥）
============================================================
  服务器部署：
    docker load -i $(basename "$IMG")
    vi api.env
    docker compose up -d
  访问：
    管理端 http://<服务器>:8080/admin/
    API    http://<服务器>:3000/api
============================================================
EOF
