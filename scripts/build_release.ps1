$ErrorActionPreference = "Stop"

$wsRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$remapFlags = "--remap-path-prefix=$wsRoot=/flopr"
if ($env:USERPROFILE) {
    $remapFlags = "$remapFlags --remap-path-prefix=$($env:USERPROFILE)=/user"
}
if ($env:RUSTFLAGS) {
    $env:RUSTFLAGS = "$($env:RUSTFLAGS) $remapFlags"
} else {
    $env:RUSTFLAGS = $remapFlags
}

cargo build --release --bin flopr_editor --bin flopr_player --bin flopr_mcp
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$distDir = Join-Path $PSScriptRoot "..\dist\Flopr"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

Get-ChildItem -Path $distDir -Filter "*.old*" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue

function Copy-Executable {
    param(
        [string]$Src,
        [string]$Dst
    )
    try {
        Copy-Item -Force $Src $Dst -ErrorAction Stop
    } catch {
        if (Test-Path $Dst) {
            $stamp = Get-Date -Format "yyyyMMddHHmmssfff"
            $stale = "$Dst.old.$stamp"
            Move-Item -Force $Dst $stale -ErrorAction Stop
            Copy-Item -Force $Src $Dst -ErrorAction Stop
            Write-Host "[INFO] Moved locked running binary aside to $stale"
        } else {
            throw
        }
    }
}

$releaseDir = Join-Path $PSScriptRoot "..\target\release"
Copy-Executable (Join-Path $releaseDir "flopr_editor.exe") (Join-Path $distDir "Flopr.exe")
Copy-Executable (Join-Path $releaseDir "flopr_player.exe") (Join-Path $distDir "flopr_player.exe")
Copy-Executable (Join-Path $releaseDir "flopr_mcp.exe") (Join-Path $distDir "flopr_mcp.exe")

$demoSrc = Join-Path $PSScriptRoot "..\projects\demo_sandbox"
$demoDst = Join-Path $distDir "projects\demo_sandbox"
if (Test-Path $demoDst) {
    Remove-Item -Recurse -Force $demoDst
}
if (Test-Path $demoSrc) {
    New-Item -ItemType Directory -Force -Path (Split-Path $demoDst -Parent) | Out-Null
    Copy-Item -Recurse -Force $demoSrc $demoDst
}

foreach ($doc in @("LICENSE", "README.md", "README.ru.md")) {
    $docSrc = Join-Path $wsRoot $doc
    if (Test-Path $docSrc) {
        Copy-Item -Force $docSrc (Join-Path $distDir $doc)
    }
}

Write-Host "[OK] Release bundle ready at $distDir"
