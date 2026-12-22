<#
.SYNOPSIS
  Confere, no AutoCAD 2020 (accoreconsole), cada DWG da prova de gravacao contra o DXF da mesma amostra.

.DESCRIPTION
  Fica na pasta da prova, ao lado de manifesto.csv, de conferir-modelo.scr e da pasta desenhos.
  Nunca grava nos desenhos: copia cada um para resultado\trabalho e abre a copia, com um accoreconsole
  por arquivo. O roteiro grava fatos (abriu, camadas, layouts, entidades por layout e tipo, total,
  blocos, extensao) e o total do AUDIT. Veredito por DWG: APROVADO, REPROVADO ou SEM BASE (regras no LEIA-ME.md).

  PRIMEIRA VERSAO, NAO TESTADA NUM AUTOCAD REAL. Rode primeiro com -Teste.
  Pensado para o Windows PowerShell 5.1.

.PARAMETER AutoCAD
  Caminho do accoreconsole.exe. Padrao: AutoCAD 2020 em Program Files.

.PARAMETER TimeoutSegundos
  Tempo maximo por arquivo; passou disso, o processo e encerrado. Padrao: 180.

.PARAMETER Teste
  So a primeira amostra com DWG 2018 (o DWG e o DXF dela). Mostra o roteiro e o log na tela.

.PARAMETER SemPausa
  Nao pede Enter no fim.
#>
[CmdletBinding()]
param(
    [string]$AutoCAD = 'C:\Program Files\Autodesk\AutoCAD 2020\accoreconsole.exe',
    [int]$TimeoutSegundos = 180,
    [switch]$Teste,
    [switch]$SemPausa
)

$ErrorActionPreference = 'Stop'

$raiz = $PSScriptRoot
$manifesto = Join-Path $raiz 'manifesto.csv'
$pastaDesenhos = Join-Path $raiz 'desenhos'
$modeloCaminho = Join-Path $raiz 'conferir-modelo.scr'
$resultado = Join-Path $raiz 'resultado'
$pastaFatos = Join-Path $resultado 'fatos'
$pastaLogs = Join-Path $resultado 'logs'
$pastaAudit = Join-Path $resultado 'audit'
$pastaTrabalho = Join-Path $resultado 'trabalho'
$csvResumo = Join-Path $resultado 'resumo.csv'
$txtResumo = Join-Path $resultado 'resumo.txt'
$zipSaida = Join-Path $raiz 'resultado.zip'

# Tolerancia da extensao, em unidades do desenho.
$tolerancia = 0.001

# Cabecalho do DWG (6 primeiros bytes) de cada versao do manifesto.
$codigoVersao = @{ '2000' = 'AC1015'; '2010' = 'AC1024'; '2013' = 'AC1027'; '2018' = 'AC1032' }

# Sinais de recuperacao ou de desenho invalido no log: uma lista so, em EN e PT.
# Acentos viram '.' para o arquivo ficar em ASCII.
$padraoRecuperacao = '(?i)(recover|drawing file is not valid|needs recovery|invalid|cannot open|recupera|inv.lid|n.o .{0,40}v.lido|n.o foi poss.vel abrir|can.t open|could not open|unable to open|failed to open|not a valid|corrupt|corromp|damaged|danificad|fatal error|erro fatal|unhandled exception)'
# Aviso "nao foi salvo por aplicativo Autodesk": so anota, nao reprova.
$padraoAviso = '(?i)(n.o foi salvo por[^\r\n]*Autodesk|not (last )?saved by[^\r\n]*Autodesk|non[- ]Autodesk|not developed or licensed by Autodesk)'

# Pagina de codigo ANSI do sistema, escolhida de forma explicita (o .scr e gravado nela).
function Obter-Ansi {
    try { [System.Text.Encoding]::RegisterProvider([System.Text.CodePagesEncodingProvider]::Instance) } catch { }
    try {
        return [System.Text.Encoding]::GetEncoding([System.Globalization.CultureInfo]::CurrentCulture.TextInfo.ANSICodePage)
    }
    catch {
        return [System.Text.Encoding]::GetEncoding(1252)
    }
}
$ansi = Obter-Ansi

function Pausar {
    if (-not $SemPausa -and [Environment]::UserInteractive) {
        Read-Host 'Pressione Enter para fechar' | Out-Null
    }
}

function Encerrar([string]$Mensagem, [int]$Codigo) {
    if ($Mensagem) { Write-Host $Mensagem -ForegroundColor Red }
    Pausar
    exit $Codigo
}

# Caminho que o .scr em ANSI consegue gravar (sem caracteres fora da pagina de codigo).
function Caminho-Cabe-Em-Ansi([string]$Texto) {
    return ($ansi.GetString($ansi.GetBytes($Texto)) -ceq $Texto)
}

