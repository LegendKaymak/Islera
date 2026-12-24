# Builds the exe and packs the ZIP into dist. Without -Shared it is portable:
# settings stay beside the exe. With it they lie where Windows keeps them.
param([switch]$Shared)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
cargo build --release -p islera
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dir = "dist\Islera-$version"
$zip = if ($Shared) { "$dir.zip" } else { "$dir-portable.zip" }
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item $dir -ItemType Directory -Force | Out-Null
Copy-Item target\release\islera.exe, LICENSE, THIRD_PARTY_NOTICES.md, COMPONENT_MAP.md, README.md, README.tr.md, TESTING.md $dir
if ($Shared) {
    Compress-Archive $dir $zip -Force
} else {
    Set-Content "$dir\portable.txt" 'This file keeps the settings in the folder "data" beside the exe.'
    Compress-Archive "$dir\*" $zip -Force
}
Write-Host $zip
