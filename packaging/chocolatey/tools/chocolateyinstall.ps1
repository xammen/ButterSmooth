$ErrorActionPreference = 'Stop'

$build = [int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuildNumber
if ($build -lt 22000) {
  throw "ButterSmooth needs Windows 11. This is build $build of Windows, and Windows 11 begins with 22000."
}

# ButterSmooth can update itself, and may be ahead of this package.
$there = Get-UninstallRegistryKey -SoftwareName 'ButterSmooth' | Where-Object { $_.PSChildName -eq 'ButterSmooth' } | Select-Object -First 1
if ($there -and [version]$there.DisplayVersion -gt [version]$env:ChocolateyPackageVersion -and -not $env:ChocolateyForce) {
  Write-Host "ButterSmooth $($there.DisplayVersion) is already installed and newer than this package, so it stays."
  return
}

$packageArgs = @{
  packageName    = $env:ChocolateyPackageName
  softwareName   = 'ButterSmooth'
  fileType       = 'exe'
  url64bit       = 'https://github.com/xammen/ButterSmooth/releases/download/v0.1.0/ButterSmooth.exe'
  checksum64     = '24325AF7B28E9185DF16BDE3EAD04AAABF49779A84BD5215CA789FE6C2C63CB8'
  checksumType64 = 'sha256'
  silentArgs     = '--install --quiet'
  validExitCodes = @(0)
}
Install-ChocolateyPackage @packageArgs