# Le um log ou um arquivo de fatos como texto: UTF-16 pelo BOM ou pelos bytes zero; senao ANSI.
function Ler-Log([string]$Caminho) {
    if (-not (Test-Path -LiteralPath $Caminho -PathType Leaf)) { return '' }
    $bytes = [System.IO.File]::ReadAllBytes($Caminho)
    if ($bytes.Length -eq 0) { return '' }
    $n = [Math]::Min($bytes.Length, 400)
    $zeros = 0
    for ($i = 1; $i -lt $n; $i += 2) { if ($bytes[$i] -eq 0) { $zeros++ } }
    $comBom = ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFF -and $bytes[1] -eq 0xFE)
    if ($comBom -or ($zeros -gt ($n / 2) * 0.4)) {
        $texto = [System.Text.Encoding]::Unicode.GetString($bytes)
    }
    else {
        $texto = $ansi.GetString($bytes)
    }
    return $texto.TrimStart([char]0xFEFF)
}

# Monta o .scr: tira comentarios (;) e linhas em branco (linha em branco vira Enter no AutoCAD),
# troca {FATOS} e grava em ANSI, sem BOM.
function Gravar-Scr([string]$Modelo, [string]$CaminhoFatos, [string]$CaminhoScr) {
    $linhas = New-Object 'System.Collections.Generic.List[string]'
    foreach ($linha in ($Modelo -split "`r?`n")) {
        $t = $linha.Trim()
        if ($t.Length -eq 0) { continue }
        if ($t.StartsWith(';')) { continue }
        $linhas.Add($t.Replace('{FATOS}', $CaminhoFatos))
    }
    $texto = ($linhas -join "`r`n") + "`r`n"
    [System.IO.File]::WriteAllText($CaminhoScr, $texto, $ansi)
}

function Converter-Inteiro($s) {
    $n = 0
    if ([int]::TryParse(([string]$s), [ref]$n)) { return $n }
    return $null
}

# Numero do relatorio: rtos no modo 2 pode sair com virgula (locale pt-BR); aceita ponto e virgula.
function Converter-Numero($s) {
    $v = 0.0
    $txt = ([string]$s).Replace(',', '.')
    if ([double]::TryParse($txt, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$v)) { return $v }
    return $null
}

function Formatar-Num($v) {
    $partes = @()
    foreach ($x in @($v)) { $partes += ([double]$x).ToString('F6', [System.Globalization.CultureInfo]::InvariantCulture) }
    return ($partes -join ' ')
}

# Os 6 primeiros bytes do DWG (ex.: AC1032 para 2018), lidos da copia. So le o cabecalho; nao abre o AutoCAD.
function Ler-Cabecalho([string]$caminho) {
    $fs = [System.IO.File]::OpenRead($caminho)
    try {
        $bytes = New-Object byte[] 6
        $n = $fs.Read($bytes, 0, 6)
        return [System.Text.Encoding]::ASCII.GetString($bytes, 0, $n)
    }
    finally { $fs.Close() }
}

# Le as linhas de fatos de um arquivo. Campos ausentes ficam nulos (o veredito trata como 'fato ausente').
# Total e o numero que o roteiro grava no fim da contagem de entidades; Soma e a soma das linhas 'entidades'.
function Ler-Fatos([string[]]$linhas) {
    $f = [pscustomobject]@{
        Abriu = $false; NomeAbriu = ''; AcadVer = ''; Fim = $false
        Camadas = $null; Layouts = $null; Entidades = @(); Blocos = $null; Extensao = $null
        Total = $null; Soma = 0; SomaModel = 0
    }
    $ent = New-Object 'System.Collections.Generic.List[string]'
    foreach ($linha in $linhas) {
        $p = $linha.Split(';')
        $tipoFato = $p[0]
        if ($tipoFato -eq 'abriu' -and $p.Count -ge 2) {
            $f.Abriu = $true
            $f.NomeAbriu = @($p[1] -split '[\\/]')[-1]
            if ($p.Count -ge 3) { $f.AcadVer = $p[2] }
        }
        elseif ($tipoFato -eq 'camadas' -and $p.Count -ge 2) {
            $f.Camadas = Converter-Inteiro $p[1]
        }
        elseif ($tipoFato -eq 'blocos' -and $p.Count -ge 2) {
            $f.Blocos = Converter-Inteiro $p[1]
        }
        elseif ($tipoFato -eq 'total' -and $p.Count -ge 2) {
            $f.Total = Converter-Inteiro $p[1]
        }
        elseif ($tipoFato -eq 'layouts' -and $p.Count -ge 2) {
            $nomes = @()
            if ($p.Count -ge 3) { $nomes = @($p[2] -split '\|' | Where-Object { $_.Length -gt 0 }) }
            if ($nomes.Count -gt 0 -and $nomes.Count -eq (Converter-Inteiro $p[1])) { $f.Layouts = @($nomes | Sort-Object) }
        }
        elseif ($tipoFato -eq 'entidades' -and $p.Count -ge 4) {
            $ent.Add($p[1] + ' / ' + $p[2] + ' = ' + $p[3])
            $qtd = Converter-Inteiro $p[3]
            if ($null -ne $qtd) {
                $f.Soma += $qtd
                if ($p[1] -eq 'Model') { $f.SomaModel += $qtd }
            }
        }
        elseif ($tipoFato -eq 'extensao' -and $p.Count -ge 5) {
            $num = @(1..4 | ForEach-Object { Converter-Numero $p[$_] })
            if (@($num | Where-Object { $null -eq $_ }).Count -eq 0) { $f.Extensao = $num }
        }
        elseif ($tipoFato -eq 'fim') {
            $f.Fim = $true
        }
    }
    $f.Entidades = @($ent | Sort-Object)
    return $f
}

