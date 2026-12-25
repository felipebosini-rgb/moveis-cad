# Confere as DLLs que axiordos-arq.exe e axiordos-arq-instalador.exe importam (inclui delay load).
# Reprova runtime do Visual C++ (vcruntime, msvcp, vcomp, concrt, mfc), que não vem com o Windows,
# e DLL que não existe em C:\Windows\System32 e não começa com api-ms-win-.
# Sem dumpbin o script falha: nunca fica em silêncio.
$ErrorActionPreference = 'Stop'

$raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$saida = Join-Path $raiz 'piloto-saida'
New-Item -ItemType Directory -Force -Path $saida | Out-Null
$arquivoSaida = Join-Path $saida 'dlls.txt'

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) {
    throw "vswhere.exe não encontrado em ${vswhere}: sem ele não dá para achar o dumpbin"
}
$dumpbin = & $vswhere -latest -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
if (-not $dumpbin) {
    throw 'dumpbin.exe não encontrado pelo vswhere: a conferência de DLLs não foi feita'
}

$alvos = @(
    (Join-Path $raiz 'target\release\axiordos-arq.exe'),
    (Join-Path $raiz 'target\release\axiordos-arq-instalador.exe')
)
$system32 = Join-Path $env:SystemRoot 'System32'
$linhas = New-Object System.Collections.Generic.List[string]
$reprovadas = New-Object System.Collections.Generic.List[string]

foreach ($alvo in $alvos) {
    $nomeAlvo = Split-Path -Leaf $alvo
    if (-not (Test-Path -LiteralPath $alvo)) { throw "não achei $alvo" }

    $texto = & $dumpbin /dependents $alvo 2>&1
    if ($LASTEXITCODE -ne 0) { throw "dumpbin falhou em $nomeAlvo com código $LASTEXITCODE" }

    $dlls = @($texto | ForEach-Object {
        if ("$_" -match '^\s+([A-Za-z0-9_.\-]+\.dll)\s*$') { $Matches[1] }
    } | Sort-Object -Unique)
    if ($dlls.Count -eq 0) { throw "dumpbin não listou nenhuma DLL de ${nomeAlvo}: saída inesperada" }

    $linhas.Add("== $nomeAlvo")
    foreach ($dll in $dlls) {
        if ($dll -match '^(vcruntime|msvcp|vcomp|concrt|mfc)\d+.*\.dll$') {
            $situacao = 'REPROVADA: runtime do Visual C++ (não vem com o Windows)'
            $reprovadas.Add("${nomeAlvo}: $dll (runtime do Visual C++)")
        }
        elseif ((-not (Test-Path -LiteralPath (Join-Path $system32 $dll))) -and
                (-not $dll.StartsWith('api-ms-win-', [System.StringComparison]::OrdinalIgnoreCase))) {
            $situacao = 'REPROVADA: não está em System32 e não é api-ms-win-'
            $reprovadas.Add("${nomeAlvo}: $dll (ausente no System32)")
        }
        else {
            $situacao = 'ok'
        }
        $linhas.Add("  $dll  $situacao")
    }
}

$linhas | Set-Content -LiteralPath $arquivoSaida -Encoding UTF8
foreach ($linha in $linhas) { Write-Host $linha }

if ($reprovadas.Count -gt 0) {
    Write-Host 'DLLs reprovadas:'
    foreach ($item in $reprovadas) { Write-Host "  $item" }
    exit 1
}
Write-Host 'DLLs conferidas: nenhuma reprovada.'
exit 0
