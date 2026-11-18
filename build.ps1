# Builds optimized RadialLauncher.exe (.NET 8 Windows x64)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

Write-Host "Building optimized RadialLauncher (.NET 8 Windows x64)..." -ForegroundColor Cyan

# App icon: generate once, reuse forever
$icon = Join-Path $root 'assets\app.ico'
if (-not (Test-Path $icon)) {
    $makeIcon = Join-Path $root 'tools\make-icon.ps1'
    if (Test-Path $makeIcon) { & $makeIcon }
}

$csproj = Join-Path $root 'RadialLauncher.csproj'

# Publish to an isolated output folder. Publishing into the project root can delete
# source assets because the project directory also becomes the publish directory.
$publishDir = Join-Path $root 'bin\publish\win-x64'
New-Item -ItemType Directory -Path $publishDir -Force | Out-Null
dotnet publish $csproj -c Release -r win-x64 --no-self-contained -p:PublishSingleFile=true -o $publishDir

if ($LASTEXITCODE -ne 0) { throw "Build failed ($LASTEXITCODE)" }

# Copy the finished distribution back to the expected launch folder without
# removing files that are also project source assets.
Copy-Item -Path (Join-Path $publishDir '*') -Destination $root -Recurse -Force

# Clean up temporary publish staging directory to keep disk space lean
Remove-Item -Recurse -Force (Join-Path $root 'bin') -ErrorAction SilentlyContinue

# Clean up any stray XML docs or PDBs if generated
Get-ChildItem $root -Filter '*.xml' -File | Where-Object { $_.Name -like 'Microsoft.Web.WebView2*' } | Remove-Item -Force -ErrorAction SilentlyContinue
Get-ChildItem $root -Filter 'RadialLauncher.pdb' -File | Remove-Item -Force -ErrorAction SilentlyContinue

$exePath = Join-Path $root 'RadialLauncher.exe'
$sizeMB = [math]::Round((Get-Item $exePath).Length / 1MB, 2)
Write-Host "Successfully built: $exePath ($sizeMB MB)" -ForegroundColor Green