function Comparar-Extensao($de, $dx) {
    $m = @()
    if ($null -eq $de -or $null -eq $dx) { return $m }
    $difere = $false
    for ($i = 0; $i -lt 4; $i++) {
        if ([math]::Abs($de[$i] - $dx[$i]) -gt $tolerancia) { $difere = $true }
    }
    if ($difere) { $m += ('extensao diferente: DWG [' + (Formatar-Num $de) + '], DXF [' + (Formatar-Num $dx) + ']') }
    return $m
}

# Compara os fatos do DWG com os do DXF da mesma amostra. Devolve a lista de diferencas (vazia = iguais).
function Comparar-Fatos($d, $x) {
    $m = @()
    if ($d.Camadas -ne $x.Camadas) { $m += ('camadas: DWG ' + $d.Camadas + ', DXF ' + $x.Camadas) }
    if (($d.Layouts -join '|') -cne ($x.Layouts -join '|')) {
        $m += ('layouts diferentes: DWG [' + ($d.Layouts -join ', ') + '], DXF [' + ($x.Layouts -join ', ') + ']')
    }
    $soDwg = @($d.Entidades | Where-Object { $x.Entidades -notcontains $_ })
    $soDxf = @($x.Entidades | Where-Object { $d.Entidades -notcontains $_ })
    if ($soDwg.Count -gt 0 -or $soDxf.Count -gt 0) {
        $ex = @()
        foreach ($e in @($soDwg | Select-Object -First 3)) { $ex += ($e + ' (so no DWG)') }
        foreach ($e in @($soDxf | Select-Object -First 3)) { $ex += ($e + ' (so no DXF)') }
        $m += ('entidades por layout e tipo diferentes (exemplos): ' + ($ex -join ', '))
    }
    if ($d.Blocos -ne $x.Blocos) { $m += ('blocos: DWG ' + $d.Blocos + ', DXF ' + $x.Blocos) }
    $m += @(Comparar-Extensao $d.Extensao $x.Extensao)
    return $m
}

# Falhas que valem para o proprio arquivo (DWG ou DXF): tempo, erro, abertura, fim, total de entidades
# e sinal no log. O nome aberto so e exigido no DWG (no DXF, nome diferente vai para observacao).
function Falhas-Proprias($r, [bool]$ehDwg) {
    $m = @()
    if ($r.Timeout) { $m += 'tempo esgotado' }
    if ($r.Erro) { $m += ('erro ao rodar: ' + $r.Erro) }
    if (-not $r.Fatos.Abriu) { $m += 'sem linha abriu (o desenho nao abriu)' }
    elseif ($ehDwg -and $r.Fatos.NomeAbriu -ine $r.Arquivo) { $m += ('abriu outro desenho: ' + $r.Fatos.NomeAbriu) }
    if (-not $r.Fatos.Fim) { $m += 'sem linha fim' }
    if ($r.Recuperacao) { $m += ('log indica recuperacao ou desenho invalido: "' + $r.LinhaRecuperacao + '"') }
    if ($null -eq $r.Fatos.Total) { $m += 'sem linha total (contagem de entidades)' }
    elseif ($r.Fatos.Total -ne $r.Fatos.Soma) { $m += ('total de entidades ' + $r.Fatos.Total + ' diferente da soma por layout ' + $r.Fatos.Soma) }
    if ($r.Fatos.SomaModel -eq 0) { $m += 'nenhuma entidade em Model' }
    return $m
}

