# Installs or updates Nightbook on Windows: downloads the program, checks it, and runs `nightbook setup`.
# irm https://raw.githubusercontent.com/AradHajari/nightbook/main/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    # The PowerShell of Windows 10 does not offer TLS 1.2 by itself, and GitHub wants it.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $releases = if ($env:NIGHTBOOK_RELEASES) { $env:NIGHTBOOK_RELEASES } else { 'https://github.com/AradHajari/nightbook/releases/latest/download' }
    $releases = $releases.TrimEnd('/', '\')
    $folder = if ($env:NIGHTBOOK_FOLDER) { $env:NIGHTBOOK_FOLDER } else { "$env:LOCALAPPDATA\Programs\Nightbook" }
    $folder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($folder)
    $machine = if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') { 'aarch64' } else { 'x86_64' }
    $file = "nightbook-$machine-pc-windows-msvc.zip"
    $work = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid()))
    $client = [Net.WebClient]::new()
    try {
        $client.DownloadFile("$releases/$file", "$work\$file")
        $client.DownloadFile("$releases/SHA256SUMS", "$work\SHA256SUMS")
        $match = Select-String -Path "$work\SHA256SUMS" -Pattern " $([regex]::Escape($file))$" | Select-Object -First 1
        $expected = if ($match) { $match.Line.Split(' ')[0] }
        $sha = [Security.Cryptography.SHA256]::Create()
        $stream = [IO.File]::OpenRead("$work\$file")
        try { $actual = [BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-' } finally { $stream.Dispose(); $sha.Dispose() }
        if (-not $expected -or $actual -ne $expected) { throw "$file is not what was released." }
        Expand-Archive "$work\$file" "$work\out"

        New-Item -ItemType Directory -Force $folder | Out-Null
        $program = "$folder\nightbook.exe"
        $id = [Guid]::NewGuid()
        Get-ChildItem $folder | Where-Object Name -Match '^nightbook-[0-9a-f-]{36}-.+\.old$' | Remove-Item -ErrorAction SilentlyContinue
        # Windows lets a running program and its libraries be renamed, not replaced. Agents may be running the old one.
        function Update-File($name) {
            $new = "nightbook-$id-$name.new"
            $old = "nightbook-$id-$name.old"
            # Into the folder first: if that fails, the old one is still in its place.
            Move-Item "$work\out\$name" "$folder\$new"
            $isUpdate = Test-Path "$folder\$name"
            try {
                if ($isUpdate) { Rename-Item "$folder\$name" $old }
                Rename-Item "$folder\$new" $name
            }
            catch {
                if ($isUpdate -and -not (Test-Path "$folder\$name")) { Rename-Item "$folder\$old" $name }
                Remove-Item "$folder\$new"
                throw
            }
        }
        # Microsoft's C++ runtime comes first: the old program runs with the new one too, but not the other way round.
        Get-ChildItem "$work\out\*.dll" | ForEach-Object { Update-File $_.Name }
        Update-File 'nightbook.exe'

        $path = [Environment]::GetEnvironmentVariable('Path', 'User')
        if (($path -split ';') -notcontains $folder) {
            [Environment]::SetEnvironmentVariable('Path', "$($path -replace ';+$');$folder".TrimStart(';'), 'User')
            $env:Path += ";$folder"
        }
        Write-Host "Installed $(& $program --version) in $folder."
        & $program setup
    }
    finally {
        $client.Dispose()
        Remove-Item $work -Recurse -Force
    }
}
