# NOTA: os caminhos deste script (bin\..., testes\...) são do projeto de origem (CAD-Consultoria), não deste repositório.
# Etapa 16 (DIMASSOC): confere no AutoCAD 2020 (accoreconsole) as cotas associativas gravadas
# pelo programa.
#  1. bin\exemplos\cad22-ida-volta.dxf (o cad22 lido e gravado pelo programa): AUDIT; salva pelo
#     AutoCAD em testes\dxf\autocad-2020-cad22-salvo-autocad-r2018.dxf (referência que o teste
#     Cad22SalvoPeloAutoCadMantemLigacoes relê); move as mesmas entidades do
#     gerar-autocad-cad22.scr e compara cada cota com a linha "depois" do
#     autocad-2020-cad22-resultado.txt. Toda cota, menos a c13, tem que sair com ACAD_DIMASSOC.
#  2. bin\exemplos\cad22-posicao-cad16.dxf (cad16 sem associação, gravado pelo programa com as
#     ligações pela posição): c1 a c5 com ACAD_DIMASSOC, c6 a c11 sem; mover a l4 leva a c4.
# Uso: powershell -File testes\dxf\conferir-dimassoc.ps1
# Antes: rodar os testes (bin\testes.exe), que gravam os arquivos em bin\exemplos.
param(
  [string]$Acad = 'C:\Program Files\Autodesk\AutoCAD 2020\accoreconsole.exe',
  [int]$Segundos = 240
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$pasta = Join-Path $raiz 'bin\exemplos'
$saida = Join-Path $pasta 'autocad'
New-Item -ItemType Directory -Force $saida | Out-Null
$inv = [Globalization.CultureInfo]::InvariantCulture
$falhas = New-Object System.Collections.Generic.List[string]

function Invoke-Acad([string]$dxf, [string]$script, [string]$log) {
  $p = Start-Process -FilePath $Acad -ArgumentList @('/i', "`"$dxf`"", '/s', "`"$script`"", '/l', 'en-US') `
    -RedirectStandardOutput $log -PassThru -WindowStyle Hidden
  if (-not $p.WaitForExit($Segundos * 1000)) {
    Stop-Process -Id $p.Id -Force
    return 'TEMPO ESGOTADO'
  }
  return ([IO.File]::ReadAllText($log, [Text.Encoding]::Unicode))
}

function Barra([string]$c) { return $c.Replace('\', '/') }

# Funções em AutoLISP comuns aos dois arquivos.
$lisp = @(
  '(defun perto (p x y) (and (< (abs (- (car p) x)) 1e-6) (< (abs (- (cadr p) y)) 1e-6)))',
  '(defun achar (tp x y / ss i e r) (setq ss (ssget "X" (list (cons 0 tp))) i 0) (if ss (while (and (not r) (< i (sslength ss))) (setq e (ssname ss i)) (foreach g (entget e) (if (and (= (car g) 10) (perto (cdr g) x y)) (setq r e))) (setq i (1+ i)))) r)',
  '(defun dims (/ e l) (setq e (entnext)) (while e (if (= (cdr (assoc 0 (entget e))) "DIMENSION") (setq l (cons e l))) (setq e (entnext e))) (reverse l))',
  '(defun ass (c / xd) (setq xd (cdr (assoc 360 (entget c)))) (if (and xd (dictsearch xd "ACAD_DIMASSOC")) "ASSOC" "SEM"))',
  '(defun pt (k c / v) (setq v (cdr (assoc k (entget c)))) (strcat (rtos (car v) 2 6) "," (rtos (cadr v) 2 6)))',
  '(defun tab (pre / n) (setq n 0) (foreach c (dims) (setq n (1+ n)) (write-line (strcat pre ";c" (itoa n) ";13=" (pt 13 c) ";14=" (pt 14 c) ";15=" (pt 15 c) ";10=" (pt 10 c) ";42=" (rtos (cdr (assoc 42 (entget c))) 2 6) ";" (ass c)) *f*)))',
  '(defun mv (e) (if e (command "_.MOVE" e "" "0,0" "0,20") (write-line "FALTA_ENTIDADE" *f*)))'
)

function Read-Tabela([string]$arq) {
  $t = @{}
  foreach ($l in (Get-Content $arq)) {
    $c = $l.Split(';')
    if ($c.Count -lt 3) { continue }
    $campos = @{}
    foreach ($x in $c[2..($c.Count - 1)]) {
      $i = $x.IndexOf('=')
      if ($i -gt 0 -and -not $campos.ContainsKey($x.Substring(0, $i))) { $campos[$x.Substring(0, $i)] = $x.Substring($i + 1) }
      elseif ($i -lt 0) { $campos['assoc'] = $x }
    }
    $t[$c[0] + ';' + $c[1]] = $campos
  }
  return $t
}

function Test-Ponto([string]$nome, [string]$a, [string]$b) {
  $pa = $a.Split(','); $pb = $b.Split(',')
  for ($k = 0; $k -lt 2; $k++) {
    if ([Math]::Abs([double]::Parse($pa[$k], $inv) - [double]::Parse($pb[$k], $inv)) -gt 1e-4) {
      $falhas.Add("$nome : AutoCAD $a, esperado $b")
      return
    }
  }
}

# ---------- 1. cad22 gravado pelo programa ----------
$dxf1 = Join-Path $pasta 'cad22-ida-volta.dxf'
$tab1 = Join-Path $saida 'conferir-dimassoc-cad22.txt'
$ref = Join-Path $raiz 'testes\dxf\autocad-2020-cad22-salvo-autocad-r2018.dxf'
foreach ($a in @($tab1, $ref)) { if (Test-Path $a) { Remove-Item $a } }
$scr1 = Join-Path $saida 'conferir-dimassoc-cad22.scr'
$linhas = @('FILEDIA 0', 'CMDDIA 0', 'OSMODE 0', 'AUDIT', 'N') + $lisp + @(
  "(setq *f* (open `"$(Barra $tab1)`" `"w`"))",
  '(tab "antes")',
  '(close *f*)',
  "SAVEAS DXF V 2018 16 `"$ref`"",
  "(setq *f* (open `"$(Barra $tab1)`" `"a`"))",
  '(mv (achar "LINE" 0.0 0.0))',
  '(setq p (achar "LWPOLYLINE" 600.0 0.0))',
  '(if p (entmod (mapcar (function (lambda (g) (if (and (= (car g) 10) (perto (cdr g) 600.0 0.0)) (list 10 620.0 0.0) g))) (entget p))) (write-line "FALTA_ENTIDADE" *f*))',
  '(mv (achar "ARC" 1000.0 0.0))',
  '(mv (achar "CIRCLE" 1500.0 0.0))',
  '(mv (achar "POINT" 2100.0 0.0))',
  '(mv (achar "INSERT" 2600.0 0.0))',
  '(mv (achar "LINE" 3200.0 0.0))',
  '(mv (achar "LINE" 3500.0 0.0))',
  '(mv (achar "LINE" 4000.0 0.0))',
  '(mv (achar "LINE" 4500.0 0.0))',
  '(tab "depois")',
  '(close *f*)',
  'QUIT Y'
)
Set-Content -Path $scr1 -Encoding ASCII -Value $linhas
$t1 = Invoke-Acad $dxf1 $scr1 (Join-Path $saida 'conferir-dimassoc-cad22.log')
if ($t1 -notmatch 'Total errors found 0 fixed 0') { $falhas.Add('cad22: AUDIT com erro ou não rodou') }
if (-not (Test-Path $ref)) { $falhas.Add('cad22: o AutoCAD não salvou a referência') }
if (-not (Test-Path $tab1)) { $falhas.Add('cad22: sem tabela') }
else {
  if ((Get-Content $tab1) -match 'FALTA_ENTIDADE') { $falhas.Add('cad22: entidade não achada') }
  $nosso = Read-Tabela $tab1
  $tabAcad = Read-Tabela (Join-Path $PSScriptRoot 'autocad-2020-cad22-resultado.txt')
  for ($n = 1; $n -le 15; $n++) {
    $c = "c$n"
    $antes = $nosso["antes;$c"]; $depois = $nosso["depois;$c"]; $esp = $tabAcad["depois;$c"]
    if (-not $antes -or -not $depois) { $falhas.Add("cad22 $c ausente"); continue }
    $querAssoc = if ($n -eq 13) { 'SEM' } else { 'ASSOC' }
    if ($antes['assoc'] -ne $querAssoc) { $falhas.Add("cad22 $c : $($antes['assoc']), esperado $querAssoc") }
    foreach ($g in @('13', '14', '15', '10')) { Test-Ponto "cad22 $c depois $g" $depois[$g] $esp[$g] }
  }
}

# ---------- 2. cad16 sem associação, gravado com as ligações pela posição ----------
$dxf2 = Join-Path $pasta 'cad22-posicao-cad16.dxf'
$tab2 = Join-Path $saida 'conferir-dimassoc-cad16.txt'
if (Test-Path $tab2) { Remove-Item $tab2 }
$scr2 = Join-Path $saida 'conferir-dimassoc-cad16.scr'
$linhas = @('FILEDIA 0', 'CMDDIA 0', 'OSMODE 0', 'AUDIT', 'N') + $lisp + @(
  "(setq *f* (open `"$(Barra $tab2)`" `"w`"))",
  '(tab "antes")',
  '(mv (achar "LINE" 600.0 0.0))',
  '(tab "depois")',
  '(close *f*)',
  'QUIT Y'
)
Set-Content -Path $scr2 -Encoding ASCII -Value $linhas
$t2 = Invoke-Acad $dxf2 $scr2 (Join-Path $saida 'conferir-dimassoc-cad16.log')
if ($t2 -notmatch 'Total errors found 0 fixed 0') { $falhas.Add('cad16: AUDIT com erro ou não rodou') }
if (-not (Test-Path $tab2)) { $falhas.Add('cad16: sem tabela') }
else {
  $nosso = Read-Tabela $tab2
  for ($n = 1; $n -le 11; $n++) {
    $querAssoc = if ($n -le 5) { 'ASSOC' } else { 'SEM' }
    if ($nosso["antes;c$n"]['assoc'] -ne $querAssoc) { $falhas.Add("cad16 c$n : $($nosso["antes;c$n"]['assoc']), esperado $querAssoc") }
  }
  Test-Ponto 'cad16 c4 depois 13' $nosso['depois;c4']['13'] '600,20'
  Test-Ponto 'cad16 c4 depois 14' $nosso['depois;c4']['14'] '700,20'
  Test-Ponto 'cad16 c1 fica 13' $nosso['depois;c1']['13'] $nosso['antes;c1']['13']
}

if ($falhas.Count -eq 0) {
  Write-Output 'conferir-dimassoc: OK (cad22: 14 associativas acompanham, c13 não; cad16 pela posição: c4 acompanha)'
  exit 0
}
$falhas | ForEach-Object { Write-Output "FALHOU: $_" }
exit 1
