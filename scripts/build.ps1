# Builds the plugin into dist\<id>\, the package folder, and dist\<id>.zip, the file you install
# and release. The zip holds the package without its tests. <id> is plugin.json's "id", and the
# component is written under the "module" name plugin.json gives it.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$manifest = Get-Content plugin.json -Raw | ConvertFrom-Json
$id = $manifest.id
$module = $manifest.runtime.module
if (-not $id -or -not $module) { throw 'plugin.json has no "id" or "runtime.module"' }

cargo build --release --target wasm32-unknown-unknown --lib
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$package = Join-Path dist $id
Remove-Item -Recurse -Force $package, "$package.zip" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $package tests) | Out-Null
wasm-tools component new target/wasm32-unknown-unknown/release/mesh_to_panels.wasm -o (Join-Path $package $module)
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item plugin.json $package
# SolidCraft's test cases and their designs (the Rust tests in tests\ stay out).
Copy-Item tests\*.json (Join-Path $package tests)
# Files plugin.json refers to, such as the ribbon icon, go in assets\ and ship in the zip.
if (Test-Path assets) { Copy-Item -Recurse assets $package }

# The zip's paths use `/`, which SolidCraft requires. Compress-Archive in Windows PowerShell 5.1
# writes `\` for files in folders, such as assets\icon.svg, so the zip is written here instead.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$root = (Resolve-Path $package).Path
$zip = [System.IO.Compression.ZipFile]::Open((Join-Path (Resolve-Path dist).Path "$id.zip"), 'Create')
try {
    Get-ChildItem $root -Recurse -File | ForEach-Object {
        $name = $_.FullName.Substring($root.Length + 1).Replace('\', '/')
        if (-not $name.StartsWith('tests/')) {
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $name, 'Optimal')
        }
    }
} finally {
    $zip.Dispose()
}

Write-Output "Built $package\ and $package.zip"
