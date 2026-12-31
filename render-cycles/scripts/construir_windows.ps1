# Compila o axiordos-render (adaptador sobre o Cycles) no Windows com MSVC e vcpkg.
#
# ATENÇÃO: a primeira execução no GitHub Actions foi em 31/12/2026 (run 52981438729) e parou no
# `vcpkg install`: no PowerShell, `--x-manifest-root=(Join-Path ...)` virava dois argumentos e o vcpkg
# recebia caminho vazio. Esta versão corrige isso, mas ainda não há execução verde num Windows. É o
# job "windows" do workflow `.github/workflows/cycles.yml`.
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

# Caminhos do vcpkg. A tríade é só Release (metade do tempo de build) e vale em todo lugar.
$Triade = 'x64-windows-release'
$Manifesto = Join-Path $Raiz 'windows'
$Triades = Join-Path $Manifesto 'triplets'
$Instalado = Join-Path $Trabalho 'vcpkg_installed'
$Prefixo = Join-Path $Instalado $Triade
# O CMake quer barra normal: estes são os caminhos que vão nos -D.
$RaizCmake = "$Raiz" -replace '\\','/'
$InstaladoCmake = "$Instalado" -replace '\\','/'
$TriadesCmake = "$Triades" -replace '\\','/'
$PrefixoCmake = "$Prefixo" -replace '\\','/'

# 1. vcpkg na versão fixada pelo builtin-baseline do manifesto.
$Baseline = (Get-Content (Join-Path $Raiz 'windows/vcpkg.json') -Raw | ConvertFrom-Json).'builtin-baseline'
$Vcpkg = Join-Path $Trabalho 'vcpkg'
if (-not (Test-Path (Join-Path $Vcpkg '.git'))) {
  # `core.autocrlf=false`: o Git do Windows gravaria CRLF, e os patches (LF) podem não aplicar.
  Rodar 'git clone do vcpkg' { git clone -c core.autocrlf=false https://github.com/microsoft/vcpkg.git $Vcpkg }
}
Rodar 'git fetch do vcpkg' { git -C $Vcpkg fetch origin $Baseline }
Rodar 'git checkout do vcpkg' { git -C $Vcpkg checkout $Baseline }
Rodar 'bootstrap do vcpkg' { & (Join-Path $Vcpkg 'bootstrap-vcpkg.bat') -disableMetrics }
Rodar 'vcpkg install' {
  & (Join-Path $Vcpkg 'vcpkg.exe') install --triplet $Triade --host-triplet $Triade `
    "--x-manifest-root=$Manifesto" `
    "--overlay-triplets=$Triades" `
    "--x-install-root=$Instalado"
}

# 2. Cycles na versão fixada, com os patches nossos.
$Cycles = Join-Path $Trabalho 'cycles'
if (-not (Test-Path (Join-Path $Cycles '.git'))) {
  # `core.autocrlf=false`: mesmo motivo do vcpkg acima.
  Rodar 'git clone do Cycles' { git clone -c core.autocrlf=false --depth 1 --branch $CyclesTag https://github.com/blender/cycles.git $Cycles }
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
$VcpkgCmake = "$Vcpkg" -replace '\\','/'
# Os cabeçalhos do OpenImageIO do vcpkg usam o fmt, que exige /utf-8. O configure_build.cmake do Cycles
# regrava CMAKE_CXX_FLAGS, então a opção vai pela variável CL.
$env:CL = '/utf-8'
# O FindTBB do Cycles procura tbb.lib, mas a porta do vcpkg só deixa tbb12.lib.
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  "-DCMAKE_TOOLCHAIN_FILE=$VcpkgCmake/scripts/buildsystems/vcpkg.cmake" `
  "-DVCPKG_TARGET_TRIPLET=$Triade" -DVCPKG_MANIFEST_MODE=OFF `
  "-DVCPKG_OVERLAY_TRIPLETS=$TriadesCmake" `
  "-DVCPKG_INSTALLED_DIR=$InstaladoCmake" `
  "-DCMAKE_PREFIX_PATH=$PrefixoCmake" `
  "-DTBB_LIBRARY=$PrefixoCmake/lib/tbb12.lib" `
  -DWITH_LIBS_PRECOMPILED=OFF `
  -DWITH_CYCLES_OSL=OFF -DWITH_CYCLES_OPENVDB=OFF -DWITH_CYCLES_NANOVDB=OFF -DWITH_CYCLES_OPENSUBDIV=OFF `
  -DWITH_CYCLES_ALEMBIC=OFF -DWITH_CYCLES_USD=OFF -DWITH_CYCLES_HYDRA_RENDER_DELEGATE=OFF `
  -DWITH_CYCLES_OPENIMAGEDENOISE=OFF -DWITH_CYCLES_DEVICE_CUDA=OFF -DWITH_CYCLES_DEVICE_OPTIX=OFF `
  -DWITH_CYCLES_DEVICE_HIP=OFF "-DAXIORDOS_ADAPTADOR_DIR=$RaizCmake/adaptador"
if ($LASTEXITCODE -ne 0) { throw 'cmake (configuração) falhou' }
cmake --build build --target axiordos-render
if ($LASTEXITCODE -ne 0) { throw 'cmake (build) falhou' }
Pop-Location

# 4. DLLs ao lado do executável (o vcpkg copia as que o executável usa).
$Bin = Join-Path $Cycles 'build/bin'
Get-ChildItem (Join-Path $Prefixo 'bin') -Filter *.dll |
  Copy-Item -Destination $Bin -Force
Write-Host "pronto: $Bin\axiordos-render.exe"
