# yt-dlp official executables include EJS; this runtime is private to Meetily.
$ErrorActionPreference='Stop'
$version='v24.24.0'
$expected='48d1892809ac34d21aed7b21b3fbf6d6a4273b34a6637215e02f2d8fcefcb38e'
$directory=Join-Path (Split-Path $PSScriptRoot -Parent) 'src-tauri/resources/youtube'
New-Item -ItemType Directory -Force -Path $directory | Out-Null
$target=Join-Path $directory 'node.exe'
if((Test-Path -LiteralPath $target) -and (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant() -eq $expected){return}
$temporary=Join-Path $directory ('node.'+[guid]::NewGuid().ToString('N')+'.tmp')
try {
 Invoke-WebRequest "https://nodejs.org/dist/$version/win-x64/node.exe" -OutFile $temporary
 if((Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected){throw 'YouTube Node runtime checksum mismatch'}
 Move-Item -LiteralPath $temporary -Destination $target -Force
} finally {if(Test-Path -LiteralPath $temporary){Remove-Item -LiteralPath $temporary -Force}}
