#!/bin/sh
# 前台启动（调试用）；生产建议用 systemd，见 deploy/axboot.service
cd "$(dirname "$0")" || exit 1
exec ./axboot