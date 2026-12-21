. (Join-Path $PSScriptRoot 'windows-portability.ps1')
# Tauri embeds the application manifest only into its application binary, not
# Cargo's library test harness. rfd can retain TaskDialogIndirect in that harness,
# requiring Common Controls v6 before Windows can enter Rust's test runner.
function Get-UltraManifestTool {
  $command=Get-Command mt.exe -ErrorAction SilentlyContinue
  if($command){return $command.Source}
  $sdkRoot=Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
  $tools=Get-ChildItem -Path "$sdkRoot/*/x64/mt.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending
  if($tools){return $tools[0].FullName}
  throw 'Windows SDK manifest tool mt.exe was not found. Install the Windows SDK with Visual Studio C++ tools.'
}
function Test-UltraCommonControlsManifest([string]$Path) {
  try {
    [xml]$xml=Get-Content -LiteralPath $Path -Raw
    return @($xml.SelectNodes("//*[local-name()='assemblyIdentity']") | Where-Object {
      $_.GetAttribute('name') -eq 'Microsoft.Windows.Common-Controls' -and $_.GetAttribute('version') -eq '6.0.0.0'
    }).Count -gt 0
  } catch {return $false}
}
function Set-UltraNativeTestManifest([string]$Executable) {
  $tool=Get-UltraManifestTool
  $manifest=Join-Path $PSScriptRoot 'windows-native-tests.manifest'
  if(-not(Test-UltraCommonControlsManifest $manifest)){throw 'Native test manifest is missing Common Controls v6'}
  $temp=Join-Path ([IO.Path]::GetTempPath()) ("ultra-test-manifest-"+[guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $temp | Out-Null
  try {
    $existing=Join-Path $temp 'existing.manifest'
    # A missing resource section is expected on an unprepared Cargo test harness.
    $null=& $tool '-nologo' "-inputresource:$Executable;#1" "-out:$existing" 2>&1
    $hasExisting=$LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $existing)
    if($hasExisting -and (Test-UltraCommonControlsManifest $existing)){return}
    $selected=$manifest
    if($hasExisting){
      $selected=Join-Path $temp 'merged.manifest'
      & $tool '-nologo' '-manifest' $existing $manifest "-out:$selected"
      if($LASTEXITCODE -ne 0){throw 'Cannot merge the existing native test manifest'}
    }
    & $tool '-nologo' '-manifest' $selected "-outputresource:$Executable;#1"
    if($LASTEXITCODE -ne 0){throw "Cannot embed native test manifest: $Executable"}
    $verified=Join-Path $temp 'verified.manifest'
    & $tool '-nologo' "-inputresource:$Executable;#1" "-out:$verified"
    if($LASTEXITCODE -ne 0 -or -not(Test-UltraCommonControlsManifest $verified)){throw 'Embedded native test manifest verification failed'}
    Write-Host "Verified Common Controls v6 test manifest: $Executable"
  } finally {
    # Only this invocation's temporary manifest files are removed, never binaries.
    Get-ChildItem -LiteralPath $temp -File | Remove-Item -Force
    Remove-Item -LiteralPath $temp -Force
  }
}
function Invoke-UltraNativeTests {
  param([string]$Target='x86_64-pc-windows-msvc',[string]$Features='custom-protocol',
    [string]$CargoConfig,[switch]$CompileOnly,[string[]]$TestArgs=@())
  Set-UltraWindowsPortability
  $cargoArgs=@()
  if($CargoConfig){$cargoArgs+=@('--config',$CargoConfig)}
  $cargoArgs+=@('test','--locked','--release','-p','meetily','--lib','--target',$Target,'--no-default-features','--features',$Features,'--no-run','--message-format=json-render-diagnostics')
  $executables=[Collections.Generic.List[string]]::new()
  & cargo @cargoArgs | ForEach-Object {
    $message=$_ | ConvertFrom-Json
    if($message.reason -eq 'compiler-artifact' -and $message.target.name -eq 'app_lib' -and $message.profile.test -and $message.executable){$executables.Add($message.executable)}
    if($message.reason -eq 'compiler-message' -and $message.message.rendered){Write-Host $message.message.rendered}
  }
  if($LASTEXITCODE -ne 0){throw 'Native test compilation failed'}
  if($executables.Count -ne 1){throw "Expected one Cargo app_lib test executable, found $($executables.Count)"}
  $executable=$executables[0]
  $parent=[IO.Path]::GetFullPath((Split-Path $executable -Parent))
  $name='ultra-native-tests-'+[guid]::NewGuid().ToString('N')
  $stage=Join-Path $parent $name
  New-Item -ItemType Directory -Path $stage | Out-Null
  try {
    # Cargo's cached executable may be read-locked/scanned. Prepare a private copy
    # instead, retaining the original working directory and configured DLL paths.
    $prepared=Join-Path $stage 'app_lib.exe'
    Copy-Item -LiteralPath $executable -Destination $prepared
    Set-UltraNativeTestManifest $prepared
    if($CompileOnly){return}
    # Relocating the harness changes current_exe(). Tests must discover the same
    # bundled decoder as the application, without relying on a developer's PATH.
    $sidecar=Join-Path $PSScriptRoot "../src-tauri/binaries/ffmpeg-$Target.exe"
    if(-not(Test-Path -LiteralPath $sidecar)){throw "Bundled test FFmpeg is missing: $sidecar"}
    Copy-Item -LiteralPath $sidecar -Destination (Join-Path $stage 'ffmpeg.exe')
    # Drain stdout before selecting the banner: Select-Object -First can stop the
    # native pipeline early, leaving Windows holding the executable during cleanup.
    $versionOutput=@(& (Join-Path $stage 'ffmpeg.exe') -version)
    if($LASTEXITCODE -ne 0){throw 'Staged test FFmpeg cannot execute'}
    $versionOutput | Select-Object -First 1 | Write-Host
    & $prepared @TestArgs
    if($LASTEXITCODE -ne 0){throw "Native regression executable failed with exit code $LASTEXITCODE"}
  } finally {
    $resolved=(Resolve-Path -LiteralPath $stage).Path
    if((Split-Path $resolved -Parent) -ne $parent -or (Split-Path $resolved -Leaf) -ne $name -or ((Get-Item -LiteralPath $stage).Attributes -band [IO.FileAttributes]::ReparsePoint)){
      throw 'Refusing cleanup outside the owned native-test staging directory'
    }
    # Executable scanners may briefly retain a handle after the child exits.
    # Retry only this verified invocation-owned directory; cleanup still fails
    # closed after a bounded wait instead of hiding a failed test run.
    for($attempt=0; $attempt -lt 20; $attempt++){
      try {Remove-Item -LiteralPath $resolved -Recurse -Force -ErrorAction Stop; break}
      catch {
        if($attempt -eq 19){throw}
        Start-Sleep -Milliseconds 250
      }
    }
  }
}
