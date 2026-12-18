@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion
title AxBoot 打包发布

rem ============================================================
rem  AxBoot 打包发布（Windows）
rem
rem    publish.bat            默认 release：Docker musl 构建 Linux x64 静态二进制
rem                           + 前端 dist + 部署文件，打成 tar.gz
rem    publish.bat native     当前平台 cargo build --release（不需要 Docker）
rem                           + 前端 dist + 部署文件，打成 tar.gz
rem    publish.bat docker     构建 api / web 镜像并导出 tar，附 docker-compose.yml
rem
rem  产物统一落在 out\ 下；脚本只读取源码，不修改工作区。
rem ============================================================

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"
set "OUT=%ROOT%\out"

set "MODE=%~1"
if "%MODE%"=="" set "MODE=release"

if /i "%MODE%"=="release" goto :mode_ok
if /i "%MODE%"=="native"  goto :mode_ok
if /i "%MODE%"=="docker"  goto :mode_ok
if /i "%MODE%"=="-h"      goto :usage
if /i "%MODE%"=="--help"  goto :usage
echo [错误] 未知模式: %MODE%
echo        可用: release / native / docker
exit /b 1

:mode_ok
echo ============================================================
if /i "%MODE%"=="docker" (
    echo   AxBoot Docker 镜像打包【api + web】
) else if /i "%MODE%"=="native" (
    echo   AxBoot 发布打包【本机 cargo + 前端 dist】
) else (
    echo   AxBoot 发布打包【Docker musl 二进制 + 前端 dist】
)
echo ============================================================

where node >nul 2>nul
if errorlevel 1 (
    echo [错误] 未找到 node，请先安装 Node.js 20+
    goto :fail
)
where pnpm >nul 2>nul
if errorlevel 1 (
    echo [错误] 未找到 pnpm，请执行: npm i -g pnpm@12
    goto :fail
)

if /i not "%MODE%"=="native" (
    where docker >nul 2>nul
    if errorlevel 1 (
        echo [错误] 未找到 docker，请安装并启动 Docker Desktop，或改用 publish.bat native
        goto :fail
    )
    docker info >nul 2>nul
    if errorlevel 1 (
        echo [错误] Docker 引擎未运行，请先启动 Docker Desktop
        goto :fail
    )
)

if not exist "%OUT%" mkdir "%OUT%"

for /f %%i in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd-HHmmss"') do set "TS=%%i"

if /i "%MODE%"=="docker" goto :docker_mode

rem ============================================================
rem  模式一 / 二：二进制发布包
rem ============================================================
set "REL=%OUT%\release-%TS%"
set "RELS=!REL:\=/!"
if not exist "%REL%\api" mkdir "%REL%\api"
if not exist "%REL%\web" mkdir "%REL%\web"
echo 输出目录: %REL%
echo.

if /i "%MODE%"=="native" (
    echo [1/3] 后端构建【本机 cargo --release】...
    pushd "%ROOT%\backend"
    call cargo build --release
    if errorlevel 1 (
        popd
        echo [错误] 后端构建失败
        goto :fail
    )
    popd
    if exist "%ROOT%\backend\target\release\axboot.exe" (
        copy /y "%ROOT%\backend\target\release\axboot.exe" "%REL%\api\axboot.exe" >nul
        echo   OK: api\axboot.exe
    ) else (
        copy /y "%ROOT%\backend\target\release\axboot" "%REL%\api\axboot" >nul
        echo   OK: api\axboot
    )
) else (
    echo [1/3] 后端构建【Docker musl 静态二进制，首次编译较慢】...
    set "DOCKER_BUILDKIT=1"
    docker build --target export --output "type=local,dest=!RELS!/api" "%ROOT%\backend"
    if errorlevel 1 (
        echo [错误] 后端构建失败
        goto :fail
    )
    if not exist "%REL%\api\axboot" (
        echo [错误] 未生成 axboot 二进制
        goto :fail
    )
    echo   OK: api\axboot
)
echo.

echo [2/3] 前端构建【Vite / base=/admin/】...
call :build_web "%REL%\web"
if errorlevel 1 goto :fail
echo.

echo [3/3] 复制部署文件并打包...
copy /y "%ROOT%\backend\.env.example" "%REL%\api\.env.example" >nul
copy /y "%ROOT%\backend\deploy\start.sh" "%REL%\api\start.sh" >nul
copy /y "%ROOT%\backend\deploy\axboot.service" "%REL%\api\axboot.service" >nul
copy /y "%ROOT%\README.md" "%REL%\README.md" >nul
copy /y "%ROOT%\LICENSE" "%REL%\LICENSE" >nul

