# Installs or updates Vixi Memory on Windows: downloads the program, checks it, and runs `vixi-memory setup`.
# irm https://raw.githubusercontent.com/AradHajari/vixi-memory/main/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    # The PowerShell of Windows 10 does not offer TLS 1.2 by itself, and GitHub wants it.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $releases = @($env:VIXI_MEMORY_RELEASES, $env:NIGHTBOOK_RELEASES, 'https://github.com/AradHajari/vixi-memory/releases/latest/download').Where({ $_ })[0]
    $releases = $releases.TrimEnd('/', '\')
    $folder = @($env:VIXI_MEMORY_FOLDER, $env:NIGHTBOOK_FOLDER, "$env:LOCALAPPDATA\Programs\vixi-memory").Where({ $_ })[0]
    $folder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($folder)
    $machine = if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') { 'aarch64' } else { 'x86_64' }
    $file = "vixi-memory-$machine-pc-windows-msvc.zip"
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
        $program = "$folder\vixi-memory.exe"
        $id = [Guid]::NewGuid()
        # Windows lets a running program and its libraries be renamed, not replaced. AI apps may be running the old one.
        function Update-File($source, $folder, $name) {
            $new = "vixi-memory-$id-$name.new"
            $old = "vixi-memory-$id-$name.old"
            # Into the folder first: if that fails, the old one is still in its place.
            Copy-Item "$work\out\$source" "$folder\$new"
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
        function Update-Program($folder, $name) {
            Get-ChildItem $folder | Where-Object Name -Match '^(vixi-memory|nightbook)-[0-9a-f-]{36}-.+\.old$' | Remove-Item -ErrorAction SilentlyContinue
            # Microsoft's C++ runtime comes first: the old program runs with the new one too, but not the other way round.
            Get-ChildItem "$work\out\*.dll" | ForEach-Object { Update-File $_.Name $folder $_.Name }
            Update-File 'vixi-memory.exe' $folder $name
        }
        Update-Program $folder 'vixi-memory.exe'
        # Until version 0.2 it was called Nightbook. Chats that are open, and settings that still say so, go on with this one.
        foreach ($former in @($folder, "$env:LOCALAPPDATA\Programs\Nightbook")) {
            if (Test-Path "$former\nightbook.exe") { Update-Program $former 'nightbook.exe' }
        }

        $first = Get-Command vixi-memory -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        $path = [Environment]::GetEnvironmentVariable('Path', 'User')
        $isNewPath = ($path -split ';') -notcontains $folder
        if ($isNewPath) {
            [Environment]::SetEnvironmentVariable('Path', "$($path -replace ';+$');$folder".TrimStart(';'), 'User')
            $env:Path += ";$folder"
        }
        Write-Host "Installed $(& $program --version) in $folder."
        if ($isNewPath) { Write-Host 'To type "vixi-memory" in a terminal that is already open, open it again first.' }
        if ($first -and $first.Source -ne $program) {
            Write-Host "Another program called vixi-memory comes first in your PATH: $($first.Source)"
            Write-Host "Remove it, or put $folder before its folder. Until then, type $program instead."
        }
        & $program setup
    }
    finally {
        $client.Dispose()
        Remove-Item $work -Recurse -Force
    }
}
