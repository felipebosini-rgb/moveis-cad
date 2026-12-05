# NOTA: os caminhos deste script (bin\..., testes\...) são do projeto de origem (CAD-Consultoria), não deste repositório.
# Abre no AutoCAD (accoreconsole) cada DXF gravado pelo programa em bin\exemplos\cad*-*.dxf,
# roda AUDIT sem corrigir, salva de novo pelo AutoCAD e reabre o salvo com outro AUDIT.
# Uso: powershell -File testes\dxf\auditar-autocad.ps1 [-Acad "C:\Program Files\Autodesk\AutoCAD 2020\accoreconsole.exe"]
# Antes: rodar os testes (bin\testes.exe), que gravam os arquivos em bin\exemplos.
param(
  [string]$Acad = 'C:\Program Files\Autodesk\AutoCAD 2020\accoreconsole.exe',
  [int]$Segundos = 180
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$pasta = Join-Path $raiz 'bin\exemplos'
$saida = Join-Path $pasta 'autocad'
New-Item -ItemType Directory -Force $saida | Out-Null
$tudoCerto = $true

function Invoke-Acad([string]$dxf, [string]$script, [string]$log) {
  $p = Start-Process -FilePath $Acad -ArgumentList @('/i', "`"$dxf`"", '/s', "`"$script`"", '/l', 'en-US') `
    -RedirectStandardOutput $log -PassThru -WindowStyle Hidden
  if (-not $p.WaitForExit($Segundos * 1000)) {
    Stop-Process -Id $p.Id -Force
    return 'TEMPO ESGOTADO'
  }
  # A saída do accoreconsole vem em UTF-16 sem marca; tira os zeros.
  return ([IO.File]::ReadAllText($log, [Text.Encoding]::Unicode))
}

function Get-Resumo([string]$texto) {
  $linhas = $texto -split "`r?`n" | Where-Object { $_ -match 'errors found|Total errors|objects audited|Error|Invalid|not a valid|TEMPO' }
  return ($linhas | ForEach-Object { $_.Trim() }) -join ' | '
}

foreach ($f in Get-ChildItem $pasta -Filter 'cad*-*.dxf') {
  $salvo = Join-Path $saida ($f.BaseName + '-salvo-autocad.dxf')
  if (Test-Path $salvo) { Remove-Item $salvo }
  $scr1 = Join-Path $saida ($f.BaseName + '-1.scr')
  $scr2 = Join-Path $saida ($f.BaseName + '-2.scr')
  Set-Content -Path $scr1 -Encoding ASCII -Value @('FILEDIA 0', 'CMDDIA 0', 'AUDIT', 'N', "SAVEAS DXF V 2000 16 `"$salvo`"", 'QUIT Y')
  Set-Content -Path $scr2 -Encoding ASCII -Value @('AUDIT', 'N', 'QUIT Y')
  $t1 = Invoke-Acad $f.FullName $scr1 (Join-Path $saida ($f.BaseName + '-1.log'))
  $r1 = Get-Resumo $t1
  $r2 = '(não salvou)'
  if (Test-Path $salvo) {
    $t2 = Invoke-Acad $salvo $scr2 (Join-Path $saida ($f.BaseName + '-2.log'))
    $r2 = Get-Resumo $t2
  }
  $ok = (Test-Path $salvo) -and ($t1 -match 'Total errors found 0 fixed 0') -and ($t2 -match 'Total errors found 0 fixed 0')
  if (-not $ok) { $tudoCerto = $false }
  Write-Output ("{0}: {1}`n  abrir+AUDIT: {2}`n  reabrir+AUDIT: {3}" -f $f.Name, $(if ($ok) { 'OK' } else { 'FALHOU' }), $r1, $r2)
}
if ($tudoCerto) { exit 0 } else { exit 1 }
