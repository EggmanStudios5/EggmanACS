<#
.SYNOPSIS
    Eggman Access installer for Windows 10/11 (PowerShell).
.DESCRIPTION
    Supports Docker (Docker Desktop / Compose v2 or plain docker fallback)
    and native Windows builds from source (Node.js + Rust/Cargo).
.EXAMPLE
    .\scripts\install.ps1
.EXAMPLE
    .\scripts\install.ps1 -Mode Docker -Port 8000
.EXAMPLE
    .\scripts\install.ps1 -Mode Source
.EXAMPLE
    .\scripts\install.ps1 -Mode Run -Port 8080
#>
[CmdletBinding()]
param(
    [ValidateSet("Auto", "Docker", "Source", "Run")]
    [string]$Mode = "Auto",

    [int]$Port = 8000
)

$ErrorActionPreference = "Stop"
$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

function Test-CommandExists {
    param([string]$Name)
    return [bool](Get-Command $Name -ErrorAction SilentlyContinue)
}

function Invoke-DockerInstall {
    if (-not (Test-CommandExists "docker")) {
        Write-Error "Docker is not installed or not in PATH. Install Docker Desktop (see docs/install-windows.md) or run with -Mode Source."
        exit 1
    }

    Push-Location $RootDir
    try {
        Write-Host "[Eggman Access] Starting Docker deployment on port $Port..." -ForegroundColor Cyan
        $env:EGGMAN_PORT = "$Port"

        $composeOk = $false
        try {
            docker compose version *> $null
            if ($LASTEXITCODE -eq 0) { $composeOk = $true }
        } catch {
            $composeOk = $false
        }

        if ($composeOk) {
            docker compose up -d --build
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        } else {
            Write-Host "[Eggman Access] Docker Compose plugin not detected; falling back to plain docker build & run." -ForegroundColor Yellow
            docker build -t eggman-access .
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            docker volume create eggman_data | Out-Null
            docker rm -f eggman-access *> $null
            docker run -d `
                --name eggman-access `
                --restart unless-stopped `
                -p "${Port}:8080" `
                -v eggman_data:/data `
                -e BIND_ADDR="0.0.0.0:8080" `
                -e DATABASE_URL="sqlite:/data/eggman-access.db" `
                -e RUST_LOG="info" `
                eggman-access
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        }

        Write-Host ""
        Write-Host "Eggman Access is starting on http://localhost:$Port" -ForegroundColor Green
        Write-Host "Health check: Invoke-RestMethod http://localhost:$Port/api/v1/health"
    } finally {
        Pop-Location
    }
}

function Invoke-SourceBuild {
    $missing = $false
    if (-not (Test-CommandExists "node") -or -not (Test-CommandExists "npm")) {
        Write-Host "Error: Node.js (>= 20) and npm are required. Install via: winget install OpenJS.NodeJS.LTS" -ForegroundColor Red
        $missing = $true
    }
    if (-not (Test-CommandExists "cargo")) {
        Write-Host "Error: Rust & Cargo are required. Install via: winget install Rustlang.Rustup" -ForegroundColor Red
        $missing = $true
    }
    if ($missing) {
        Write-Host "See docs/install-windows.md for full prerequisites." -ForegroundColor Yellow
        exit 1
    }

    Write-Host "[1/3] Building static frontend (frontend/dist)..." -ForegroundColor Cyan
    Push-Location (Join-Path $RootDir "frontend")
    try {
        npm ci
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        npm run build
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }

    Write-Host "[2/3] Building single-binary Rust server (with embedded frontend)..." -ForegroundColor Cyan
    Push-Location (Join-Path $RootDir "backend")
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }

    Write-Host "[3/3] Preparing data directory..." -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path (Join-Path $RootDir "backend\data") | Out-Null

    $BinaryPath = Join-Path $RootDir "backend\target\release\eggman-access-backend.exe"
    Write-Host ""
    Write-Host "Build complete: $BinaryPath" -ForegroundColor Green
}

if ($Mode -eq "Auto") {
    if (Test-CommandExists "docker") {
        $Mode = "Docker"
    } else {
        $Mode = "Source"
    }
}

switch ($Mode) {
    "Docker" {
        Invoke-DockerInstall
    }
    "Source" {
        Invoke-SourceBuild
        Write-Host "Run the server with:"
        Write-Host "  cd `"$RootDir\backend`"; .\target\release\eggman-access-backend.exe"
        Write-Host "Then open http://localhost:8080"
    }
    "Run" {
        Invoke-SourceBuild
        Push-Location (Join-Path $RootDir "backend")
        try {
            $env:BIND_ADDR = "0.0.0.0:$Port"
            Write-Host "Launching Eggman Access on http://localhost:$Port ..." -ForegroundColor Green
            & .\target\release\eggman-access-backend.exe
        } finally {
            Pop-Location
        }
    }
}
