param([switch]$Cuda, [switch]$HostedNoGpu, [string]$LlvmDir, [string]$VsInstall)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-portability.ps1')
Set-UltraWindowsPortability
. (Join-Path $PSScriptRoot 'windows-native-tests.ps1')
if ($HostedNoGpu -and (-not $Cuda -or $env:GITHUB_ACTIONS -ne 'true')) { throw 'HostedNoGpu is restricted to GitHub CUDA builds' }
$frontend = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $frontend -Parent
$tauri = Join-Path $frontend 'src-tauri'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
if (-not $VsInstall) {
  $VsInstall = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
}
if (-not $VsInstall -or -not (Test-Path (Join-Path $VsInstall 'VC/Auxiliary/Build/vcvars64.bat'))) {
  throw 'Visual Studio C++ tools were not discovered. Pass -VsInstall with the supported installation directory.'
}
$vcvars = Join-Path $vsInstall 'VC/Auxiliary/Build/vcvars64.bat'
cmd /c "call `"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
  if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process') }
}
$llvm = $LlvmDir
if (-not $llvm -and (Test-Path 'C:/Program Files/LLVM/bin/clang.exe')) {
  $installedVersion = (& 'C:/Program Files/LLVM/bin/clang.exe' --version | Select-Object -First 1)
  if ($installedVersion -match 'clang version 18\.') { $llvm = 'C:/Program Files/LLVM' }
}
if (-not $llvm) { $llvm = & (Join-Path $PSScriptRoot 'bootstrap-llvm18.ps1') | Select-Object -Last 1 }
$env:LIBCLANG_PATH = Join-Path $llvm 'bin'
$env:CMAKE_GENERATOR = 'Ninja'
Remove-Item Env:CMAKE_GENERATOR_INSTANCE -ErrorAction SilentlyContinue
$env:PATH = "$(Join-Path $vsInstall 'Common7/IDE/CommonExtensions/Microsoft/CMake/Ninja');$env:PATH"
$env:PNPM_CONFIG_ENABLE_GLOBAL_VIRTUAL_STORE = 'false'
$env:NEXT_TELEMETRY_DISABLED = '1'
$env:ORT_LIB_LOCATION = Join-Path $tauri 'binaries/onnxruntime'
$target = 'x86_64-pc-windows-msvc'
$buildRoot = if ($env:CARGO_TARGET_DIR) { [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) } else { Join-Path $repo 'target' }
$env:CARGO_TARGET_DIR = $buildRoot
$profile = Join-Path $buildRoot "$target/release"
$features = 'custom-protocol'
$helperFeatures = @()
$variant = 'cpu'
$cudaDlls = @('cudart64_13.dll', 'cublas64_13.dll', 'cublasLt64_13.dll')
if ($Cuda) {
  if (-not $env:CUDA_PATH -and (Test-Path 'C:/Program Files/NVIDIA GPU Computing Toolkit/CUDA/v13.3')) {
    $env:CUDA_PATH = 'C:/Program Files/NVIDIA GPU Computing Toolkit/CUDA/v13.3'
  }
  if (-not $env:CUDA_PATH -or -not (Test-Path "$env:CUDA_PATH/bin/nvcc.exe")) { throw 'CUDA 13 toolkit is required for -Cuda' }
  $env:CUDA_TOOLKIT_ROOT_DIR = $env:CUDA_PATH
  $env:PATH = "$env:CUDA_PATH/bin;$env:CUDA_PATH/bin/x64;$env:PATH"
  # Ship SASS for desktop RTX 20/30/40/50 and Ampere SM80.
  $env:CMAKE_CUDA_ARCHITECTURES = '75;80;86;89;120'
  $env:CL = '/DCCCL_IGNORE_DEPRECATED_CPP_DIALECT /DCCCL_IGNORE_MSVC_TRADITIONAL_PREPROCESSOR_WARNING /Zc:preprocessor'
  $env:_CL_ = $env:CL
  $env:NVCC_APPEND_FLAGS = '-std=c++17 -Xcompiler=/Zc:preprocessor -DCCCL_IGNORE_MSVC_TRADITIONAL_PREPROCESSOR_WARNING'
  $env:CMAKE_CUDA_FLAGS = '--std=c++17 -DCCCL_IGNORE_DEPRECATED_CPP_DIALECT -DCCCL_IGNORE_MSVC_TRADITIONAL_PREPROCESSOR_WARNING -Xcompiler="/Zc:preprocessor"'
  $features = 'custom-protocol,cuda'
  $helperFeatures = @('--features','cuda')
  $variant = 'cuda'
}
New-Item -ItemType Directory -Force (Join-Path $tauri 'runtime-deps'), (Join-Path $tauri 'installer-variants'), (Join-Path $tauri 'binaries') | Out-Null
Set-Content (Join-Path $tauri 'installer-variants/README.txt') "Ultra $variant release; one explicitly selected backend is bundled."
Push-Location $repo
try {
  if ($Cuda) {
    # Fail fast on missing split CUDA-13 compiler/runtime/header components.
    # This executable is inspected, never launched on GPU-less hosted runners.
    $smoke = Join-Path $buildRoot 'cuda-toolchain-smoke.exe'
    New-Item -ItemType Directory -Force $buildRoot | Out-Null
    $gpuCode = @('75','80','86','89','120') | ForEach-Object { "--generate-code=arch=compute_$_,code=sm_$_" }
    & "$env:CUDA_PATH/bin/nvcc.exe" frontend/scripts/cuda-toolchain-smoke.cu -std=c++17 @gpuCode -lcublas -lcuda -o $smoke
    if ($LASTEXITCODE -ne 0) { throw 'CUDA compiler/linker smoke failed' }
  }
  $cohereArgs = @('--target', $target)
  if ($Cuda) { $cohereArgs += '--cuda' }
  if ($HostedNoGpu) { $cohereArgs += '--skip-version-check' }
  python frontend/scripts/build-cohere-helper.py @cohereArgs
  if ($LASTEXITCODE -ne 0) { throw 'Cohere helper build failed' }
  $helperArtifact = $null
  $serverArtifact=$null
  cargo build --locked --release --manifest-path server/Cargo.toml --target $target --message-format=json-render-diagnostics | ForEach-Object {
    $message=$_|ConvertFrom-Json
    if($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'meetily-server' -and $message.executable){$serverArtifact=$message.executable}
    if($message.reason -eq 'compiler-message' -and $message.message.rendered){Write-Host $message.message.rendered}
  }
  if($LASTEXITCODE -ne 0 -or -not $serverArtifact){throw 'Meetily server sidecar build failed'}
  Copy-Item -LiteralPath $serverArtifact -Destination "$tauri/binaries/meetily-server-$target.exe" -Force
  cargo build --locked --release -p llama-helper --target $target @helperFeatures --message-format=json-render-diagnostics | ForEach-Object {
    $message = $_ | ConvertFrom-Json
    if ($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'llama-helper' -and $message.executable) { $helperArtifact = $message.executable }
    if ($message.reason -eq 'compiler-message' -and $message.message.rendered) { Write-Host $message.message.rendered }
  }
  if ($LASTEXITCODE -ne 0) { throw 'llama-helper build failed' }
  if (-not $helperArtifact -or -not (Test-Path -LiteralPath $helperArtifact)) { throw 'Cargo did not report a built llama-helper executable' }
  Copy-Item -LiteralPath $helperArtifact -Destination "$tauri/binaries/llama-helper-$target.exe" -Force
  Push-Location $frontend
  try {
    & node (Join-Path $frontend 'node_modules/@tauri-apps/cli/tauri.js') build --target $target --no-bundle -- --no-default-features --features $features
    if ($LASTEXITCODE -ne 0) { throw 'Ultra application build failed' }
    foreach ($file in Get-ChildItem "$tauri/binaries/onnxruntime" -File) { Copy-Item $file.FullName (Join-Path $tauri 'runtime-deps') -Force }
    foreach ($name in $cudaDlls) {
      $destination = Join-Path $tauri "runtime-deps/$name"
      if ($Cuda) {
        $source = Join-Path $env:CUDA_PATH "bin/x64/$name"
        if (-not (Test-Path $source)) { $source = Join-Path $env:CUDA_PATH "bin/$name" }
        if (-not (Test-Path $source)) { throw "Required CUDA runtime is missing: $name" }
        Copy-Item -LiteralPath $source -Destination $destination -Force
      } elseif (Test-Path $destination) { Remove-Item -LiteralPath $destination }
    }
    $vcRedist = Join-Path $tauri 'runtime-deps/vc_redist.x64.exe'
    Invoke-WebRequest 'https://aka.ms/vs/18/release/vc_redist.x64.exe' -OutFile $vcRedist
    $signature = Get-AuthenticodeSignature -LiteralPath $vcRedist
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') { throw 'Visual C++ redistributable signature is invalid' }
    $runtimeVersion = [version](Get-Item -LiteralPath $vcRedist).VersionInfo.ProductVersion
    if ($env:VCToolsVersion -and $runtimeVersion -lt [version]$env:VCToolsVersion) {
      throw "Visual C++ runtime $runtimeVersion is older than compiler $env:VCToolsVersion"
    }

    Assert-UltraWindowsPortability $profile
    & node (Join-Path $frontend 'node_modules/@tauri-apps/cli/tauri.js') bundle --target $target --bundles nsis
    if ($LASTEXITCODE -ne 0) { throw 'Ultra installer packaging failed' }
  } finally { Pop-Location }
  $env:PATH = "$tauri/binaries/onnxruntime;$env:PATH"
  $hardwareTestArgs = @()
  if ($env:GITHUB_ACTIONS -eq 'true') {
    # Hosted runners have no output endpoint. This hardware integration test is
    # still exercised by the complete local qualification suite on a workstation.
    Write-Host 'Headless runner: excluding the physical default-output-device integration test.'
    $hardwareTestArgs = @('--skip','audio::playback_monitor::tests::test_get_output_device')
  }
  if ($HostedNoGpu) {
    # CUDA-linked programs can import nvcuda.dll, which does not exist on hosted
    # runners. Compile the CUDA test binary, then execute the CPU regression suite.
    Invoke-UltraNativeTests -Target $target -Features $features -CompileOnly
    if ($LASTEXITCODE -ne 0) { throw 'CUDA test compilation failed' }
    Invoke-UltraNativeTests -Target $target -Features 'custom-protocol' -TestArgs $hardwareTestArgs
  } else {
    Invoke-UltraNativeTests -Target $target -Features $features -TestArgs $hardwareTestArgs
  }
  if ($LASTEXITCODE -ne 0) { throw 'Native regression tests failed' }
  $verifyArgs = @('windows', $target, $variant)
  if ($HostedNoGpu) { $verifyArgs += '--skip-cuda-execution' }
  python frontend/scripts/verify-ultra-release.py @verifyArgs
  if ($LASTEXITCODE -ne 0) { throw 'Installer verification failed' }
} finally { Pop-Location }
