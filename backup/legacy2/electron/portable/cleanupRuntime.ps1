$ErrorActionPreference = 'Stop'
$runtimePattern = '^[a-f0-9]{32}-(32|64|arm64)(-\d+--?\d+)?$'
$result = @{ removed = 0; skipped = 0; failed = 0 }
$rootLock = $null

function Assert-PlainPath {
    param([string]$Path)
    if (([IO.File]::GetAttributes($Path) -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Linked paths are not runtime cleanup targets.'
    }
}

function Assert-PlainDirectoryChain {
    param([string]$Path)
    $directory = [IO.DirectoryInfo]::new($Path)
    while ($null -ne $directory) {
        Assert-PlainPath $directory.FullName
        if (-not $directory.Exists) { throw 'Runtime directory is missing.' }
        $directory = $directory.Parent
    }
}

function Read-RuntimeHash {
    param([string]$Directory)
    $name = [IO.Path]::GetFileName($Directory)
    if ($name -notmatch $runtimePattern) { throw 'Unknown runtime directory.' }
    $marker = [IO.Path]::Combine($Directory, '.complete')
    Assert-PlainPath $marker
    if ([IO.FileInfo]::new($marker).Length -ne 128) { throw 'Invalid completion marker.' }
    $hash = [IO.File]::ReadAllText($marker)
    if ($hash -notmatch '^[a-f0-9]{128}$' -or $hash.Substring(0, 32) -ine $name.Substring(0, 32)) {
        throw 'Runtime identity does not match its completion marker.'
    }
    return $hash
}

function Get-RuntimeTree {
    param([string]$Directory)
    $files = [Collections.Generic.List[string]]::new()
    $directories = [Collections.Generic.List[string]]::new()
    $directories.Add($Directory)
    for ($index = 0; $index -lt $directories.Count; $index++) {
        $parent = $directories[$index]
        Assert-PlainPath $parent
        foreach ($entry in [IO.Directory]::GetFileSystemEntries($parent)) {
            Assert-PlainPath $entry
            if (([IO.File]::GetAttributes($entry) -band [IO.FileAttributes]::Directory) -ne 0) {
                $directories.Add($entry)
            } else {
                $files.Add($entry)
            }
        }
    }
    return @{ files = $files; directories = $directories }
}

try {
    $baseDir = [IO.Path]::GetFullPath($env:BOOKMANAGER_CLEANUP_BASE)
    $exePath = [IO.Path]::GetFullPath($env:BOOKMANAGER_CLEANUP_EXE)
    $runtimeRoot = [IO.Path]::Combine($baseDir, 'BookManagerData', 'runtime')
    $currentDir = [IO.Path]::GetDirectoryName($exePath)
    if ([IO.Path]::GetDirectoryName($currentDir) -ine $runtimeRoot -or [IO.Path]::GetFileName($exePath) -ine 'BookManager.exe') {
        throw 'Current executable is outside the portable runtime root.'
    }
    Assert-PlainDirectoryChain $runtimeRoot
    Assert-PlainPath $currentDir
    Assert-PlainPath $exePath
    $null = Read-RuntimeHash $currentDir

    # This is the same kernel-owned lock used by the NSIS launcher during extraction and launch.
    $lockPath = [IO.Path]::Combine($baseDir, '.BookManager-runtime.lock')
    if ([IO.File]::Exists($lockPath)) { Assert-PlainPath $lockPath }
    try {
        $rootLock = [IO.FileStream]::new($lockPath, [IO.FileMode]::OpenOrCreate,
            [IO.FileAccess]::ReadWrite, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose)
    } catch {
        $result.skipped++
    }

    if ($null -ne $rootLock) {
        foreach ($directory in [IO.Directory]::GetDirectories($runtimeRoot)) {
            if ($directory -ieq $currentDir -or [IO.Path]::GetFileName($directory) -notmatch $runtimePattern) { continue }
            $guards = [Collections.Generic.List[IO.FileStream]]::new()
            try {
                Assert-PlainPath $directory
                $null = Read-RuntimeHash $directory
                # Directly running an extracted EXE can create data here. Never remove that data.
                if ([IO.Directory]::Exists([IO.Path]::Combine($directory, 'BookManagerData')) -or
                    [IO.Directory]::Exists([IO.Path]::Combine($directory, 'data'))) {
                    $result.skipped++
                    continue
                }
                $tree = Get-RuntimeTree $directory
                # Acquire every executable image before removing any file. Read/write access
                # fails for running images; sharing only deletion also prevents new image opens.
                # DLL and native-module guards protect surviving helper processes as well.
                foreach ($file in $tree.files) {
                    if ([IO.Path]::GetExtension($file) -in @('.exe', '.dll', '.node')) {
                        $guards.Add([IO.FileStream]::new($file, [IO.FileMode]::Open,
                            [IO.FileAccess]::ReadWrite, [IO.FileShare]::Delete))
                    }
                }
                $marker = [IO.Path]::Combine($directory, '.complete')
                # Keep the marker until the end so interrupted/locked cleanup can be retried.
                foreach ($file in $tree.files) {
                    if ($file -ine $marker) {
                        Assert-PlainPath $file
                        [IO.File]::Delete($file)
                    }
                }
                foreach ($guard in $guards) { $guard.Dispose() }
                $guards.Clear()
                for ($index = $tree.directories.Count - 1; $index -gt 0; $index--) {
                    Assert-PlainPath $tree.directories[$index]
                    [IO.Directory]::Delete($tree.directories[$index], $false)
                }
                [IO.File]::Delete($marker)
                [IO.Directory]::Delete($directory, $false)
                $result.removed++
            } catch {
                $result.failed++
            } finally {
                foreach ($guard in $guards) { $guard.Dispose() }
            }
        }
    }
} catch {
    $result.failed++
} finally {
    if ($null -ne $rootLock) { $rootLock.Dispose() }
}
$result | ConvertTo-Json -Compress
