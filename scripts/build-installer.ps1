<#
.SYNOPSIS
    Builds the Inno Setup installer executable (.exe) for Yomu on Windows.
.PARAMETER OutDir
    Output directory for the compiled installer (defaults to 'dist').
#>
param (
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$rootDir = (Get-Item $PSScriptRoot).Parent.FullName

# 1. Extract version from Cargo.toml
$cargoToml = Get-Content (Join-Path $rootDir "Cargo.toml") -Raw
if ($cargoToml -match 'version\s*=\s*"([^"]+)"') {
    $version = $matches[1]
} else {
    $version = "0.1.0"
}

# 2. Ensure fxc.exe is on PATH for GPUI shader compilation
if (-not (Get-Command "fxc.exe" -ErrorAction SilentlyContinue)) {
    $fxc = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "fxc.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match "\\x64\\fxc\.exe$" } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if ($fxc) {
        $env:PATH = "$($fxc.DirectoryName);$env:PATH"
        Write-Host "Windows SDK fxc.exe added to PATH: $($fxc.DirectoryName)"
    }
}

# 3. Compile release binary
Write-Host "Building Yomu v$version (yomu-app) in Release mode (opt-level=3, LTO)..."
Push-Location $rootDir
try {
    cargo build --release -p yomu-app
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to build yomu-app in release mode."
    }
} finally {
    Pop-Location
}

# 4. Locate ISCC.exe (Inno Setup Compiler)
$isccCandidates = @(
    "ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\InnoSetup\ISCC.exe",
    "C:\Program Files\Inno Setup 7\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 7\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
)

$isccPath = $null
foreach ($candidate in $isccCandidates) {
    if (Get-Command $candidate -ErrorAction SilentlyContinue) {
        $isccPath = $candidate
        break
    }
    if (Test-Path $candidate) {
        $isccPath = $candidate
        break
    }
}

if (-not $isccPath) {
    throw "Inno Setup Compiler (ISCC.exe) not found. Install Inno Setup 6+ or run via CI."
}

# 5. Compile Installer
$distDir = Join-Path $rootDir $OutDir
if (-not (Test-Path $distDir)) {
    New-Item -ItemType Directory -Path $distDir -Force | Out-Null
}

$issScript = Join-Path $rootDir "scripts\installer.iss"
Write-Host "Compiling installer with Inno Setup ($isccPath)..."
& $isccPath "/DMyAppVersion=$version" "/O$distDir" $issScript

if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup compilation failed."
}

$installerExe = Join-Path $distDir "yomu-v$version-windows-x86_64-setup.exe"
if (Test-Path $installerExe) {
    Write-Host "Computing SHA256 checksum..."
    $hash = (Get-FileHash -Path $installerExe -Algorithm SHA256).Hash.ToLower()
    $hashFile = "$installerExe.sha256"
    Set-Content -Path $hashFile -Value "$hash  $(Split-Path -Leaf $installerExe)"
    Write-Host "`n==============================================="
    Write-Host "Installer built successfully!"
    Write-Host "File:   $installerExe"
    Write-Host "SHA256: $hash"
    Write-Host "===============================================`n"
}
