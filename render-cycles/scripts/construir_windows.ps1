# Compila o axiordos-render (adaptador sobre o Cycles) no Windows com MSVC e vcpkg.
#
# ATENÇÃO: este script ainda NÃO foi executado em um Windows (a prova de conceito foi feita no
# Linux; o GitHub Actions estava bloqueado por cobrança). É o job "windows" do workflow
# `.github/workflows/cycles.yml`, marcado como experimental até a primeira execução verde.
#
# Pré-requisitos: Visual Studio 2022 (C++), CMake, Ninja, Git, Python 3.
$ErrorActionPreference = 'Stop'

# `$ErrorActionPreference` NÃO para em falha de programa externo (git, vcpkg, cmake): confere o código
# de saída depois de cada um.
function Rodar {
  param([string]$Descricao, [scriptblock]$Comando)
  & $Comando
  if ($LASTEXITCODE -ne 0) { throw "$Descricao falhou (código $LASTEXITCODE)" }
}
$Raiz = Resolve-Path (Join-Path $PSScriptRoot '..')
$Trabalho = if ($env:TRABALHO) { $env:TRABALHO } else { Join-Path $Raiz 'build' }
$CyclesTag = if ($env:CYCLES_TAG) { $env:CYCLES_TAG } else { 'v4.5.0' }
New-Item -ItemType Directory -Force -Path $Trabalho | Out-Null

# 1. vcpkg na versão fixada pelo builtin-baseline do manifesto.
$Baseline = (Get-Content (Join-Path $Raiz 'windows/vcpkg.json') -Raw | ConvertFrom-Json).'builtin-baseline'
$Vcpkg = Join-Path $Trabalho 'vcpkg'
if (-not (Test-Path (Join-Path $Vcpkg '.git'))) {
  Rodar 'git clone do vcpkg' { git clone https://github.com/microsoft/vcpkg.git $Vcpkg }
}
Rodar 'git fetch do vcpkg' { git -C $Vcpkg fetch origin $Baseline }
Rodar 'git checkout do vcpkg' { git -C $Vcpkg checkout $Baseline }
Rodar 'bootstrap do vcpkg' { & (Join-Path $Vcpkg 'bootstrap-vcpkg.bat') -disableMetrics }
Rodar 'vcpkg install' {
  & (Join-Path $Vcpkg 'vcpkg.exe') install --triplet x64-windows `
    --x-manifest-root=(Join-Path $Raiz 'windows') `
    --x-install-root=(Join-Path $Trabalho 'vcpkg_installed')
}

# 2. Cycles na versão fixada, com os patches nossos.
$Cycles = Join-Path $Trabalho 'cycles'
if (-not (Test-Path (Join-Path $Cycles '.git'))) {
  Rodar 'git clone do Cycles' { git clone --depth 1 --branch $CyclesTag https://github.com/blender/cycles.git $Cycles }
}
Push-Location $Cycles
foreach ($p in Get-ChildItem (Join-Path $Raiz 'patches') -Filter *.patch | Sort-Object Name) {
  git apply --reverse --check $p.FullName 2>$null
  if ($LASTEXITCODE -eq 0) { Write-Host "patch já aplicado: $($p.Name)"; continue }
  Rodar "conferir o patch $($p.Name)" { git apply --check $p.FullName }
  Rodar "aplicar o patch $($p.Name)" { git apply $p.FullName }
  Write-Host "patch aplicado: $($p.Name)"
}

# 3. Build (só CPU; mesmas chaves do Linux).
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_TOOLCHAIN_FILE="$Vcpkg/scripts/buildsystems/vcpkg.cmake" `
  -DVCPKG_TARGET_TRIPLET=x64-windows -DVCPKG_MANIFEST_MODE=OFF `
  -DVCPKG_INSTALLED_DIR="$Trabalho/vcpkg_installed" `
  -DCMAKE_PREFIX_PATH="$Trabalho/vcpkg_installed/x64-windows" `
  -DWITH_LIBS_PRECOMPILED=OFF `
  -DWITH_CYCLES_OSL=OFF -DWITH_CYCLES_OPENVDB=OFF -DWITH_CYCLES_NANOVDB=OFF -DWITH_CYCLES_OPENSUBDIV=OFF `
  -DWITH_CYCLES_ALEMBIC=OFF -DWITH_CYCLES_USD=OFF -DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF `
  -DWITH_CYCLES_OPENIMAGEDENOISE=OFF -DWITH_CYCLES_DEVICE_CUDA=OFF -DWITH_CYCLES_DEVICE_OPTIX=OFF `
  -DWITH_CYCLES_DEVICE_HIP=OFF -DAXIORDOS_ADAPTADOR_DIR="$Raiz/adaptador"
if ($LASTEXITCODE -ne 0) { throw 'cmake (configuração) falhou' }
cmake --build build --target axiordos-render
if ($LASTEXITCODE -ne 0) { throw 'cmake (build) falhou' }
Pop-Location

# 4. DLLs ao lado do executável (o vcpkg copia as que o executável usa).
$Bin = Join-Path $Cycles 'build/bin'
Get-ChildItem (Join-Path $Trabalho 'vcpkg_installed/x64-windows/bin') -Filter *.dll |
  Copy-Item -Destination $Bin -Force
Write-Host "pronto: $Bin\axiordos-render.exe"
