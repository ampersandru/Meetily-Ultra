# Windows installers retain AVX2 support without specializing for the build host.
function Set-UltraWindowsPortability {
  $repo=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
  $hook=Join-Path $repo '.github/force-portable-ggml.cmake'
  if(-not(Test-Path -LiteralPath $hook)){throw 'Windows native portability hook is missing'}
  $env:CMAKE_PROJECT_INCLUDE=$hook.Replace([IO.Path]::DirectorySeparatorChar,[IO.Path]::AltDirectorySeparatorChar)
  # Encoded flags take precedence over RUSTFLAGS; do not allow a host-native
  # caller environment to quietly override the distributed Rust baseline.
  Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
  $env:RUSTFLAGS='-C target-cpu=x86-64-v2'
}
function Assert-UltraWindowsPortability([string]$Profile) {
  $repo=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
  # Build-Variant returns a path; diagnostic stdout must not become a second return value.
  & node (Join-Path $repo '.github/verify-portable-ggml.cjs') $Profile | Out-Host
  if($LASTEXITCODE -ne 0){throw 'Windows Whisper portability verification failed; use a fresh target directory'}
}