set "PKG=%OUT%\axboot-release-%TS%.tar.gz"
tar -czf "%PKG%" -C "%REL%" .
if errorlevel 1 (
    echo [错误] 打包失败
    goto :fail
)
echo   OK: %PKG%
echo.

echo ============================================================
echo   发布完成
echo   目录  : %REL%
echo   压缩包: %PKG%
echo   结构  : api\axboot  api\.env.example  api\axboot.service  web\
echo ------------------------------------------------------------
echo   服务器部署:
echo     tar -xzf axboot-release-%TS%.tar.gz -C /opt/axboot
echo     cd /opt/axboot/api
echo     cp .env.example .env ^&^& vi .env
echo       # 必改: DATABASE_URL、PLATFORM_JWT_SECRET、MESSAGE_ENCRYPTION_KEY
echo       # 服务器监听: SERVER_HOST=0.0.0.0，SERVER_PORT=6010
echo     cp axboot.service /etc/systemd/system/   # WorkingDirectory 按实际路径调整
echo     systemctl enable --now axboot
echo.
echo   前端: 把 web\ 交给 nginx，站点挂在 /admin/【构建 base 固定】，
echo         /api 反代到 http://127.0.0.1:6010，参考
echo         frontend\platform-web\deploy\nginx.conf【需把 api:3000 换成本机地址】
echo ============================================================
goto :eof

rem ============================================================
rem  模式三：Docker 镜像
rem ============================================================
:docker_mode
set "REL=%OUT%\docker-%TS%"
if not exist "%REL%" mkdir "%REL%"
echo 输出目录: %REL%
echo.

echo [1/3] 构建 API 镜像 axboot-api:latest...
set "DOCKER_BUILDKIT=1"
docker build --target runtime -t axboot-api:latest "%ROOT%\backend"
if errorlevel 1 (
    echo [错误] API 镜像构建失败
    goto :fail
)
echo   OK: axboot-api:latest
echo.

echo [2/3] 构建前端镜像 axboot-web:latest...
docker build -f "%ROOT%\frontend\platform-web\Dockerfile" -t axboot-web:latest "%ROOT%\frontend"
if errorlevel 1 (
    echo [错误] 前端镜像构建失败
    goto :fail
)
echo   OK: axboot-web:latest
echo.

echo [3/3] 导出镜像并复制部署文件...
set "IMG=%REL%\axboot-images-%TS%.tar"
docker save -o "%IMG%" axboot-api:latest axboot-web:latest
if errorlevel 1 (
    echo [错误] 镜像导出失败
    goto :fail
)
copy /y "%ROOT%\docker-compose.yml" "%REL%\docker-compose.yml" >nul
copy /y "%ROOT%\backend\.env.example" "%REL%\api.env" >nul
echo   OK: %IMG%
echo.

echo ============================================================
echo   Docker 镜像打包完成
echo   目录    : %REL%
echo   镜像文件: axboot-images-%TS%.tar
echo   部署文件: docker-compose.yml、api.env【必须改数据库与密钥】
echo ------------------------------------------------------------
echo   服务器部署:
echo     docker load -i axboot-images-%TS%.tar
echo     vi api.env
echo     docker compose up -d
echo   访问:
echo     管理端 http://^<服务器^>:8080/admin/
echo     API    http://^<服务器^>:3000/api
echo ============================================================
goto :eof

rem ============================================================
rem  子过程：构建前端并复制 dist
rem  参数: 1=目标目录
rem ============================================================
:build_web
if not exist "%ROOT%\frontend\node_modules" (
    echo   安装前端工作区依赖...
    pushd "%ROOT%\frontend"
    call pnpm install --frozen-lockfile
    if errorlevel 1 (
        popd
        echo [错误] 前端依赖安装失败
        exit /b 1
    )
    popd
)
pushd "%ROOT%\frontend"
call pnpm build
if errorlevel 1 (
    popd
    echo [错误] 前端构建失败
    exit /b 1
)
popd
if not exist "%ROOT%\frontend\platform-web\dist\index.html" (
    echo [错误] 前端构建失败: platform-web\dist 未生成
    exit /b 1
)
xcopy "%ROOT%\frontend\platform-web\dist" "%~1" /E /I /Y /Q >nul
if errorlevel 1 (
    echo [错误] 复制前端产物失败
    exit /b 1
)
echo   OK: web\ ^<- frontend\platform-web\dist
exit /b 0

:usage
echo 用法:
echo   publish.bat            默认 release: Docker musl 二进制 + 前端 dist + tar.gz
echo   publish.bat native     当前平台 cargo build --release + 前端 dist + tar.gz
echo   publish.bat docker     构建 api / web 镜像并导出 tar
exit /b 0

:fail
echo.
echo 发布失败，请检查上面的错误信息。
exit /b 1
