<#
.SYNOPSIS
    AxBoot 打包发布（Windows 侧入口，构建交给 WSL 里的 Linux 工具链）。

.DESCRIPTION
    publish.ps1 只负责：找到 WSL 发行版、把仓库路径换成 /mnt/... 形式、调用 publish.sh，
    最后把产物路径打出来。真正的构建（前端 pnpm build、后端 Docker musl、tar.gz 打包）
    全部复用 publish.sh，两个入口不会各写一套。

    与 publish.bat 的区别：
      publish.bat  native 模式用 Windows 的 cargo 出 .exe；
      publish.ps1  release 模式在 WSL 里出 Linux x64 静态二进制（musl / static-pie），
                   服务器上不依赖 glibc、openssl，拷过去就能跑。

    脚本会自动处理 Windows 开发机上的三个常见坑：
      1) WSL 里没有 node/pnpm —— 自动把 ~/.local/node/bin、~/.local/bin 补到 PATH 前面；
      2) Docker Desktop 的 buildx 插件是悬空软链 —— 自动从 /usr/libexec 补一份到 ~/.docker；
      3) publish.sh 被 Windows 编辑器存成 CRLF —— 构建前自动转回 LF。

.PARAMETER Mode
    release  默认。WSL + Docker 构建 Linux x64 静态二进制 + 前端 dist，打 tar.gz。
    native   当前平台 cargo build --release + 前端 dist，打 tar.gz（用 WSL 里的 cargo）。
    docker   构建 api / web 镜像并 docker save 成 tar，附 docker-compose.yml。

.PARAMETER Distro
    WSL 发行版名。默认自动选第一个非 docker-desktop 的发行版。

.PARAMETER Preflight
    只做环境体检（WSL / node / pnpm / docker / buildx / 换行符），不执行构建。

.EXAMPLE
    .\publish.ps1
    .\publish.ps1 docker
    .\publish.ps1 release -Distro Ubuntu-24.04
    .\publish.ps1 -Preflight
