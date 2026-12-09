# Download the headless OBS runtime published by libobs-builds, and optionally
# merge obs-browser plus CEF from the official OBS zip of the same version.
param(
    [string]$Version = "32.1.0",
    [switch]$WithBrowser,
    [switch]$Force
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$Root = Split-Path -Parent $PSScriptRoot
$Dest = Join-Path $Root "obs-dist\$Version"
$Cache = Join-Path $Root "obs-dist\cache"
New-Item -ItemType Directory -Force -Path $Cache | Out-Null

$ExpectedBuildSha = ""
$ExpectedOfficialSha = ""
if ($Version -eq "32.1.0") {
    $ExpectedBuildSha = "ddf0f46f5a62d42f23703859d6237789eb2b7e2131a019f408fb45d983eb4b75"
    $ExpectedOfficialSha = "7c742f250dc1355ca4a7ccfbcd07a1b63f53ea46f4e052bce2426d8d324ee90d"
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToLowerInvariant()
}

function Assert-Sha256([string]$Path, [string]$Expected) {
    $actual = Get-Sha256 $Path
    if ($actual -ne $Expected.ToLowerInvariant()) {
        throw "Checksum mismatch for $Path`n  expected $Expected`n  actual   $actual"
    }
}

function Find-SevenZip {
    $cmd = Get-Command 7z -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidate = "C:\Program Files\7-Zip\7z.exe"
    if (Test-Path $candidate) { return $candidate }
    throw "7z was not found. Install 7-Zip and retry."
}

function Save-Url([string]$Url, [string]$Destination) {
    Write-Host "Downloading $Url"
    & curl.exe -L --fail --retry 3 --retry-delay 2 -o $Destination $Url
    if ($LASTEXITCODE -ne 0) { throw "Download failed: $Url" }
}

$Seven = Find-SevenZip
$Archive = Join-Path $Cache "obs-build-$Version.7z"
$ShaFile = Join-Path $Cache "obs-build-$Version.sha256"
$HasRuntime = Test-Path (Join-Path $Dest "obs.dll")

if (-not $HasRuntime -or $Force) {
    Save-Url "https://github.com/libobs-rs/libobs-builds/releases/download/obs-build-$Version/obs-build.7z" $Archive
    Save-Url "https://github.com/libobs-rs/libobs-builds/releases/download/obs-build-$Version/obs-build.sha256" $ShaFile
    $published = ((Get-Content -Raw $ShaFile) -replace '\s', '').Substring(0, 64)
    Assert-Sha256 $Archive $published
    if ($ExpectedBuildSha) { Assert-Sha256 $Archive $ExpectedBuildSha }
    if (Test-Path $Dest) { Remove-Item -Recurse -Force $Dest }
    New-Item -ItemType Directory -Force -Path $Dest | Out-Null
    & $Seven x -y "-o$Dest" $Archive | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Failed to extract $Archive" }
    Set-Content -Path (Join-Path $Dest ".version") -Value $Version
    Write-Host "Extracted headless OBS $Version to $Dest"
} else {
    Write-Host "Headless OBS $Version already present at $Dest"
}

$BrowserDll = Join-Path $Dest "obs-plugins\64bit\obs-browser.dll"
if ($WithBrowser -and ((-not (Test-Path $BrowserDll)) -or $Force)) {
    if (-not $ExpectedOfficialSha) {
        throw "No pinned checksum for the official OBS $Version zip. Add one before merging the browser plugin."
    }
    $Official = Join-Path $Cache "OBS-Studio-$Version-Windows-x64.zip"
    if ((-not (Test-Path $Official)) -or $Force) {
        Save-Url "https://github.com/obsproject/obs-studio/releases/download/$Version/OBS-Studio-$Version-Windows-x64.zip" $Official
    }
    Assert-Sha256 $Official $ExpectedOfficialSha
    $Stage = Join-Path $Cache "official-$Version"
    if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
    New-Item -ItemType Directory -Force -Path $Stage | Out-Null
    & $Seven x -y "-o$Stage" $Official `
        "obs-plugins/64bit/obs-browser.dll" `
        "obs-plugins/64bit/obs-browser-page.exe" `
        "obs-plugins/64bit/libcef.dll" `
        "obs-plugins/64bit/chrome_elf.dll" `
        "obs-plugins/64bit/chrome_100_percent.pak" `
        "obs-plugins/64bit/chrome_200_percent.pak" `
        "obs-plugins/64bit/resources.pak" `
        "obs-plugins/64bit/v8_context_snapshot.bin" `
        "obs-plugins/64bit/locales" `
        "data/obs-plugins/obs-browser" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Failed to extract browser files from $Official" }

    $PluginDest = Join-Path $Dest "obs-plugins\64bit"
    New-Item -ItemType Directory -Force -Path $PluginDest | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $Dest "data\obs-plugins") | Out-Null
    foreach ($name in @(
        "obs-browser.dll", "obs-browser-page.exe", "libcef.dll", "chrome_elf.dll",
        "chrome_100_percent.pak", "chrome_200_percent.pak", "resources.pak", "v8_context_snapshot.bin"
    )) {
        Copy-Item -Force (Join-Path $Stage "obs-plugins\64bit\$name") (Join-Path $PluginDest $name)
    }
    $LocalesDest = Join-Path $PluginDest "locales"
    if (Test-Path $LocalesDest) { Remove-Item -Recurse -Force $LocalesDest }
    Copy-Item -Recurse -Force (Join-Path $Stage "obs-plugins\64bit\locales") $LocalesDest
    $DataDest = Join-Path $Dest "data\obs-plugins\obs-browser"
    if (Test-Path $DataDest) { Remove-Item -Recurse -Force $DataDest }
    Copy-Item -Recurse -Force (Join-Path $Stage "data\obs-plugins\obs-browser") $DataDest
    & $Seven x -y "-o$Stage" $Official `
        "bin/64bit/obs-frontend-api.dll" `
        "bin/64bit/Qt6Core.dll" `
        "bin/64bit/Qt6Gui.dll" `
        "bin/64bit/Qt6Widgets.dll" `
        "bin/64bit/Qt6Network.dll" `
        "bin/64bit/Qt6Svg.dll" `
        "bin/64bit/Qt6Xml.dll" `
        "bin/64bit/platforms" `
        "bin/64bit/imageformats" `
        "bin/64bit/iconengines" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Failed to extract Qt libraries required by obs-browser" }
    Copy-Item -Force (Join-Path $Stage "bin\64bit\obs-frontend-api.dll") $Dest
    Copy-Item -Force (Join-Path $Stage "bin\64bit\Qt6*.dll") $Dest
    foreach ($dir in @("platforms", "imageformats", "iconengines")) {
        $from = Join-Path $Stage "bin\64bit\$dir"
        $to = Join-Path $Dest $dir
        New-Item -ItemType Directory -Force -Path $to | Out-Null
        Copy-Item -Force (Join-Path $from "*") $to
    }
    foreach ($name in @(
        "libcef.dll", "chrome_elf.dll", "icudtl.dat", "resources.pak",
        "chrome_100_percent.pak", "chrome_200_percent.pak", "v8_context_snapshot.bin"
    )) {
        $linked = Join-Path $Dest $name
        if (-not (Test-Path $linked)) {
            New-Item -ItemType HardLink -Path $linked -Target (Join-Path $PluginDest $name) | Out-Null
        }
    }
    $localesLink = Join-Path $Dest "locales"
    if (-not (Test-Path $localesLink)) {
        New-Item -ItemType Junction -Path $localesLink -Target (Join-Path $PluginDest "locales") | Out-Null
    }
    Write-Host "Merged obs-browser, CEF, and the Qt libraries it imports into $Dest"
} elseif ($WithBrowser) {
    Write-Host "obs-browser is already merged into $Dest"
}
