param(
 [Parameter(Mandatory=$true)][string]$Sdk,
 [Parameter(Mandatory=$true)][string]$Java,
 [Parameter(Mandatory=$true)][string]$NativeSource,
 [Parameter(Mandatory=$true)][string]$TranscribeSource,
 [Parameter(Mandatory=$true)][string]$SherpaAar,
 [string]$Cache='H:\vibing\meetily\android-tools\gradle-cache',
 [string]$Output='H:\vibing\meetily\android'
)
$ErrorActionPreference='Stop'
$repo=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$source=(Resolve-Path -LiteralPath $NativeSource).Path
$revision='82df8aaa266baacd80f54f80459028dd24e55b31'
if((git -C $source rev-parse HEAD) -ne $revision){throw 'TinyASR source must be the pinned commit'}
if(git -C $source status --porcelain){throw 'TinyASR source must be clean'}
if((git -C $TranscribeSource rev-parse HEAD) -ne 'fcdf11ce393741db1bf7a84c9d3b6d74c6684866'){throw 'transcribe.cpp source must be pinned'}
if(git -C $TranscribeSource status --porcelain){throw 'transcribe.cpp source must be clean'}
if((Get-FileHash $SherpaAar -Algorithm SHA256).Hash.ToLower() -ne 'a7699d6a2e638a38791b2459cb0099c7577e6e5fca6b8ae916742c872a618b82'){throw 'Unexpected sherpa AAR'}
$env:JAVA_HOME=(Resolve-Path -LiteralPath $Java).Path
$env:ANDROID_HOME=(Resolve-Path -LiteralPath $Sdk).Path
$env:GRADLE_USER_HOME=$Cache
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=Join-Path $env:ANDROID_HOME 'ndk/28.0.13004108/toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android29-clang.cmd'
$env:CARGO_TARGET_DIR=Join-Path $source 'target'
rustup target add aarch64-linux-android
if($LASTEXITCODE){throw 'Android Rust target install failed'}
cargo generate-lockfile --offline --manifest-path (Join-Path $source 'Cargo.toml')
if($LASTEXITCODE){throw 'TinyASR lock generation failed'}
cargo build --locked --release --manifest-path (Join-Path $source 'Cargo.toml') --features c-api --target aarch64-linux-android
if($LASTEXITCODE){throw 'TinyASR build failed'}
Push-Location (Join-Path $repo 'android')
try {
 & ./gradlew.bat --no-daemon "-PtinyasrRoot=$source" "-PtranscribeRoot=$TranscribeSource" "-PsherpaAar=$SherpaAar" :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
 if($LASTEXITCODE){throw 'Android build or qualification failed'}
 $apk=Join-Path (Get-Location) 'app/build/outputs/apk/debug/app-debug.apk'
 & (Join-Path $Sdk 'build-tools/35.0.0/apksigner.bat') verify $apk
 if($LASTEXITCODE){throw 'APK signature verification failed'}
 New-Item -ItemType Directory -Force $Output|Out-Null
 $target=Join-Path $Output 'Meetily-Ultra_0.5.0-alpha.10_arm64.apk'
 Copy-Item -LiteralPath $apk -Destination $target -Force
 $hash=(Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLower()
 Set-Content -LiteralPath ($target+'.sha256') -Value "$hash  $(Split-Path $target -Leaf)"
 [ordered]@{state='ready';sourceCommit=(git rev-parse HEAD);apk=$target;sha256=$hash;abi='arm64-v8a';signing='development';installed=$false;published=$false;createdAt=[DateTime]::UtcNow.ToString('o')}|ConvertTo-Json|Set-Content (Join-Path $Output 'status.json')
} finally {Pop-Location}
