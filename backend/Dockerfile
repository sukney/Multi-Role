# ============================================================
# AxBoot 构建镜像
# 产出: 单文件 musl 二进制，可部署到任意 glibc/musl Linux
# 用法（在 AxBoot 目录执行）:
#   docker build --output type=local,dest=out .
#   docker build --target runtime -t axboot:latest .
# 说明: 基础镜像走 docker.m.daocloud.io 镜像源（无法直连 Docker Hub 时无需改动）
# ============================================================

# ---- 构建阶段: Rust Alpine 镜像（自带 musl 工具链）----
FROM docker.m.daocloud.io/library/rust:1.97-alpine AS builder
RUN apk add --no-cache musl-dev pkgconfig
WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY entity-meta ./entity-meta
COPY api-macro ./api-macro
COPY src ./src

# BuildKit 缓存挂载：依赖与编译产物跨构建复用
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target \
    cargo build --release --target x86_64-unknown-linux-musl \
    && cp target/x86_64-unknown-linux-musl/release/axboot /out-axboot

# ---- 运行阶段: 可直接运行的 API 镜像 ----
# 用法: docker build --target runtime -t axboot:latest .
FROM docker.m.daocloud.io/library/alpine:3.20 AS runtime
RUN apk add --no-cache ca-certificates tzdata \
    && addgroup -g 10001 -S app \
    && adduser -u 10001 -S -G app app
ENV TZ=Asia/Shanghai \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=3000
COPY --from=builder /out-axboot /usr/local/bin/axboot
WORKDIR /app
USER app
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/axboot"]

# ---- 导出阶段: 仅含二进制，配合 --output 直接取出 ----
FROM scratch AS export
COPY --from=builder /out-axboot /axboot