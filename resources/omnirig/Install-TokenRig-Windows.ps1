$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Rigify\TokenRig'
$Repo = Join-Path $Root 'SkinTokens'
$Venv = Join-Path $Root '.venv'
$Uv = Join-Path $env:USERPROFILE '.local\bin\uv.exe'

if ((Get-PSDrive C).Free -lt 18GB) { throw 'TokenRig requires at least 18 GB of free space on drive C:.' }
if (-not (Test-Path $Uv)) { throw 'The uv Python manager is missing from this VM.' }
New-Item -ItemType Directory -Force -Path $Root | Out-Null

& $Uv python install 3.11
if ($LASTEXITCODE -ne 0) { throw 'Python 3.11 could not be installed.' }
if (-not (Test-Path $Repo)) {
    & git.exe clone --depth 1 https://github.com/VAST-AI-Research/SkinTokens.git $Repo
    if ($LASTEXITCODE -ne 0) { throw 'The official SkinTokens repository could not be downloaded.' }
} else {
    & git.exe -C $Repo pull --ff-only
}

if (-not (Test-Path (Join-Path $Venv 'Scripts\python.exe'))) {
    & $Uv venv --python 3.11 $Venv
    if ($LASTEXITCODE -ne 0) { throw 'The TokenRig Python environment could not be created.' }
}
$Python = Join-Path $Venv 'Scripts\python.exe'
$Ready = Join-Path $Root 'ready.txt'
if (-not (Test-Path $Ready)) {
    & $Uv pip install --python $Python torch==2.7.0 torchvision==0.22.0 torchaudio==2.7.0 --index-url https://download.pytorch.org/whl/cu128
    if ($LASTEXITCODE -ne 0) { throw 'CUDA PyTorch could not be installed for TokenRig.' }
    & $Uv pip install --python $Python -r (Join-Path $Repo 'requirements.txt')
    if ($LASTEXITCODE -ne 0) { throw 'TokenRig dependencies could not be installed.' }
}
& $Uv pip install --python $Python scipy
if ($LASTEXITCODE -ne 0) { throw 'TokenRig mesh-search support could not be installed.' }
$FlashWheel = Join-Path $Root 'flash_attn-2.8.3+cu128torch2.7-cp311-cp311-win_amd64.whl'
$FlashUrl = 'https://github.com/PozzettiAndrea/cuda-wheels/releases/download/flash_attn-latest/flash_attn-2.8.3%2Bcu128torch2.7-cp311-cp311-win_amd64.whl'
$FlashHash = '4e935a37ac8ef2dd71836d65bf560507617c316e176a068e5e1f4ea5248e0cde'
if (-not (Test-Path $FlashWheel)) { Invoke-WebRequest -Uri $FlashUrl -OutFile $FlashWheel -UseBasicParsing }
if ((Get-FileHash -LiteralPath $FlashWheel -Algorithm SHA256).Hash.ToLowerInvariant() -ne $FlashHash) {
    Remove-Item -LiteralPath $FlashWheel -Force -ErrorAction SilentlyContinue
    throw 'The managed Windows FlashAttention wheel failed checksum verification.'
}
& $Uv pip install --python $Python --no-deps $FlashWheel
if ($LASTEXITCODE -ne 0) { throw 'The verified Windows FlashAttention runtime could not be installed.' }

Push-Location $Repo
try {
    & $Python download.py --model
    if ($LASTEXITCODE -ne 0) { throw 'TokenRig model files could not be downloaded.' }
    & $Python -c "import torch; assert torch.cuda.is_available(); print(torch.cuda.get_device_name(0))"
    if ($LASTEXITCODE -ne 0) { throw 'TokenRig cannot use the NVIDIA GPU.' }
} finally { Pop-Location }
Set-Content -LiteralPath $Ready -Value 'Official VAST-AI SkinTokens TokenRig runtime ready' -Encoding ASCII
Write-Output 'TokenRig is ready for geometry-aware automatic rigging.'
