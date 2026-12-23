<#
.SYNOPSIS
  Creates the Windows import libraries that the Rust windows-gnullvm toolchain does not ship.

.DESCRIPTION
  rustup's gnullvm toolchain has import libraries for kernel32, user32 and a few others only.
  Crates that declare `#[link(name = "gdi32", kind = "dylib")]` (clipboard-win, used for copy
  and paste) then fail to link. This script builds the missing libraries from the export tables
  of the DLLs installed with Windows, using only the Rust toolchain's own LLVM tools:

      rustup component add llvm-tools
      powershell -ExecutionPolicy Bypass -File tools\make-import-libs.ps1

  Nothing is downloaded. The output goes to tools\implib\<target>\ (not for version control);
  crates\mf-app\build.rs adds that folder to the link search path and stops the build with this
  command in the message if a library is missing. Run it again after deleting the folder.
#>
[CmdletBinding()]
param(
    [ValidateSet('x86_64-pc-windows-gnullvm', 'aarch64-pc-windows-gnullvm')]
    [string]$Target = 'x86_64-pc-windows-gnullvm',
    # Keep in step with NEEDED in crates\mf-app\build.rs.
    [string[]]$Libraries = @('shell32', 'gdi32', 'advapi32')
)

$ErrorActionPreference = 'Stop'

$sysroot = (& rustc --print sysroot).Trim()
$hostTriple = ((& rustc -vV) | Where-Object { $_ -like 'host:*' }) -replace 'host:\s*', ''
$bin = Join-Path $sysroot "lib\rustlib\$hostTriple\bin"
foreach ($tool in 'llvm-ar.exe', 'llvm-readobj.exe') {
    if (-not (Test-Path (Join-Path $bin $tool))) {
        throw "$tool not found in $bin. Run: rustup component add llvm-tools"
    }
}

$machine = @{ 'x86_64-pc-windows-gnullvm' = 'i386:x86-64'; 'aarch64-pc-windows-gnullvm' = 'arm64' }[$Target]
$out = Join-Path $PSScriptRoot "implib\$Target"
$work = Join-Path ([IO.Path]::GetTempPath()) ("mf-implib-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $out, $work | Out-Null

try {
    # llvm-ar behaves as llvm-dlltool when it is started under that name.
    $dlltool = Join-Path $work 'llvm-dlltool.exe'
    Copy-Item (Join-Path $bin 'llvm-ar.exe') $dlltool
    # The tools load libLLVM from the toolchain's folders.
    $env:PATH = "$bin;$(Join-Path $sysroot 'bin');$env:PATH"

    foreach ($name in $Libraries) {
        $dll = Join-Path $env:SystemRoot "System32\$name.dll"
        if (-not (Test-Path $dll)) { throw "$dll does not exist" }
        $exports = & (Join-Path $bin 'llvm-readobj.exe') --coff-exports $dll |
            ForEach-Object { if ($_ -match '^\s*Name:\s*(\S+)\s*$') { $Matches[1] } } |
            Sort-Object -Unique
        if (-not $exports) { throw "no exports read from $dll" }
        $def = Join-Path $work "$name.def"
        (@("LIBRARY $name.dll", 'EXPORTS') + $exports) | Set-Content -Path $def -Encoding ascii
        $library = Join-Path $out "lib$name.a"
        & $dlltool -m $machine -d $def -D "$name.dll" -l $library
        if ($LASTEXITCODE -ne 0) { throw "llvm-dlltool failed for $name" }
        Write-Host ("{0}: {1} exports -> {2}" -f $name, @($exports).Count, $library)
    }
    Set-Content -Path (Join-Path $PSScriptRoot 'implib\.gitignore') -Value '*' -Encoding ascii
}
finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
