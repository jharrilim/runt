# Installs runt on Windows: https://josephharrisonlim.com/runt/
#
#   irm https://josephharrisonlim.com/runt/install.ps1 | iex
#
# Downloads the Windows build from runt's GitHub releases, checks it against
# the release's checksums, puts runt.exe in %LOCALAPPDATA%\Programs\runt, and
# adds that folder to your PATH.
#
# Settings, as environment variables:
#   RUNT_VERSION         the release to install, like v0.7.0 (default: the latest)
#   RUNT_INSTALL_DIR     where to put runt.exe
#   RUNT_NO_MODIFY_PATH  set to 1 to leave your PATH alone

function Install-Runt {
    # Everything is inside a function so that these settings don't leak into
    # the session the script is piped into, and so that a download that is
    # cut short does nothing.
    $ErrorActionPreference = 'Stop'
    # The progress bar makes downloads many times slower in Windows PowerShell.
    $ProgressPreference = 'SilentlyContinue'
    # Windows PowerShell 5.1 may default to TLS versions GitHub refuses.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = 'jharrilim/runt'
    # The one Windows build. It also runs on ARM64 Windows, under emulation.
    $target = 'x86_64-pc-windows-msvc'

    $version = $env:RUNT_VERSION
    if (-not $version) {
        # The tag of the newest release, found by following the "latest" redirect.
        $response = Invoke-WebRequest -Uri "https://github.com/$repo/releases/latest" -Method Head -UseBasicParsing
        $final = $response.BaseResponse.ResponseUri                      # Windows PowerShell
        if (-not $final) { $final = $response.BaseResponse.RequestMessage.RequestUri }  # PowerShell 7
        $version = ($final.AbsolutePath -split '/')[-1]
        if ($version -notmatch '^v\d') {
            throw "install.ps1: couldn't work out the latest release of runt."
        }
    }
    if ($version -notmatch '^v') { $version = "v$version" }

    $archive = "runt-$version-$target.zip"
    # RUNT_BASE_URL is for testing against a local copy of a release.
    $base = if ($env:RUNT_BASE_URL) { $env:RUNT_BASE_URL } else { "https://github.com/$repo/releases/download/$version" }
    $installDir = if ($env:RUNT_INSTALL_DIR) { $env:RUNT_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\runt' }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('runt-install-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $zip = Join-Path $tmp $archive
        $sums = Join-Path $tmp 'checksums.txt'

        Write-Host "Downloading runt $version for $target"
        try {
            Invoke-WebRequest -Uri "$base/$archive" -OutFile $zip -UseBasicParsing
        } catch {
            throw "install.ps1: couldn't download $archive. Release $version may not have a Windows build."
        }
        try {
            Invoke-WebRequest -Uri "$base/checksums.txt" -OutFile $sums -UseBasicParsing
        } catch {
            throw "install.ps1: couldn't download the checksums for $version, so the download can't be checked."
        }

        $line = Get-Content $sums | Where-Object { $_ -match (' ' + [regex]::Escape($archive) + '$') } | Select-Object -First 1
        if (-not $line) {
            throw "install.ps1: the checksums for $version don't list $archive."
        }
        $expected = ($line -split '\s+')[0].ToLower()
        $actual = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash.ToLower()
        if ($expected -ne $actual) {
            throw "install.ps1: the download doesn't match its checksum. Expected $expected but got $actual."
        }

        $unpacked = Join-Path $tmp 'unpacked'
        Expand-Archive -Path $zip -DestinationPath $unpacked -Force
        New-Item -ItemType Directory -Path $installDir -Force | Out-Null
        Copy-Item -Path (Join-Path $unpacked 'runt.exe') -Destination (Join-Path $installDir 'runt.exe') -Force
    } finally {
        Remove-Item -Path $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    $exe = Join-Path $installDir 'runt.exe'
    $installed = & $exe --version
    Write-Host "Installed $installed to $exe"

    # Put the folder on the PATH, for this session and for new ones.
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $folders = @()
    if ($userPath) { $folders = $userPath -split ';' | Where-Object { $_ } }
    if ($folders -notcontains $installDir) {
        if ($env:RUNT_NO_MODIFY_PATH) {
            Write-Host ''
            Write-Host "$installDir isn't on your PATH. Add it to run runt from anywhere."
        } else {
            [Environment]::SetEnvironmentVariable('Path', (($folders + $installDir) -join ';'), 'User')
            if (($env:Path -split ';') -notcontains $installDir) {
                $env:Path = "$env:Path;$installDir"
            }
            Write-Host ''
            Write-Host "Added $installDir to your PATH. Other terminals will see it once they are reopened."
        }
    }

    Write-Host ''
    Write-Host 'Commands written in bash need Git for Windows. See https://josephharrisonlim.com/runt/docs/running/#windows'
}

Install-Runt
