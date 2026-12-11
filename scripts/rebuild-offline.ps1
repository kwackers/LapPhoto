[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Snapshot,
    [Parameter(Mandatory)][string]$Destination,
    [switch]$Resume
)
$ErrorActionPreference = 'Stop'
$Snapshot = (Resolve-Path -LiteralPath $Snapshot).Path
$Destination = [IO.Path]::GetFullPath($Destination)
$inputsRoot = Join-Path $Snapshot 'build-inputs'
$sourceRoot = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path -LiteralPath $Destination)) {
    python (Join-Path $PSScriptRoot 'recovery_snapshot.py') stage --snapshot $Snapshot --output $Destination
    if ($LASTEXITCODE -ne 0) { throw 'Could not restore source.' }
} elseif (-not $Resume) { throw 'Destination exists. Choose a fresh folder, or use -Resume for the same verified snapshot.' }
$expectedCommit = (Get-Content -LiteralPath (Join-Path $Snapshot 'manifest.json') -Raw | ConvertFrom-Json).commit
$restoredCommit = (& git -C $Destination rev-parse HEAD).Trim()
if ($restoredCommit -ne $expectedCommit) { throw 'Restored source does not match the snapshot.' }

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vsPath = (& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath).Trim()
if (-not $vsPath) { throw 'Install Visual Studio 2022 C++ Build Tools and Windows SDK first.' }
& (Join-Path $vsPath 'Common7\Tools\Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
$env:CARGO_HOME = Join-Path $inputsRoot 'cargo-home'
$env:RUSTUP_HOME = Join-Path $inputsRoot 'rustup-home'
$nodeRoot = Join-Path $inputsRoot 'node'
$env:PATH = (Join-Path $env:CARGO_HOME 'bin') + ';' + (Join-Path $nodeRoot 'bin') + ';' + $env:PATH
foreach ($toolFolder in @('cmake\bin', 'nasm')) {
    $toolPath = Join-Path $inputsRoot $toolFolder
    if (Test-Path -LiteralPath $toolPath) { $env:PATH = $toolPath + ';' + $env:PATH }
}
$env:CMAKE_GENERATOR = 'Visual Studio 17 2022'
$env:CMAKE_GENERATOR_PLATFORM = 'x64'
$env:CARGO_NET_OFFLINE = 'true'
$env:CARGO_TERM_PROGRESS_WHEN = 'never'
$env:PCRE2_SYS_STATIC = '1'
$env:ORT_SKIP_DOWNLOAD = '1'
$ortRoot = Get-ChildItem -LiteralPath (Join-Path $inputsRoot 'onnx-cache') -Directory -Recurse | Where-Object { $_.Name -eq 'onnxruntime' } | Select-Object -First 1
if (-not $ortRoot) { throw 'Archived ONNX Runtime libraries are missing.' }
$env:ORT_LIB_LOCATION = $ortRoot.FullName
$node = Join-Path $nodeRoot 'bin\node.exe'
$pnpm = Join-Path $nodeRoot 'node_modules\pnpm\bin\pnpm.mjs'
$pnpmCache = Join-Path $inputsRoot 'pnpm-cache'
Push-Location (Join-Path $Destination 'src-vite')
try {
    & $node $pnpm --config.manage-package-manager-versions=false "--config.cache-dir=$pnpmCache" --store-dir (Join-Path $inputsRoot 'pnpm-store') install --offline --frozen-lockfile --ignore-scripts --config.confirmModulesPurge=false
    if ($LASTEXITCODE -ne 0) { throw 'Offline frontend dependency installation failed.' }
    & $node $pnpm build
    if ($LASTEXITCODE -ne 0) { throw 'Frontend build failed.' }
} finally { Pop-Location }
Push-Location $Destination
try {
    # ort-sys copies DLLs here before Cargo has necessarily created these folders.
    foreach ($profileFolder in @('release', 'release\build')) {
        foreach ($copyFolder in @('examples', 'deps')) {
            New-Item -ItemType Directory -Path (Join-Path $Destination "src-tauri\target\$profileFolder\$copyFolder") -Force | Out-Null
        }
    }
    & cargo build --offline --release --features custom-protocol --manifest-path src-tauri/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Native release build failed.' }
    Write-Output (Join-Path $Destination 'src-tauri\target\release\LapPhoto.exe')
} finally { Pop-Location }
