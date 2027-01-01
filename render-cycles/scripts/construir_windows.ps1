# Compila o axiordos-render (adaptador sobre o Cycles) no Windows com MSVC e vcpkg.
#
# Provado no Windows Server 2022 com Visual Studio 2022 em 31/12/2026 (run 53018310925). Lição: no
# PowerShell, `--x-manifest-root=(Join-Path ...)` vira dois argumentos e o vcpkg recebia caminho vazio;
# por isso o caminho vai numa string só. É o job "windows" do workflow `.github/workflows/cycles.yml`.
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

# 1b. OpenImageDenoise 2.3.3 oficial (Apache-2.0), CPU. O zip é conferido pelo sha256 antes de extrair, numa
#     pasta nova. Do zip entram só as três DLLs de CPU, não o TBB dele: vale o tbb12 do vcpkg (um só).
$OidnVersao = '2.3.3'
$OidnArq = "oidn-$OidnVersao.x64.windows.zip"
$OidnSha256 = '30e41f6fe648536ef5657b45bccd2b27c6caed6461c832bde4949b0f965be0e0'
$Oidn = Join-Path $Trabalho 'oidn'
$OidnDown = Join-Path $Trabalho 'oidn-download'
$OidnCmake = "$Oidn" -replace '\\','/'
$MarcaOidn = Join-Path $Oidn '.sha256'
if (-not ((Test-Path $MarcaOidn) -and ((Get-Content $MarcaOidn -Raw).Trim() -eq $OidnSha256))) {
  Remove-Item -Recurse -Force $OidnDown, $Oidn -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path $OidnDown | Out-Null
  $Zip = Join-Path $OidnDown $OidnArq
  Invoke-WebRequest -Uri "https://github.com/RenderKit/oidn/releases/download/v$OidnVersao/$OidnArq" -OutFile $Zip
  $hash = (Get-FileHash -Algorithm SHA256 $Zip).Hash.ToLower()
  if ($hash -ne $OidnSha256) { throw "sha256 do OIDN não confere: esperado $OidnSha256, veio $hash (nada foi extraído)" }
  $Extraido = Join-Path $OidnDown 'extraido'
  Expand-Archive -Path $Zip -DestinationPath $Extraido
  $Pacote = Join-Path $Extraido "oidn-$OidnVersao.x64.windows"
  $necessarios = @("$Pacote/include/OpenImageDenoise/oidn.h", "$Pacote/lib/OpenImageDenoise.lib", "$Pacote/lib/OpenImageDenoise_core.lib", "$Pacote/bin/OpenImageDenoise.dll", "$Pacote/bin/OpenImageDenoise_core.dll", "$Pacote/bin/OpenImageDenoise_device_cpu.dll", "$Pacote/doc/LICENSE.txt")
  foreach ($f in $necessarios) { if (-not (Test-Path $f)) { throw "o zip do OIDN não tem $f" } }
  New-Item -ItemType Directory -Force -Path "$Oidn/bin", "$Oidn/lib", "$Oidn/doc" | Out-Null
  Copy-Item -Recurse "$Pacote/include" "$Oidn/include"
  Copy-Item "$Pacote/lib/OpenImageDenoise.lib", "$Pacote/lib/OpenImageDenoise_core.lib" "$Oidn/lib"
  foreach ($d in 'OpenImageDenoise.dll', 'OpenImageDenoise_core.dll', 'OpenImageDenoise_device_cpu.dll') {
    Copy-Item "$Pacote/bin/$d" "$Oidn/bin"
  }
  Copy-Item "$Pacote/doc/LICENSE.txt", "$Pacote/doc/third-party-programs*.txt" "$Oidn/doc"
  Remove-Item -Recurse -Force $OidnDown
  # Por último: a marca só existe se tudo acima deu certo; sem ela, a pasta é refeita.
  Set-Content -Path $MarcaOidn -Value $OidnSha256 -NoNewline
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
  -DWITH_CYCLES_OPENIMAGEDENOISE=ON "-DOPENIMAGEDENOISE_ROOT_DIR=$OidnCmake" -DWITH_CYCLES_DEVICE_CUDA=OFF -DWITH_CYCLES_DEVICE_OPTIX=OFF `
  -DWITH_CYCLES_DEVICE_HIP=OFF "-DAXIORDOS_ADAPTADOR_DIR=$RaizCmake/adaptador" "-DAXIORDOS_SEM_GPL_DIR=$RaizCmake/sem-gpl"
if ($LASTEXITCODE -ne 0) { throw 'cmake (configuração) falhou' }
cmake --build build --target axiordos-render
if ($LASTEXITCODE -ne 0) { throw 'cmake (build) falhou' }
Pop-Location

# 4. DLLs ao lado do executável (o vcpkg copia as que o executável usa).
$Bin = Join-Path $Cycles 'build/bin'
Get-ChildItem (Join-Path $Prefixo 'bin') -Filter *.dll |
  Copy-Item -Destination $Bin -Force
Copy-Item (Join-Path $Oidn 'bin/*.dll') -Destination $Bin -Force
New-Item -ItemType Directory -Force -Path "$Bin/licencas/oidn" | Out-Null
Copy-Item (Join-Path $Oidn 'doc/*') -Destination "$Bin/licencas/oidn" -Force
Write-Host "pronto: $Bin\axiordos-render.exe"