# O DXF da amostra serve de base. Sem base valida, o DWG da amostra fica SEM BASE (se nao ja REPROVADO).
function Avaliar-Base($r) {
    $m = @(Falhas-Proprias $r $false)
    foreach ($campo in @('Camadas', 'Layouts', 'Blocos', 'Extensao')) {
        if ($null -eq $r.Fatos.$campo) { $m += ('fato ausente: ' + $campo) }
    }
    if ($m.Count -gt 0) {
        return [pscustomobject]@{ Valida = $false; Veredito = 'SEM BASE'; Motivos = $m; Fatos = $r.Fatos }
    }
    return [pscustomobject]@{ Valida = $true; Veredito = 'REFERENCIA'; Motivos = @(); Fatos = $r.Fatos }
}

function Avaliar-Dwg($r, $base) {
    $m = @(Falhas-Proprias $r $true)
    if ($null -eq $r.ErrosAudit) { $m += 'AUDIT sem linha de total' }
    elseif ($r.ErrosAudit -ne 0) { $m += ('AUDIT com ' + $r.ErrosAudit + ' erros') }
    $esperado = ''
    if ($codigoVersao.ContainsKey($r.Versao)) { $esperado = $codigoVersao[$r.Versao] }
    if ($r.Cabecalho -cne $esperado) { $m += ('cabecalho do DWG [' + $r.Cabecalho + '] diferente de [' + $esperado + '] da versao ' + $r.Versao) }
    foreach ($campo in @('Camadas', 'Layouts', 'Blocos', 'Extensao')) {
        if ($null -eq $r.Fatos.$campo) { $m += ('fato ausente: ' + $campo) }
    }
    if ($m.Count -gt 0) {
        return [pscustomobject]@{ Veredito = 'REPROVADO'; Motivos = $m }
    }
    if (-not $base.Valida) {
        return [pscustomobject]@{ Veredito = 'SEM BASE'; Motivos = @('sem base: ' + ($base.Motivos -join ', ')) }
    }
    $dif = @(Comparar-Fatos $r.Fatos $base.Fatos)
    if ($dif.Count -gt 0) {
        return [pscustomobject]@{ Veredito = 'REPROVADO'; Motivos = $dif }
    }
    return [pscustomobject]@{ Veredito = 'APROVADO'; Motivos = @() }
}

function Erros-Texto($r) {
    if ($null -eq $r.ErrosAudit) { return '' }
    return [string]$r.ErrosAudit
}

# Notas que nao reprovam. Todos: aviso do Autodesk e codigo de saida. DWG: falta de .adt.
# DXF: nome aberto diferente e AUDIT com erro (ou sem total).
function Observacao($r, [bool]$ehDwg) {
    $o = @()
    if ($r.Aviso) { $o += 'nao foi salvo por aplicativo Autodesk (aviso; nao reprova)' }
    if ($null -ne $r.Saida -and $r.Saida -ne 0) { $o += ('accoreconsole terminou com codigo ' + $r.Saida) }
    if ($ehDwg) {
        if (-not $r.AdtOk) { $o += 'sem .adt do AUDIT' }
    }
    else {
        if ($r.Fatos.Abriu -and $r.Fatos.NomeAbriu -ine $r.Arquivo) { $o += ('abriu outro nome: ' + $r.Fatos.NomeAbriu + ' (nao reprova o DXF)') }
        if ($null -eq $r.ErrosAudit) { $o += 'AUDIT do DXF sem linha de total' }
        elseif ($r.ErrosAudit -ne 0) { $o += ('AUDIT do DXF com ' + $r.ErrosAudit + ' erros (nao reprova)') }
    }
    return ($o -join ' / ')
}

