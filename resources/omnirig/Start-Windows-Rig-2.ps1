$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Image-2.1'
$Server = Join-Path $Root 'omnirig-rig-home.py'
$Config = Join-Path $Root 'rig-web.json'
$App = Join-Path $Root 'qwen-image-2.1.py'
$Python = Join-Path $Root '.venv\Scripts\python.exe'
if (-not (Test-Path $Python)) { $Python = (Get-Command python.exe -ErrorAction SilentlyContinue).Source }
if (-not $Python -or -not (Test-Path $Server) -or -not (Test-Path $App)) { throw 'Windows Rig 2 is incomplete. Run its OmniRig installation again.' }
$payload = @{ name='Windows Rig 2'; description='Qwen-Image 2.1 GPU image generation and its managed runtime.'; working_directory=$Root; launch=@($Python,$App); files=@($App,(Join-Path $Root '.venv'),(Join-Path $Root 'models')) }
$payload | ConvertTo-Json -Depth 4 | Set-Content $Config -Encoding UTF8
try { if ((Invoke-WebRequest 'http://127.0.0.1:8782/health' -UseBasicParsing -TimeoutSec 1).StatusCode -eq 200) { Start-Process 'http://127.0.0.1:8782'; exit 0 } } catch {}
Start-Process -FilePath $Python -ArgumentList @($Server,'--config',$Config,'--port','8782') -WorkingDirectory $Root -WindowStyle Hidden
