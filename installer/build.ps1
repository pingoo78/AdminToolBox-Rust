# This file is part of AdminToolBox.
# Copyright (C) 2026 Alexandre ARMENIAN
#
# AdminToolBox is free software: you can redistribute it and/or modify it under the terms of
# the GNU General Public License as published by the Free Software Foundation, either version 3
# of the License, or (at your option) any later version.
#
# AdminToolBox is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
# without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
# See the GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License along with this program.
# If not, see <https://www.gnu.org/licenses/>.

<#
.SYNOPSIS
    Compile AdminToolBox (Rust) puis génère son installateur MSI.
.DESCRIPTION
    cargo build --release --locked (x64), puis wix build. Nécessite Rust (MSVC), WiX v5 et
    l'extension WixToolset.UI.wixext 5.0.2. CARGO_TARGET_DIR est respecté.
    Sortie : installer\AdminToolBox-Rust-<version>-win-x64.msi
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Invoke-Native {
    param(
        [Parameter(Mandatory)] [string] $Command,
        [Parameter(Mandatory)] [string[]] $Arguments
    )
    Get-Command $Command -CommandType Application | Out-Null
    # Windows PowerShell 5.1 transforme en erreur la sortie stderr (progression de cargo) quand
    # elle est redirigée : seul le code de retour fait foi.
    $ErrorActionPreference = 'Continue'
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Command a échoué (code $LASTEXITCODE)."
    }
}

$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'

# Version lue dans la section [workspace.package] de Cargo.toml.
$manifest = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw -Encoding UTF8
$match = [regex]::Match($manifest, '(?ms)^\[workspace\.package\][^\r\n]*\r?\n(?:(?!\[)[^\n]*\n)*?version\s*=\s*"([^"]+)"')
if (-not $match.Success) {
    throw 'Version introuvable dans la section [workspace.package] de Cargo.toml.'
}
$version = $match.Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version « $version » non prise en charge par MSI : le format x.y.z est attendu."
}

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
# Un chemin relatif est résolu depuis la racine du projet, comme le fait cargo ci-dessous.
$targetDir = [IO.Path]::Combine($root, $targetDir)
$exe = [IO.Path]::Combine($targetDir, $target, 'release', 'AdminToolBox.exe')
$msi = Join-Path $PSScriptRoot "AdminToolBox-Rust-$version-win-x64.msi"

Push-Location -LiteralPath $root
try {
    # Les messages de panique embarquent les chemins des sources : le dossier personnel est masqué.
    # Ces options s'ajoutent à celles de .cargo\config.toml.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $remap = "target.$target.rustflags=['--remap-path-prefix=$cargoHome=cargo', '--remap-path-prefix=$root=src']"
    Invoke-Native cargo @('build', '--release', '--locked', '--target', $target, '--config', $remap)
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "Exécutable introuvable : $exe"
    }

    Invoke-Native wix @(
        'build', (Join-Path $PSScriptRoot 'AdminToolBox.wxs'),
        '-arch', 'x64',
        '-ext', 'WixToolset.UI.wixext/5.0.2',
        '-d', "Version=$version",
        '-d', "ExePath=$exe",
        '-out', $msi
    )
}
finally {
    Pop-Location
}

Write-Host "Installateur généré : $msi"