#>
[CmdletBinding()]
param(
    [ValidateSet('release', 'native', 'docker')]
    [string]$Mode = 'release',

    [string]$Distro,

    [switch]$Preflight
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Write-Step([string]$Message) {
    Write-Host ''
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Write-Ok([string]$Message) {
    Write-Host "    OK  $Message" -ForegroundColor Green
}

function Write-Warn([string]$Message) {
    Write-Host "    !   $Message" -ForegroundColor Yellow
}

function Fail([string]$Message) {
    Write-Host ''
    Write-Host "[错误] $Message" -ForegroundColor Red
    exit 1
}

# ------------------------------------------------------------
# 1. 仓库根目录
# ------------------------------------------------------------
$Root = if ($PSScriptRoot) { $PSScriptRoot } else { (Get-Location).Path }
if (-not (Test-Path -LiteralPath (Join-Path $Root 'publish.sh'))) {
    Fail "在 $Root 下找不到 publish.sh，请在仓库根目录运行本脚本"
}
if (-not (Test-Path -LiteralPath (Join-Path $Root 'backend'))) {
    Fail "在 $Root 下找不到 backend/，目录结构不像 AxBoot 仓库"
}

# ------------------------------------------------------------
# 2. publish.sh 换行符守卫：CRLF 会让 bash 报 $'\r': command not found
# ------------------------------------------------------------
$ShPath = Join-Path $Root 'publish.sh'
$ShBytes = [System.IO.File]::ReadAllBytes($ShPath)
$HasCrlf = $false
for ($i = 0; $i -lt $ShBytes.Length - 1; $i++) {
    if ($ShBytes[$i] -eq 13 -and $ShBytes[$i + 1] -eq 10) { $HasCrlf = $true; break }
}
if ($HasCrlf) {
    $Text = [System.IO.File]::ReadAllText($ShPath) -replace "`r`n", "`n" -replace "`r", "`n"
    [System.IO.File]::WriteAllText($ShPath, $Text, [System.Text.UTF8Encoding]::new($false))
    Write-Warn 'publish.sh 之前是 CRLF，已转为 LF'
}

# ------------------------------------------------------------
# 3. WSL 发行版与路径映射
# ------------------------------------------------------------
if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
    Fail '未找到 wsl.exe，请先安装 WSL2：wsl --install'
}

if (-not $Distro) {
    $listed = @(& wsl.exe -l -q 2>$null)
    $names = @(
        $listed |
            ForEach-Object { ($_ -replace "`0", '').Trim() } |
            Where-Object { $_ -and $_ -notmatch '^docker-desktop' }
    )
    if ($names.Count -eq 0) {
        Fail '没有可用的 WSL 发行版，请执行：wsl --install -d Ubuntu-24.04'
    }
    $Distro = $names[0]
}
Write-Step "WSL 发行版：$Distro"

# wsl.exe 会把参数里的反斜杠当转义吃掉（D:\a\b -> D:ab），必须先换成正斜杠再交给 wslpath
$WinForward = $Root -replace '\\', '/'
$WslRoot = (& wsl.exe -d $Distro -- wslpath -a $WinForward 2>$null | Out-String).Trim()
if (-not $WslRoot -or $WslRoot -notmatch '^/') {
    if ($Root -match '^([A-Za-z]):[\\/](.*)$') {
        $WslRoot = '/mnt/' + $Matches[1].ToLower() + '/' + ($Matches[2] -replace '\\', '/')
    } else {
        Fail "无法把 $Root 映射成 WSL 路径"
    }
}
Write-Ok "$Root  ->  $WslRoot"
if ($WslRoot -notmatch '^/mnt/') {
    Write-Warn '仓库不在 /mnt/ 下，WSL 里可能访问不到，请确认路径'
}

# ------------------------------------------------------------
# 4. WSL 内工具
# ------------------------------------------------------------
function Invoke-Wsl {
    param([Parameter(Mandatory)][string]$Script)
    $out = & wsl.exe -d $Distro -- bash -c $Script 2>&1
    return [pscustomobject]@{
        Code   = $LASTEXITCODE
        Output = @($out | ForEach-Object { [string]$_ })
    }
}

# 体检脚本：只输出 key=value，避免在 WSL 里做复杂拼接
$probe = @'
set -uo pipefail
export PATH="$HOME/.local/node/bin:$HOME/.local/bin:$PATH"

PLUGIN="$HOME/.docker/cli-plugins/docker-buildx"
if [ ! -x "$PLUGIN" ]; then
  for src in /usr/libexec/docker/cli-plugins/docker-buildx /usr/lib/docker/cli-plugins/docker-buildx; do
    if [ -x "$src" ]; then
      mkdir -p "$HOME/.docker/cli-plugins"
      rm -f "$PLUGIN"
      cp "$src" "$PLUGIN"
      chmod +x "$PLUGIN"
      echo "buildx_fixed=$src"
      break
    fi
  done
fi

command -v node   >/dev/null 2>&1 && echo "node=yes"   || echo "node=no"
command -v pnpm   >/dev/null 2>&1 && echo "pnpm=yes"   || echo "pnpm=no"
command -v docker >/dev/null 2>&1 && echo "docker=yes" || echo "docker=no"
[ -x "$PLUGIN" ] && echo "buildx_plugin=yes" || echo "buildx_plugin=no"
'@

Write-Step 'WSL 环境体检'
$probeResult = Invoke-Wsl -Script $probe
$facts = @{}
foreach ($line in $probeResult.Output) {
    if ($line -match '^([a-z_]+)=(.*)$') { $facts[$Matches[1]] = $Matches[2] }
}
if ($facts.ContainsKey('buildx_fixed')) {
    Write-Warn "已补齐 buildx 插件（来自 $($facts['buildx_fixed'])）"
}

$facts['node']   = if ($facts['node'])   { $facts['node'] }   else { 'no' }
$facts['pnpm']   = if ($facts['pnpm'])   { $facts['pnpm'] }   else { 'no' }
$facts['docker'] = if ($facts['docker']) { $facts['docker'] } else { 'no' }

if ($facts['node'] -eq 'no') {
    Fail 'WSL 里没有 node。装法：解压官方 tar.xz 到 ~/.local/node，或 sudo apt install -y nodejs（需 ≥20）'
}
$nodeVer = (Invoke-Wsl -Script 'export PATH="$HOME/.local/node/bin:$HOME/.local/bin:$PATH"; node -v').Output
Write-Ok "node $($nodeVer -join ' ')"

if ($facts['pnpm'] -eq 'no') {
    Fail 'WSL 里没有 pnpm。装法：npm i -g pnpm@12（Windows 上的 pnpm shim 在 WSL 里不可用）'
}
$pnpmVer = (Invoke-Wsl -Script 'export PATH="$HOME/.local/node/bin:$HOME/.local/bin:$PATH"; pnpm -v').Output
Write-Ok "pnpm $($pnpmVer -join ' ')"

if ($Mode -ne 'native') {
    if ($facts['docker'] -eq 'no') {
        Fail 'WSL 里没有 docker CLI，请在 Docker Desktop → Settings → Resources → WSL Integration 勾选该发行版'
    }
    $dockerVer = Invoke-Wsl -Script 'docker version --format {{.Server.Version}}'
    if ($dockerVer.Code -ne 0 -or ($dockerVer.Output -join '').Trim() -eq '') {
        Fail 'Docker 引擎没起来（能找到 CLI 但连不上 daemon），请先启动 Docker Desktop'
    }
    Write-Ok "docker $($dockerVer.Output -join ' ')"
    $buildxVer = Invoke-Wsl -Script 'docker buildx version'
    if ($buildxVer.Code -ne 0) {
        Fail 'docker buildx 不可用；release / docker 模式都依赖 BuildKit，请检查 Docker Desktop 版本'
    }
    Write-Ok ($buildxVer.Output -join ' ')
}

if ($Preflight) {
    Write-Step '环境体检通过（-Preflight，未执行构建）'
    exit 0
}

# ------------------------------------------------------------
# 5. 执行构建（输出直连控制台，保留 publish.sh 的进度与颜色）
# ------------------------------------------------------------
$runner = @"
set -euo pipefail
export PATH="`$HOME/.local/node/bin:`$HOME/.local/bin:`$PATH"
cd '$WslRoot'
exec bash ./publish.sh '$Mode'
"@

Write-Step "开始构建（模式：$Mode，产物写入 $Root\out）"
$stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
& wsl.exe -d $Distro -- bash -c $runner
$buildExit = $LASTEXITCODE
$stopwatch.Stop()

if ($buildExit -ne 0) {
    Fail "构建失败（publish.sh exit=$buildExit），请按上面的日志排查"
}

# ------------------------------------------------------------
# 6. 产物定位
# ------------------------------------------------------------
$OutDir = Join-Path $Root 'out'
$filter = if ($Mode -eq 'docker') { 'axboot-images-*.tar' } else { 'axboot-release-*.tar.gz' }
$latest = Get-ChildItem -LiteralPath $OutDir -Filter $filter -File -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1

Write-Step '构建完成'
Write-Host ("    用时  : {0:mm\:ss}" -f $stopwatch.Elapsed)
if ($latest) {
    $sizeMb = [math]::Round($latest.Length / 1MB, 1)
    Write-Host "    产物  : $($latest.FullName)" -ForegroundColor Green
    Write-Host "    大小  : ${sizeMb} MB"
} else {
    Write-Warn "没在 $OutDir 找到 $filter，请检查上面的构建日志"
}
