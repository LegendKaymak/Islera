# Builds the exe and packs the ZIP into dist. Without -Shared it is portable:
# settings stay beside the exe. With it they lie where Windows keeps them.
param([switch]$Shared, [ValidateSet('x86_64-pc-windows-gnu','x86_64-pc-windows-msvc')][string]$Target)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$options = @('build', '--locked', '--release', '-p', 'islera')
if ($Target) { $options += @('--target', $Target) }
elseif ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { throw 'Use -Target x86_64-pc-windows-gnu for a cross build.' }
cargo @options
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Cannot locate the target directory.' }
$targetDir = $metadata.target_directory
if ($Target) { $targetDir = Join-Path $targetDir $Target }
$exe = Join-Path $targetDir 'release/islera.exe'
if (!(Test-Path $exe -PathType Leaf)) { throw 'No Windows executable produced.' }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dir = "dist/Islera-$version"
$zip = if ($Shared) { "$dir.zip" } else { "$dir-portable.zip" }
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item $dir -ItemType Directory -Force | Out-Null
Copy-Item $exe, LICENSE, CHANGELOG.md, THIRD_PARTY_NOTICES.md, COMPONENT_MAP.md, README.md, README.tr.md, TESTING.md $dir
if ($Shared) {
    Compress-Archive $dir $zip -Force
} else {
    Set-Content "$dir/portable.txt" 'This file keeps the settings in the folder "data" beside the exe.'
    Compress-Archive "$dir/*" $zip -Force
}
Write-Host $zip
