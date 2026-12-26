# RustKanKan 开发环境配置。可重复运行，已安装的项目会跳过。
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$root   = Split-Path $PSScriptRoot -Parent
$report = Join-Path $root 'env-report.txt'
$dev    = if ($env:RKK_DEV_DIR) { $env:RKK_DEV_DIR } elseif (Test-Path 'F:\DevTools') { 'F:\DevTools' } else { Join-Path $env:LOCALAPPDATA 'RustKanKanDev' }
$tmp    = Join-Path $env:TEMP 'rustkankan-setup'
New-Item -ItemType Directory -Force $dev, $tmp | Out-Null
$lines = New-Object System.Collections.Generic.List[string]
function Say($t) { Write-Host $t; $lines.Add($t) }
function Save-Report { $lines | Set-Content -Path $report -Encoding UTF8 }

function Find-Msvc {
    $w = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $w)) { return $null }
    & $w -products * -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1
}
function Find-Sdk {
    Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Lib\*\um\x64\kernel32.lib" -ErrorAction SilentlyContinue | Select-Object -Last 1
}

try {
    Say "RustKanKan 环境报告 $(Get-Date -Format 'yyyy-MM-dd HH:mm')"

    # 1. MSVC 编译工具与 Windows SDK
    if (-not (Find-Msvc) -or -not (Find-Sdk)) {
        Say '[安装] Visual Studio 2022 生成工具（下载量较大，会弹出管理员确认）'
        $vs = Join-Path $tmp 'vs_BuildTools.exe'
        Invoke-WebRequest 'https://aka.ms/vs/17/release/vs_BuildTools.exe' -OutFile $vs -UseBasicParsing
        $sig = Get-AuthenticodeSignature $vs
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw 'VS 安装程序签名校验失败，已停止' }
        $a = "--installPath `"$dev\VSBuildTools`" --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --wait --norestart"
        $p = Start-Process $vs -ArgumentList $a -Verb RunAs -Wait -PassThru
        if ($p.ExitCode -notin 0, 3010) { throw "VS 生成工具安装失败，代码 $($p.ExitCode)" }
        if ($p.ExitCode -eq 3010) { Say '[提示] 安装完成，建议重启电脑' }
    }
    $msvc = Find-Msvc; $sdk = Find-Sdk
    if (-not $msvc) { throw '未找到 MSVC 编译工具' }
    if (-not $sdk)  { throw '未找到 Windows SDK' }
    Say "[通过] MSVC：$msvc"
    Say "[通过] Windows SDK：$($sdk.FullName)"

    # 2. Rust
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "$dev\Rust\rustup" }
        if (-not $env:CARGO_HOME)  { $env:CARGO_HOME  = "$dev\Rust\cargo" }
        [Environment]::SetEnvironmentVariable('RUSTUP_HOME', $env:RUSTUP_HOME, 'User')
        [Environment]::SetEnvironmentVariable('CARGO_HOME',  $env:CARGO_HOME,  'User')
        $env:Path = "$env:CARGO_HOME\bin;$env:Path"
        if (-not (Test-Path "$env:CARGO_HOME\bin\cargo.exe")) {
            Say "[安装] Rust 到 $dev\Rust"
            $url = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe'
            $ri  = Join-Path $tmp 'rustup-init.exe'
            Invoke-WebRequest $url -OutFile $ri -UseBasicParsing
            Invoke-WebRequest "$url.sha256" -OutFile "$ri.sha256" -UseBasicParsing
            $want = ((Get-Content "$ri.sha256" -Raw).Trim() -split '\s+')[0]
            if ((Get-FileHash $ri -Algorithm SHA256).Hash -ne $want) { throw 'rustup-init 校验值不符，已停止' }
            $p = Start-Process $ri -ArgumentList '-y --default-host x86_64-pc-windows-msvc --default-toolchain stable --profile default' -NoNewWindow -Wait -PassThru
            if ($p.ExitCode -ne 0) { throw "Rust 安装失败，代码 $($p.ExitCode)" }
        }
    }
    foreach ($c in 'rustc', 'cargo') {
        $v = & $c --version
        if ($LASTEXITCODE -ne 0) { throw "$c 无法运行" }
        Say "[通过] $v"
    }

    # 3. 实际编译一次
    $t = Join-Path $tmp 'hello'
    New-Item -ItemType Directory -Force $t | Out-Null
    'fn main() { println!("ok"); }' | Set-Content "$t\main.rs" -Encoding ASCII
    & rustc --target x86_64-pc-windows-msvc "$t\main.rs" -o "$t\main.exe"
    if ($LASTEXITCODE -ne 0 -or (& "$t\main.exe") -ne 'ok') { throw '测试程序编译或运行失败' }
    Say '[通过] 测试程序编译并运行成功'

    if (Get-Command git -ErrorAction SilentlyContinue) { Say "[通过] $(git --version)" } else { Say '[可选] 未安装 Git，不影响编译' }
    Say '结论：环境就绪。请重新打开终端后再使用 cargo。'
} catch {
    Say "[失败] $($_.Exception.Message)"
    Say '结论：环境未就绪。'
} finally { Save-Report }
