# Builds dist\PD3SkinStudio-<version>.zip
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# Keeps folder names of this computer out of the program.
# The separator is character 31, because the paths can contain spaces.
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$PSScriptRoot=.", "--remap-path-prefix=$env:USERPROFILE=~" -join [char]31
cargo build --release --bin PD3SkinStudio --target-dir target\dist
if ($LASTEXITCODE) { exit 1 }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = "dist\PD3SkinStudio"
New-Item -ItemType Directory -Force $out | Out-Null
# Only the program: the license texts are inside it (Licenses in the window).
Copy-Item target\dist\release\PD3SkinStudio.exe $out -Force
Compress-Archive -Path $out -DestinationPath "dist\PD3SkinStudio-$version.zip" -Force
Get-FileHash "dist\PD3SkinStudio-$version.zip", "$out\PD3SkinStudio.exe" | Format-List Path, Hash
