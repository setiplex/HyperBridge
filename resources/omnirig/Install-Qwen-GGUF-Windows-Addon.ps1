$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-GGUF-Windows'
$Server = Join-Path $Root 'qwen-gguf-addon-server.py'
$Config = Join-Path $Root 'addon-config.json'
if (-not (Test-Path (Join-Path $Root 'models\qwen-image-2.1-Q4_K_M.gguf'))) { throw 'Install the Qwen GGUF Windows deployment rig on this VM before installing its phone add-on.' }
if (-not (Test-Path $Server)) { throw 'The Qwen GGUF Windows add-on service was not transferred.' }
if (-not (Test-Path $Config)) { @{ token = ([guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')) } | ConvertTo-Json | Set-Content -LiteralPath $Config -Encoding UTF8 }
$Python = $null
if (Get-Command py.exe -ErrorAction SilentlyContinue) { $Python = (& py.exe -3.12 -c 'import sys; print(sys.executable)' | Select-Object -Last 1) }
if (-not $Python -or -not (Test-Path $Python)) { $Python = Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\python.exe' }
if (-not (Test-Path $Python)) { throw 'Python 3.12 is missing. Reinstall Qwen GGUF Windows first.' }
$Pythonw = Join-Path (Split-Path $Python) 'pythonw.exe'
$TaskCommand = '"' + $Pythonw + '" "' + $Server + '"'
& schtasks.exe /Create /TN 'HyperBridge Qwen GGUF Addon' /SC ONLOGON /RL LIMITED /TR $TaskCommand /F | Out-Null
Get-CimInstance Win32_Process | Where-Object { $_.Name -in 'python.exe','pythonw.exe' -and $_.CommandLine -Like '*qwen-gguf-addon-server.py*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
& schtasks.exe /Run /TN 'HyperBridge Qwen GGUF Addon' | Out-Null
$PwaReady = $false
for ($Attempt = 0; $Attempt -lt 20; $Attempt++) {
  try { if ((Invoke-WebRequest 'http://127.0.0.1:8765/' -UseBasicParsing -TimeoutSec 1).StatusCode -eq 200) { $PwaReady = $true; break } } catch {}
  Start-Sleep -Milliseconds 250
}
if (-not $PwaReady) { throw 'The Qwen GGUF phone service did not start on local port 8765.' }
if (-not (Get-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -ErrorAction SilentlyContinue)) {
  New-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8765 -RemoteAddress LocalSubnet | Out-Null
}
$InstalledTailscale = Join-Path $env:ProgramFiles 'Tailscale\tailscale.exe'
if (-not (Get-Command tailscale.exe -ErrorAction SilentlyContinue) -and -not (Test-Path $InstalledTailscale)) {
  Write-Output 'Installing Tailscale...'
  $PackagePage = (Invoke-WebRequest -Uri 'https://pkgs.tailscale.com/stable/' -UseBasicParsing).Content
  $PackageNames = [regex]::Matches($PackagePage, 'tailscale-setup-([0-9]+(?:\.[0-9]+)+)-amd64\.msi') | ForEach-Object Value | Sort-Object -Unique
  $LatestPackage = $PackageNames | Sort-Object { [version]([regex]::Match($_, '([0-9]+(?:\.[0-9]+)+)').Value) } -Descending | Select-Object -First 1
  if (-not $LatestPackage) { throw 'The official Tailscale package index did not list a Windows amd64 MSI.' }
  $Msi = Join-Path $env:TEMP $LatestPackage
  Invoke-WebRequest -Uri "https://pkgs.tailscale.com/stable/$LatestPackage" -OutFile $Msi -UseBasicParsing
  $MsiLog = Join-Path $env:TEMP 'hyperbridge-tailscale-msi.log'
  $Install = Start-Process -FilePath msiexec.exe -ArgumentList @('/i',('"' + $Msi + '"'),'/qn','/norestart','/L*v',('"' + $MsiLog + '"')) -Wait -PassThru -WindowStyle Hidden
  if ($Install.ExitCode -notin 0,3010) { throw "Tailscale MSI installation failed with exit code $($Install.ExitCode). Log: $MsiLog" }
  $env:Path += ';' + (Join-Path $env:ProgramFiles 'Tailscale')
}
$Tailscale = (Get-Command tailscale.exe -ErrorAction SilentlyContinue).Source
if (-not $Tailscale) { $Tailscale = $InstalledTailscale }
$Status = $null
try { $Status = (& $Tailscale status --json 2>$null | ConvertFrom-Json) } catch {}
if (-not $Status -or $Status.BackendState -ne 'Running') {
  $LoginOut = Join-Path $env:TEMP 'hyperbridge-tailscale-login.txt'
  $LoginErr = Join-Path $env:TEMP 'hyperbridge-tailscale-login-error.txt'
  Remove-Item $LoginOut,$LoginErr -Force -ErrorAction SilentlyContinue
  $LoginProcess = Start-Process -FilePath $Tailscale -ArgumentList 'up' -RedirectStandardOutput $LoginOut -RedirectStandardError $LoginErr -PassThru -WindowStyle Hidden
  if (-not $LoginProcess.WaitForExit(10000)) { $LoginProcess.Kill() }
  $Login = ((Get-Content $LoginOut,$LoginErr -Raw -ErrorAction SilentlyContinue) -join "`n")
  $Auth = [regex]::Match($Login, 'https://login\.tailscale\.com/\S+').Value
  if ($Auth) { Write-Output "HB_TAILSCALE_AUTH=$Auth"; Write-Output 'Sign in to Tailscale, then run this add-on installation again.'; exit 0 }
  throw 'Tailscale is installed but not connected. Open Tailscale inside this VM, sign in, and install the add-on again.'
}
$DnsName = ([string]$Status.Self.DNSName).TrimEnd('.')
if (-not $DnsName) { throw 'Tailscale is connected, but this VM does not have a MagicDNS name.' }
$ServeOutput = (& $Tailscale serve --bg --yes http://127.0.0.1:8765 2>&1 | Out-String)
if ($LASTEXITCODE -ne 0) {
  $ServeAuth = [regex]::Match($ServeOutput, 'https://login\.tailscale\.com/\S+').Value
  if ($ServeAuth) { Write-Output "HB_TAILSCALE_AUTH=$ServeAuth"; Write-Output 'Approve Tailscale HTTPS, then run this add-on installation again.'; exit 0 }
  throw "Tailscale Serve could not publish the PWA. $ServeOutput"
}
$Token = (Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json).token
Write-Output "HB_ADDON_URL=https://$DnsName/?key=$Token"
Write-Output 'Qwen GGUF Windows Addon is ready for Android.'
