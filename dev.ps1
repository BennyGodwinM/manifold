# Build helper. Usage:  .\dev.ps1 test | lint | run [args] | shot <file.png> | brand | deny | site
#
#   test    cargo test --workspace
#   lint    format check, then clippy with warnings as errors
#   run     starts Manifold; extra arguments go to the program
#   shot    renders the window to a picture and exits (manifold --shot <file>)
#   brand   regenerates the logo PNG and ICO files from the SVG sources
#   deny    licence, advisory, duplicate and source checks (needs cargo-deny)
#   site    checks the guide site in docs/ (links, well-formedness, contrast)
param(
    [string]$cmd = "run",
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$rest
)

# With the gnullvm toolchain and no .cargo\config.toml, link with the LLD that ships
# inside Rust, so no Visual Studio, MinGW or clang installation is needed.
if (((rustc -vV) -match "host: x86_64-pc-windows-gnullvm") -and
    -not (Test-Path "$PSScriptRoot\.cargo\config.toml") -and
    -not $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER) {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = "rust-lld"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS =
        "-C linker-flavor=ld.lld -C link-self-contained=yes"
}

# A relative picture path means relative to where you are, not to the project.
if ($cmd -eq "shot") {
    if (-not $rest) { Write-Host "Usage: .\dev.ps1 shot <file.png>"; exit 2 }
    $rest[0] = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($rest[0])
}

$code = 0
Push-Location $PSScriptRoot
try {
    switch ($cmd) {
        "test"  { cargo test --workspace @rest }
        "lint"  {
            cargo fmt --all --check
            if ($LASTEXITCODE -eq 0) {
                cargo clippy --workspace --all-targets -- -D warnings
            }
        }
        "run"   { cargo run -p mf-app -- @rest }
        "shot"  { cargo run -p mf-app -- --shot @rest }
        "brand" { cargo run --manifest-path tools/brandgen/Cargo.toml --release }
        "deny"  { cargo deny check -W unmaintained @rest }
        "site"  { & "$PSScriptRoot\tools\check-site.ps1" }
        default {
            Write-Host "Usage: .\dev.ps1 test | lint | run [args] | shot <file.png> | brand | deny | site"
            exit 2
        }
    }
    $code = $LASTEXITCODE
}
finally {
    Pop-Location
}
exit $code
