param(
    [switch]$Setup
)

$ErrorActionPreference = "Stop"

$wsRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$remapFlags = "--remap-path-prefix=$wsRoot=/flopr"
$rustHost = ((rustc -vV | Select-String '^host: ').Line -replace '^host: ')
$releaseTarget = $env:CARGO_BUILD_TARGET
if (-not $releaseTarget) { $releaseTarget = $rustHost }
if ($releaseTarget -like '*-windows-msvc') {
    $remapFlags += ' -C target-feature=+crt-static'
}
if ($env:USERPROFILE) {
    $remapFlags = "$remapFlags --remap-path-prefix=$($env:USERPROFILE)=/user"
}
if ($env:RUSTFLAGS) {
    $env:RUSTFLAGS = "$($env:RUSTFLAGS) $remapFlags"
} else {
    $env:RUSTFLAGS = $remapFlags
}

$manifest = Join-Path $wsRoot 'Cargo.toml'
$metadata = cargo metadata --manifest-path $manifest --format-version 1 --no-deps --locked | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$version = ($metadata.packages | Where-Object name -eq 'flopr_editor').version
$bins = @('--bin', 'flopr_editor', '--bin', 'flopr_player', '--bin', 'flopr_mcp')
$previousVersion = $env:FLOPR_SETUP_VERSION
$previousAppKey = $env:FLOPR_SETUP_APP_KEY
if ($Setup) {
    $bins += @('--bin', 'flopr_setup', '--bin', 'flopr_installer')
    if ($releaseTarget -ne 'x86_64-pc-windows-msvc') {
        throw 'The Windows installer requires the x86_64-pc-windows-msvc Rust target.'
    }
    $env:FLOPR_SETUP_VERSION = $version
    $env:FLOPR_SETUP_APP_KEY = '{09A399E7-E5D9-4558-8BFD-09A3BFB4F897}_is1'
}
try {
    cargo build --manifest-path $manifest --release --locked @bins
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
} finally {
    $env:FLOPR_SETUP_VERSION = $previousVersion
    $env:FLOPR_SETUP_APP_KEY = $previousAppKey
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

$releaseDir = Join-Path $metadata.target_directory "release"
if ($env:CARGO_BUILD_TARGET) {
    $releaseDir = Join-Path $metadata.target_directory "$env:CARGO_BUILD_TARGET\release"
}
Copy-Executable (Join-Path $releaseDir "flopr_editor.exe") (Join-Path $distDir "Flopr.exe")
Copy-Executable (Join-Path $releaseDir "flopr_player.exe") (Join-Path $distDir "flopr_player.exe")
Copy-Executable (Join-Path $releaseDir "flopr_mcp.exe") (Join-Path $distDir "flopr_mcp.exe")

$projectsSrc = Join-Path $PSScriptRoot "..\projects"
$projectsDst = Join-Path $distDir "projects"
if (Test-Path $projectsDst) {
    $resolvedProjects = (Resolve-Path -LiteralPath $projectsDst).Path
    $resolvedDist = (Resolve-Path -LiteralPath $distDir).Path
    if (-not $resolvedProjects.StartsWith("$resolvedDist\", [StringComparison]::OrdinalIgnoreCase) -or
        ((Get-Item -LiteralPath $projectsDst -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Unexpected demo output path: $resolvedProjects"
    }
    Remove-Item -LiteralPath $resolvedProjects -Recurse -Force
}
if (Test-Path $projectsSrc) {
    New-Item -ItemType Directory -Force -Path $projectsDst | Out-Null
    Get-ChildItem -LiteralPath $projectsSrc -Directory | ForEach-Object {
        $dstProject = Join-Path $projectsDst $_.Name
        Copy-Item -Recurse -Force $_.FullName $dstProject
        $tmpDir = Join-Path $dstProject ".flopr_tmp"
        if (Test-Path $tmpDir) {
            Remove-Item -LiteralPath $tmpDir -Recurse -Force
        }
    }
}

foreach ($doc in @("LICENSE", "README.md", "README.ru.md")) {
    $docSrc = Join-Path $wsRoot $doc
    if (Test-Path $docSrc) {
        Copy-Item -Force $docSrc (Join-Path $distDir $doc)
    }
}

Write-Host "[OK] Release bundle ready at $distDir"

if ($Setup) {
    Copy-Executable (Join-Path $releaseDir 'flopr_setup.exe') (Join-Path $distDir 'flopr_setup.exe')
    foreach ($skill in @('flopr-engine', 'flopr-engine-dev')) {
        $source = Join-Path $wsRoot "skills\$skill"
        $destination = Join-Path $distDir "skills\$skill"
        New-Item -ItemType Directory -Force -Path $destination | Out-Null
        Copy-Item -Path (Join-Path $source '*') -Destination $destination -Force -Recurse
    }
    $setupStage = Join-Path $metadata.target_directory 'flopr-setup'
    New-Item -ItemType Directory -Force -Path $setupStage | Out-Null
    $setupName = "Flopr-v$version-windows-x86_64-setup.exe"
    $stub = Join-Path $releaseDir 'flopr_installer.exe'
    $package = Join-Path $setupStage $setupName
    $packLog = Join-Path $setupStage 'pack-error.txt'

    [IO.File]::Delete($packLog)
    Write-Host "[INFO] Packaging the native Flopr installer"
    $packArgs = @('--pack') + (@((Resolve-Path -LiteralPath $distDir).Path, $package, $packLog) |
        ForEach-Object { '"' + $_ + '"' })
    $pack = Start-Process -FilePath $stub -ArgumentList $packArgs -WindowStyle Hidden -Wait -PassThru
    if ($pack.ExitCode -ne 0) {
        if (Test-Path -LiteralPath $packLog) { throw (Get-Content -LiteralPath $packLog -Raw) }
        throw "Installer packaging failed with exit code $($pack.ExitCode)."
    }

    $destination = Join-Path (Split-Path $distDir -Parent) $setupName
    Copy-Executable $package $destination
    Write-Host "[OK] Flopr installer ready at $destination"
}
