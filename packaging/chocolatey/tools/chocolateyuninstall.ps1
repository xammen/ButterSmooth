$ErrorActionPreference = 'Stop'

$there = Get-UninstallRegistryKey -SoftwareName 'ButterSmooth' | Where-Object { $_.PSChildName -eq 'ButterSmooth' } | Select-Object -First 1
if (-not $there) {
  Write-Warning 'ButterSmooth has already been removed.'
  return
}

# Settings, notes and lists stay unless somebody says otherwise.
$silentArgs = '--uninstall --quiet'
if ((Get-PackageParameters).RemoveData) { $silentArgs += ' --with-data' }

$packageArgs = @{
  packageName    = $env:ChocolateyPackageName
  fileType       = 'exe'
  file           = Join-Path $there.InstallLocation 'ButterSmooth.exe'
  silentArgs     = $silentArgs
  validExitCodes = @(0)
}
Uninstall-ChocolateyPackage @packageArgs
