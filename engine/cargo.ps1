# Runs cargo for the engine: .\cargo.ps1 test
#
# If the portable build tools lie in .build-tools beside the Dust-Browser folder, they are used.
# Their linker makes programs that crash at the start when Control Flow Guard and the static
# runtime are both on, as Dust's .cargo\config.toml has it, so Control Flow Guard is off for them.
# With Microsoft's own build tools installed, this is the same as plain cargo.
$tools = Join-Path $PSScriptRoot '..\..\.build-tools'
if (Test-Path "$tools\bin\lld-link.exe") {
    $tools = (Resolve-Path $tools).Path
    $env:CARGO_HOME = "$tools\cargo"
    $env:RUSTUP_HOME = "$tools\rustup"
    $env:PATH = "$tools\cargo\bin;$env:PATH"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "$tools\bin\lld-link.exe"
    $env:LIB = "$tools\sdk\crt\lib\x86_64;$tools\sdk\sdk\lib\ucrt\x86_64;$tools\sdk\sdk\lib\um\x86_64"
    $env:RUSTFLAGS = '-C target-feature=+crt-static -C link-arg=/ignore:4099 -A linker_messages'
}
Push-Location $PSScriptRoot
try { cargo @args } finally { Pop-Location }
exit $LASTEXITCODE