# Roda o accoreconsole num arquivo (sempre numa copia) e devolve os fatos brutos. Nunca lanca erro.
# $versao so vem para o DWG (cabecalho); no DXF fica vazia.
function Conferir-Arquivo([string]$arquivo, [string]$versao) {
    $origem = Join-Path $pastaDesenhos $arquivo
    $copia = Join-Path $pastaTrabalho $arquivo
    $nomeBase = [System.IO.Path]::GetFileNameWithoutExtension($arquivo)
    $adtTrab = Join-Path $pastaTrabalho ($nomeBase + '.adt')
    $adtDestino = Join-Path $pastaAudit ($arquivo + '.adt')
    $fatoArq = Join-Path $pastaFatos ($arquivo + '.txt')
    $logArq = Join-Path $pastaLogs ($arquivo + '.txt')
    $scr = Join-Path $pastaTrabalho ('conferir-' + [guid]::NewGuid().ToString('N') + '.scr')
    $logOut = $scr + '.out'
    $logErr = $scr + '.err'
    $cronometro = [System.Diagnostics.Stopwatch]::StartNew()
    $r = [pscustomobject]@{
        Arquivo = $arquivo; Versao = $versao; Timeout = $false; Saida = $null; Segundos = 0; Fatos = (Ler-Fatos @())
        Log = ''; ErrosAudit = $null; Recuperacao = $false; LinhaRecuperacao = ''; Aviso = $false
        Cabecalho = ''; AdtOk = $false; Erro = ''
    }

    try {
        Copy-Item -LiteralPath $origem -Destination $copia -Force
        if ($versao) { $r.Cabecalho = Ler-Cabecalho $copia }
        if (Test-Path -LiteralPath $fatoArq) { Remove-Item -LiteralPath $fatoArq -Force }
        Gravar-Scr $modelo ($fatoArq.Replace('\', '/')) $scr
        if ($Teste) {
            Write-Host '--- roteiro .scr gerado ---' -ForegroundColor DarkGray
            Write-Host ([System.IO.File]::ReadAllText($scr, $ansi)) -NoNewline
            Write-Host '---------------------------' -ForegroundColor DarkGray
        }

        # Mesma chamada da auditoria ja rodada no AutoCAD 2020: /i desenho, /s roteiro, /l en-US.
        $argumentos = '/i "' + $copia + '" /s "' + $scr + '" /l en-US'
        $proc = Start-Process -FilePath $AutoCAD -ArgumentList $argumentos -WorkingDirectory $pastaTrabalho `
            -WindowStyle Hidden -PassThru -RedirectStandardOutput $logOut -RedirectStandardError $logErr
        $null = $proc.Handle

        if (-not $proc.WaitForExit($TimeoutSegundos * 1000)) {
            try { $proc.Kill() } catch { }
            $null = $proc.WaitForExit(5000)
            $r.Timeout = $true
        }
        else {
            $r.Saida = $proc.ExitCode
        }

        $textoOut = Ler-Log $logOut
        $textoErr = Ler-Log $logErr
        $partes = @()
        if ($textoOut) { $partes += $textoOut }
        if ($textoErr) { $partes += '--- erros ---'; $partes += $textoErr }
        $r.Log = $partes -join "`r`n"
        [System.IO.File]::WriteAllText($logArq, $r.Log, (New-Object System.Text.UTF8Encoding($true)))

        # O nome do proprio arquivo sai antes de procurar sinais (um nome com "invalido" nao reprova sozinho).
        # Guarda a linha do log que casou, para o motivo mostrar qual foi.
        foreach ($linhaLog in @($r.Log -split "`r?`n")) {
            if ([regex]::IsMatch($linhaLog.Replace($arquivo, ''), $padraoRecuperacao)) {
                $r.LinhaRecuperacao = $linhaLog.Trim()
                break
            }
        }
        $r.Recuperacao = ($r.LinhaRecuperacao.Length -gt 0)
        $r.Aviso = [regex]::IsMatch($r.Log.Replace($arquivo, ''), $padraoAviso)

        $m = [regex]::Match($r.Log, 'Total errors found\s+(\d+)\s+fixed\s+\d+')
        if (-not $m.Success) { $m = [regex]::Match($r.Log, 'Total de erros encontrados\s+(\d+)') }
        if ($m.Success) { $r.ErrosAudit = [int]$m.Groups[1].Value }

        $textoFatos = Ler-Log $fatoArq
        $linhasFatos = @($textoFatos -split "`r?`n" | Where-Object { $_.Trim().Length -gt 0 })
        $r.Fatos = Ler-Fatos $linhasFatos

        if ($Teste) {
            Write-Host '--- log do accoreconsole ---' -ForegroundColor DarkGray
            Write-Host $r.Log
            Write-Host '----------------------------' -ForegroundColor DarkGray
        }
    }
    catch {
        $r.Erro = $_.Exception.Message
    }
    finally {
        try {
            if (Test-Path -LiteralPath $adtTrab -PathType Leaf) {
                Copy-Item -LiteralPath $adtTrab -Destination $adtDestino -Force
                $r.AdtOk = $true
            }
        }
        catch { }
        Remove-Item -LiteralPath $copia, $adtTrab, $scr, $logOut, $logErr -Force -ErrorAction SilentlyContinue
    }

    $cronometro.Stop()
    $r.Segundos = [math]::Round($cronometro.Elapsed.TotalSeconds, 1)
    return $r
}

# Grava o resumo.csv inteiro a cada item. Se o Excel estiver com ele aberto, nao derruba o script:
# devolve $false e tenta de novo no item seguinte e no fim.
function Gravar-Resumo {
    try {
        $linhasResumo | Export-Csv -LiteralPath $csvResumo -NoTypeInformation -Delimiter ';' -Encoding UTF8
        return $true
    }
    catch {
        Write-Host 'Aviso: nao consegui gravar o resumo.csv agora (feche o Excel se ele estiver aberto). Tento de novo no proximo item.' -ForegroundColor Yellow
        return $false
    }
}

function Mostrar-Veredito([string]$veredito, $r, $motivos) {
    $cor = 'Red'
    if ($veredito -eq 'APROVADO' -or $veredito -eq 'REFERENCIA') { $cor = 'Green' }
    Write-Host ('    -> ' + $veredito + ' (' + $r.Segundos + ' s)') -ForegroundColor $cor
    foreach ($mot in @($motivos)) {
        if ($mot) { Write-Host ('       motivo: ' + $mot) -ForegroundColor $cor }
    }
}

# ---------------------------------------------------------------- programa principal

$inicio = Get-Date
Write-Host ''
Write-Host 'Conferencia de DWG no AutoCAD (primeira versao, nao testada num AutoCAD real)' -ForegroundColor Cyan

if (-not (Test-Path -LiteralPath $AutoCAD -PathType Leaf)) {
    Encerrar ('Nao achei o accoreconsole.exe em: ' + $AutoCAD + '. Use -AutoCAD "caminho\accoreconsole.exe".') 2
}
if (-not (Test-Path -LiteralPath $manifesto -PathType Leaf)) {
    Encerrar ('Nao achei manifesto.csv na pasta: ' + $raiz) 2
}
if (-not (Test-Path -LiteralPath $pastaDesenhos -PathType Container)) {
    Encerrar ('Nao achei a pasta desenhos em: ' + $raiz) 2
}
if (-not (Test-Path -LiteralPath $modeloCaminho -PathType Leaf)) {
    Encerrar ('Nao achei conferir-modelo.scr ao lado do script: ' + $modeloCaminho) 2
}
if (-not (Caminho-Cabe-Em-Ansi $raiz)) {
    Encerrar 'O caminho da pasta tem caracteres que o roteiro em ANSI nao suporta. Use uma pasta sem acentos (ex.: C:\prova-dwg).' 2
}
$modelo = [System.IO.File]::ReadAllText($modeloCaminho, $ansi)

$brutas = @(Import-Csv -LiteralPath $manifesto -Delimiter ';')
if ($brutas.Count -eq 0) { Encerrar 'manifesto.csv nao tem linhas.' 2 }
$cabecalho = @($brutas[0].PSObject.Properties.Name)
foreach ($coluna in @('arquivo', 'amostra', 'versao', 'tipo')) {
    if ($cabecalho -notcontains $coluna) {
        Encerrar ('manifesto.csv sem a coluna ' + $coluna + '. Cabecalho esperado: arquivo;amostra;versao;tipo') 2
    }
}

$itens = @()
$problemas = @()
foreach ($b in $brutas) {
    $it = [pscustomobject]@{
        arquivo = ([string]$b.arquivo).Trim()
        amostra = ([string]$b.amostra).Trim()
        versao  = ([string]$b.versao).Trim()
        tipo    = ([string]$b.tipo).Trim().ToLowerInvariant()
    }
    if ($it.tipo -ne 'dxf' -and $it.tipo -ne 'dwg') { $problemas += ('tipo invalido: ' + $it.arquivo) }
    elseif ($it.arquivo.Length -eq 0 -or $it.amostra.Length -eq 0) { $problemas += 'linha sem arquivo ou sem amostra' }
    elseif (-not (Test-Path -LiteralPath (Join-Path $pastaDesenhos $it.arquivo) -PathType Leaf)) { $problemas += ('nao achei em desenhos: ' + $it.arquivo) }
    elseif ($it.tipo -eq 'dwg' -and -not $codigoVersao.ContainsKey($it.versao)) { $problemas += ('versao de DWG sem codigo conhecido (use 2000, 2010, 2013 ou 2018): ' + $it.arquivo) }
    $itens += $it
}
$repetidos = @($itens | Group-Object arquivo | Where-Object { $_.Count -gt 1 })
if ($repetidos.Count -gt 0) { $problemas += ('arquivo repetido no manifesto: ' + $repetidos[0].Name) }
if ($problemas.Count -gt 0) {
    Encerrar ('Manifesto com problemas (antes de abrir o AutoCAD): ' + (($problemas | Select-Object -First 10) -join '; ')) 2
}

$selecionados = $itens
if ($Teste) {
    $alvo = @($itens | Where-Object { $_.tipo -eq 'dwg' -and $_.versao -eq '2018' } | Select-Object -First 1)
    if ($alvo.Count -eq 0) { $alvo = @($itens | Where-Object { $_.tipo -eq 'dwg' } | Select-Object -First 1) }
    if ($alvo.Count -eq 0) { Encerrar 'MODO TESTE: nao ha nenhum DWG no manifesto.' 2 }
    $selecionados = @($itens | Where-Object { $_.amostra -eq $alvo[0].amostra -and ($_.tipo -eq 'dxf' -or $_.arquivo -eq $alvo[0].arquivo) })
    Write-Host ('MODO TESTE: so a amostra ' + $alvo[0].amostra + ' (' + $alvo[0].arquivo + ' e o DXF dela).') -ForegroundColor Yellow
}
$grupos = @($selecionados | Group-Object amostra)
$total = $selecionados.Count
$totalDwg = @($selecionados | Where-Object { $_.tipo -eq 'dwg' }).Count
Write-Host ('Pasta: ' + $raiz)
Write-Host ('Arquivos: ' + $total + ' (' + $totalDwg + ' DWG e ' + ($total - $totalDwg) + ' DXF), limite de ' + $TimeoutSegundos + ' s cada')
Write-Host ''

# Apaga o resultado da conferencia anterior (criado por este script). Trabalho presa: encerra com aviso.
if (Test-Path -LiteralPath $pastaTrabalho) {
    try { Remove-Item -LiteralPath $pastaTrabalho -Recurse -Force }
    catch {
        Encerrar ('A pasta ' + $pastaTrabalho + ' esta presa (o AutoCAD pode ainda ter um desenho aberto). Feche o AutoCAD e rode de novo.') 2
    }
}
try {
    if (Test-Path -LiteralPath $resultado) { Remove-Item -LiteralPath $resultado -Recurse -Force }
    if (Test-Path -LiteralPath $zipSaida) { Remove-Item -LiteralPath $zipSaida -Force }
}
catch {
    Encerrar 'Nao consegui apagar o resultado anterior: feche o Excel e os arquivos da pasta resultado e rode de novo.' 2
}
foreach ($pasta in @($pastaFatos, $pastaLogs, $pastaAudit, $pastaTrabalho)) {
    New-Item -ItemType Directory -Force -Path $pasta | Out-Null
}

$linhasResumo = New-Object 'System.Collections.Generic.List[object]'
$resultadosDwg = New-Object 'System.Collections.Generic.List[object]'
$contador = 0
$avisoAdt = $false

try {
    foreach ($grupo in $grupos) {
        $amostra = $grupo.Name
        $dxfs = @($grupo.Group | Where-Object { $_.tipo -eq 'dxf' })
        $dwgs = @($grupo.Group | Where-Object { $_.tipo -eq 'dwg' })

        # Sem um DXF unico, o DWG da amostra nao tem base para comparar.
        $base = [pscustomobject]@{ Valida = $false; Veredito = 'SEM BASE'; Motivos = @('sem DXF na amostra'); Fatos = $null }
        if ($dxfs.Count -gt 1) { $base.Motivos = @('mais de um DXF na amostra') }

        foreach ($dx in $dxfs) {
            $contador++
            Write-Host ('[' + $contador + '/' + $total + '] dxf ' + $dx.arquivo + ' (amostra ' + $amostra + ')')
            $rx = Conferir-Arquivo $dx.arquivo ''
            $vx = Avaliar-Base $rx
            if ($rx.Timeout -or -not $rx.Fatos.Fim) { $avisoAdt = $true }
            if ($dxfs.Count -eq 1) { $base = $vx }
            Mostrar-Veredito $vx.Veredito $rx $vx.Motivos
            $linhasResumo.Add([pscustomobject]@{
                    arquivo     = $dx.arquivo
                    amostra     = $amostra
                    versao      = $dx.versao
                    veredito    = $vx.Veredito
                    motivos     = ($vx.Motivos -join ', ')
                    erros_audit = (Erros-Texto $rx)
                    segundos    = $rx.Segundos
                    observacao  = (Observacao $rx $false)
                })
            $null = Gravar-Resumo
        }

        foreach ($dw in $dwgs) {
            $contador++
            Write-Host ('[' + $contador + '/' + $total + '] dwg ' + $dw.arquivo + ' (versao ' + $dw.versao + ', amostra ' + $amostra + ')')
            $rd = Conferir-Arquivo $dw.arquivo $dw.versao
            $vd = Avaliar-Dwg $rd $base
            if ($rd.Timeout -or -not $rd.Fatos.Fim) { $avisoAdt = $true }
            Mostrar-Veredito $vd.Veredito $rd $vd.Motivos
            $linhasResumo.Add([pscustomobject]@{
                    arquivo     = $dw.arquivo
                    amostra     = $amostra
                    versao      = $dw.versao
                    veredito    = $vd.Veredito
                    motivos     = ($vd.Motivos -join ', ')
                    erros_audit = (Erros-Texto $rd)
                    segundos    = $rd.Segundos
                    observacao  = (Observacao $rd $true)
                })
            $null = Gravar-Resumo
            $resultadosDwg.Add([pscustomobject]@{ arquivo = $dw.arquivo; versao = $dw.versao; veredito = $vd.Veredito })
        }
    }
}
finally {
    if (Test-Path -LiteralPath $pastaTrabalho) { Remove-Item -LiteralPath $pastaTrabalho -Recurse -Force -ErrorAction SilentlyContinue }
}

$naoAprovados = @($resultadosDwg | Where-Object { $_.veredito -ne 'APROVADO' }).Count
$testeOk = ($resultadosDwg.Count -gt 0 -and $naoAprovados -eq 0)

# Nova tentativa do resumo.csv no fim.
if (-not (Gravar-Resumo)) {
    Write-Host 'Aviso: o resumo.csv nao foi gravado (feche o Excel se ele estiver aberto e rode de novo).' -ForegroundColor Yellow
}

# ---------------------------------------------------------------- resumo por versao
$linhasTxt = @()
if ($Teste) {
    $linhasTxt += 'MODO TESTE: uma amostra so. NAO vale como aprovacao.'
    if ($testeOk) { $linhasTxt += 'situacao: TESTE OK' } else { $linhasTxt += 'situacao: TESTE COM FALHA' }
    $linhasTxt += ''
}
$linhasTxt += 'Veredito por versao (so DWG). Uma versao so e APROVADA se todos os arquivos dela forem APROVADO.'
$linhasTxt += ''
foreach ($g in @($resultadosDwg | Group-Object versao)) {
    $tot = $g.Count
    $ap = @($g.Group | Where-Object { $_.veredito -eq 'APROVADO' }).Count
    $re = @($g.Group | Where-Object { $_.veredito -eq 'REPROVADO' }).Count
    $sb = @($g.Group | Where-Object { $_.veredito -eq 'SEM BASE' }).Count
    $situacao = 'NAO APROVADA'
    if ($ap -eq $tot) { $situacao = 'APROVADA' }
    if ($Teste) { $situacao = 'SO TESTE' }
    $linhasTxt += ('versao ' + $g.Name + ': ' + $situacao + ' (' + $ap + ' APROVADO, ' + $re + ' REPROVADO, ' + $sb + ' SEM BASE, de ' + $tot + ')')
    foreach ($f in @($g.Group | Where-Object { $_.veredito -ne 'APROVADO' })) {
        $linhasTxt += ('  ' + $f.arquivo + ': ' + $f.veredito)
    }
}
try {
    Set-Content -LiteralPath $txtResumo -Value $linhasTxt -Encoding UTF8
}
catch {
    Write-Host ('Aviso: nao consegui gravar o resumo.txt (' + $_.Exception.Message + '). O resumo aparece na tela e o zip sai mesmo assim.') -ForegroundColor Yellow
}

$duracao = (Get-Date) - $inicio
Write-Host ''
Write-Host '================ RESUMO ================' -ForegroundColor Cyan
foreach ($l in $linhasTxt) { Write-Host $l }
Write-Host ('Tempo total: ' + [math]::Round($duracao.TotalMinutes, 1) + ' minutos')
Write-Host ('Resumo CSV:  ' + $csvResumo)
Write-Host ('Resumo TXT:  ' + $txtResumo)
if ($avisoAdt) {
    Write-Host 'Houve tempo esgotado ou arquivo sem fim. Se o AutoCAD passar a criar arquivos .adt, digite AUDITCTL no AutoCAD e responda 0.' -ForegroundColor Yellow
}

try {
    Compress-Archive -LiteralPath $resultado -DestinationPath $zipSaida -Force -ErrorAction Stop
    if (-not (Test-Path -LiteralPath $zipSaida -PathType Leaf)) { throw 'o zip nao foi criado' }
    Write-Host ('Zip para devolver: ' + $zipSaida)
}
catch {
    Write-Host ('Aviso: nao consegui gerar o zip (' + $_.Exception.Message + '). Compacte a pasta resultado a mao e devolva esse zip.') -ForegroundColor Yellow
}

Pausar
if ($resultadosDwg.Count -gt 0 -and $naoAprovados -eq 0) { exit 0 } else { exit 1 }
