$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-GGUF-Windows'
$Server = Join-Path $Root 'qwen-gguf-addon-server.py'
$Config = Join-Path $Root 'addon-config.json'
$App = Join-Path $Root 'qwen-gguf-windows.py'
$Python = Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\python.exe'
if (-not (Test-Path $Python)) { $Python = (Get-Command python.exe -ErrorAction SilentlyContinue).Source }
if (-not $Python -or -not (Test-Path $Server) -or -not (Test-Path $App) -or -not (Test-Path $Config)) { throw 'Qwen GGUF Windows is incomplete. Run its OmniRig installation again.' }
$lanIp = Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } | Sort-Object InterfaceMetric | ForEach-Object { $_.IPv4Address.IPAddress } | Select-Object -First 1
if (-not $lanIp) { $lanIp = '127.0.0.1' }
$token = (Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json).token
$webAddress = "http://${lanIp}:8765/?key=$token"
try { if ((Invoke-WebRequest 'http://127.0.0.1:8765/' -UseBasicParsing -TimeoutSec 1).StatusCode -eq 200) { Start-Process $webAddress; exit 0 } } catch {}
$Pythonw = Join-Path (Split-Path $Python) 'pythonw.exe'
if (-not (Test-Path $Pythonw)) { $Pythonw = $Python }
$TaskName = 'HyperBridge Qwen GGUF Addon'
$Task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if ($Task) {
    if ($Task.State -eq 'Running') { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue }
    Start-ScheduledTask -TaskName $TaskName
} else {
    Start-Process -FilePath $Pythonw -ArgumentList @($Server) -WorkingDirectory $Root -WindowStyle Hidden
}
for ($attempt = 0; $attempt -lt 40; $attempt++) {
    try { if ((Invoke-WebRequest 'http://127.0.0.1:8765/' -UseBasicParsing -TimeoutSec 1).StatusCode -eq 200) { Start-Process $webAddress; exit 0 } } catch {}
    Start-Sleep -Milliseconds 250
}
throw 'The Qwen GGUF web interface did not start on port 8765.'
