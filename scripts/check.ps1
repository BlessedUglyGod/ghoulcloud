[CmdletBinding()]
param([switch]$Release,[switch]$AudioSmoke)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
  if(-not (Get-Command cargo -ErrorAction SilentlyContinue)){throw 'Rust/Cargo unavailable. Use the prebuilt release for smoke testing or install the official toolchain.'}
  function Invoke-CargoChecked {param([string[]]$Arguments) & cargo @Arguments; if($LASTEXITCODE -ne 0){throw ('Cargo command failed: '+($Arguments -join ' '))}}
  Invoke-CargoChecked -Arguments @('fmt','--all','--check')
  Invoke-CargoChecked -Arguments @('fmt','--manifest-path','tools/ui-check/Cargo.toml','--all','--check')
  Invoke-CargoChecked -Arguments @('test','--lib','--locked')
  Invoke-CargoChecked -Arguments @('run','--release','--locked','--manifest-path','tools/ui-check/Cargo.toml','--','--self-check')
  Invoke-CargoChecked -Arguments @('check','--locked')
  if($Release -or $AudioSmoke){Invoke-CargoChecked -Arguments @('build','--release','--locked')}
  if($AudioSmoke){
    $exe=Join-Path $root 'target\release\ghoulcloud.exe'
    if(-not (Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Windows release executable missing'}
    $testPath=Join-Path $root 'target\ghoulcloud-selftest.txt'
    $p=Start-Process -FilePath $exe -ArgumentList '--self-test',('"'+$testPath+'"') -WindowStyle Hidden -Wait -PassThru
    if(Test-Path -LiteralPath $testPath){Get-Content -LiteralPath $testPath}
    if($p.ExitCode -ne 0){throw 'Silent audio self-test failed'}
  }
} finally {Pop-Location}
