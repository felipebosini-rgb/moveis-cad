<#
.SYNOPSIS
  Gera DWG de referencia a partir de DXF, em varias versoes, usando o accoreconsole do AutoCAD 2020.

.DESCRIPTION
  Para cada .dxf da pasta -Entrada (sem entrar em subpastas) e para cada versao
  (2000, 2004, 2007, 2010, 2013, 2018), abre o DXF no accoreconsole e grava um DWG.
  Resultado: <Saida>\<versao>\<nome>.dwg, mais uma copia do DXF em <Saida>\dxf\<nome>.dxf
  (par DXF/DWG com o mesmo nome) e o log log-geracao.csv.
  Sucesso = o accoreconsole terminou com codigo de saida 0, o .dwg existe, tem mais de 1 KB
  e os 6 primeiros bytes sao o codigo da versao (AC1015, AC1018, AC1021, AC1024, AC1027,
  AC1032), e o log nao indica que o DXF deixou de abrir. Em tempo esgotado ou falha, o .dwg
  parcial e apagado (para o -Retomar nunca aceitar um arquivo cortado).

  PRIMEIRA VERSAO, NAO TESTADA NUM AUTOCAD REAL. Rode primeiro com -Teste.
  Compativel com Windows PowerShell 5.1 e com PowerShell 7 (a pagina de codigo ANSI do .scr e
  escolhida de forma explicita, nao pelo padrao de cada versao).

.PARAMETER Entrada
  Pasta com os .dxf. Padrao: C:\Projetos\CAD-Consultoria\testes\dxf

.PARAMETER Saida
  Pasta de saida. Padrao: pasta "dwg-referencia" na Area de Trabalho.

.PARAMETER AutoCAD
  Caminho do accoreconsole.exe. Padrao: AutoCAD 2020 em Program Files.

.PARAMETER Teste
  So o primeiro arquivo, so a versao 2018, e mostra o log do accoreconsole na tela.

.PARAMETER TimeoutSegundos
  Tempo maximo por arquivo e versao; passou disso, o processo e encerrado. Padrao: 120.

.PARAMETER Retomar
  Pula o que ja existe na saida com a assinatura certa e mais de 1 KB (para continuar depois de
  uma interrupcao).

.PARAMETER IdiomaIngles
  Acrescenta /l en-US na chamada do accoreconsole. Desligado por padrao: os comandos do .scr ja
  usam o prefixo "_" (valem em qualquer idioma) e, numa instalacao sem o pacote de idioma
  ingles, o /l pode impedir o accoreconsole de abrir. Ligue so se o -Teste mostrar comandos
  nao reconhecidos.

.PARAMETER SemPausa
  Nao pede Enter no fim (util ao rodar de um terminal).
#>
[CmdletBinding()]
param(
    [string]$Entrada = 'C:\Projetos\CAD-Consultoria\testes\dxf',
    [string]$Saida = (Join-Path ([Environment]::GetFolderPath('Desktop')) 'dwg-referencia'),
    [string]$AutoCAD = 'C:\Program Files\Autodesk\AutoCAD 2020\accoreconsole.exe',
    [int]$TimeoutSegundos = 120,
    [switch]$Teste,
    [switch]$Retomar,
    [switch]$IdiomaIngles,
    [switch]$SemPausa
)

$ErrorActionPreference = 'Stop'

# Menor tamanho aceito para um .dwg gerado (um desenho cortado ou vazio fica abaixo disso).
$tamanhoMinimo = 1024

# Pagina de codigo ANSI do sistema, escolhida de forma explicita: no Windows PowerShell 5.1,
# [Text.Encoding]::Default e a pagina ANSI, mas no PowerShell 7 e UTF-8 (a checagem de caminho e a
# gravacao do .scr passariam a ver UTF-8, que o AutoCAD nao le assim).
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

# Versao do DWG (como o AutoCAD 2020 pede no SAVEAS) e codigo gravado nos 6 primeiros bytes.
$todasVersoes = @(
    [pscustomobject]@{ Nome = '2000'; Codigo = 'AC1015' },
    [pscustomobject]@{ Nome = '2004'; Codigo = 'AC1018' },
    [pscustomobject]@{ Nome = '2007'; Codigo = 'AC1021' },
    [pscustomobject]@{ Nome = '2010'; Codigo = 'AC1024' },
    [pscustomobject]@{ Nome = '2013'; Codigo = 'AC1027' },
    [pscustomobject]@{ Nome = '2018'; Codigo = 'AC1032' }
)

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

# Le os 6 primeiros bytes do arquivo como texto ('' se o arquivo for menor).
function Ler-Assinatura([string]$Caminho) {
    $fs = [System.IO.File]::Open($Caminho, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    try {
        $buf = New-Object byte[] 6
        $lidos = $fs.Read($buf, 0, 6)
    }
    finally {
        $fs.Close()
    }
    if ($lidos -lt 6) { return '' }
    return [System.Text.Encoding]::ASCII.GetString($buf)
}

# Le um log do accoreconsole como texto. A saida dele costuma ser UTF-16LE (as vezes sem BOM), que o
# Get-Content leria como ANSI, com caracteres NUL no meio: detecta o UTF-16 pelo BOM ou pelos bytes
# zero alternados e le como Unicode; senao le como ANSI.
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

# O .scr e gravado em ANSI; caracteres fora da pagina de codigo viram '?'. Avisa antes.
function Caminho-Cabe-Em-Ansi([string]$Texto) {
    return ($ansi.GetString($ansi.GetBytes($Texto)) -ceq $Texto)
}

# Monta o .scr: tira comentarios (;) e linhas em branco (linha em branco = Enter no AutoCAD),
# troca os marcadores e termina com quebra de linha. Grava em ANSI ($ansi), sem BOM.
function Gravar-Scr([string]$Modelo, [string]$Formato, [string]$CaminhoDwg, [string]$CaminhoScr) {
    $linhasScr = New-Object 'System.Collections.Generic.List[string]'
    foreach ($linha in ($Modelo -split "`r?`n")) {
        $t = $linha.Trim()
        if ($t.Length -eq 0) { continue }
        if ($t.StartsWith(';')) { continue }
        $linhasScr.Add($t.Replace('{FORMATO}', $Formato).Replace('{SAIDA}', $CaminhoDwg))
    }
    $texto = ($linhasScr -join "`r`n") + "`r`n"
    [System.IO.File]::WriteAllText($CaminhoScr, $texto, $ansi)
}

# Gera um DWG de uma versao. Devolve um objeto com o resultado (nunca lanca erro).
function Converter-Um($Dxf, $Versao, [string]$PastaTrabalho, [string]$Modelo) {
    $base = [System.IO.Path]::GetFileNameWithoutExtension($Dxf.Name)
    $pastaVersao = Join-Path $Saida $Versao.Nome
    $pastaLog = Join-Path (Join-Path $Saida 'logs') $Versao.Nome
    $dwg = Join-Path $pastaVersao ($base + '.dwg')
    $logArq = Join-Path $pastaLog ($base + '.txt')
    $scr = Join-Path $PastaTrabalho ($Versao.Nome + '-' + [guid]::NewGuid().ToString('N') + '.scr')
    $logOut = $scr + '.out'
    $logErr = $scr + '.err'
    $cronometro = [System.Diagnostics.Stopwatch]::StartNew()
    $resultado = 'ERRO'
    $lido = ''
    $mensagem = ''
    $tamanho = 0

    try {
        New-Item -ItemType Directory -Force -Path $pastaVersao | Out-Null
        New-Item -ItemType Directory -Force -Path $pastaLog | Out-Null

        if ($Retomar -and (Test-Path -LiteralPath $dwg -PathType Leaf)) {
            $lido = Ler-Assinatura $dwg
            $tamanho = (Get-Item -LiteralPath $dwg).Length
            if (($lido -ceq $Versao.Codigo) -and ($tamanho -gt $tamanhoMinimo)) {
                $resultado = 'OK'
                $mensagem = 'ja existia (retomado)'
                return [pscustomobject]@{ Resultado = $resultado; Lido = $lido; Tamanho = $tamanho; Segundos = 0; Mensagem = $mensagem; Log = $logArq }
            }
        }

        if (-not (Caminho-Cabe-Em-Ansi $dwg)) {
            $mensagem = 'caminho de saida tem caracteres que o .scr em ANSI nao suporta; use uma pasta de saida sem acentos'
            return [pscustomobject]@{ Resultado = 'ERRO'; Lido = ''; Tamanho = 0; Segundos = 0; Mensagem = $mensagem; Log = $logArq }
        }

        # Saida anterior que nao serve (assinatura errada ou pequena demais, p.ex. cortada) tambem sai daqui.
        $lido = ''
        $tamanho = 0
        # Apaga saida anterior: se existisse, o SAVEAS perguntaria "substituir?" e travaria o script.
        if (Test-Path -LiteralPath $dwg) { Remove-Item -LiteralPath $dwg -Force }

        Gravar-Scr $Modelo $Versao.Nome $dwg $scr
        if ($Teste) {
            Write-Host '--- script .scr gerado ---' -ForegroundColor DarkGray
            Write-Host ([System.IO.File]::ReadAllText($scr, $ansi)) -NoNewline
            Write-Host '--------------------------' -ForegroundColor DarkGray
        }

        # /i = desenho de entrada, /s = script; /l en-US (idioma dos comandos) so com -IdiomaIngles
        $argumentos = '/i "' + $Dxf.FullName + '" /s "' + $scr + '"'
        if ($IdiomaIngles) { $argumentos += ' /l en-US' }
        $proc = Start-Process -FilePath $AutoCAD -ArgumentList $argumentos -WorkingDirectory $PastaTrabalho `
            -NoNewWindow -PassThru -RedirectStandardOutput $logOut -RedirectStandardError $logErr
        $null = $proc.Handle   # garante que o ExitCode fique disponivel no Windows PowerShell 5.1

        $terminou = $proc.WaitForExit($TimeoutSegundos * 1000)
        if (-not $terminou) {
            try { $proc.Kill() } catch { }
            $null = $proc.WaitForExit(5000)
            $resultado = 'TIMEOUT'
            $mensagem = 'passou de ' + $TimeoutSegundos + ' s; processo encerrado; .dwg parcial apagado'
        }
        else {
            $saiu = $proc.ExitCode
            if (-not (Test-Path -LiteralPath $dwg -PathType Leaf)) {
                $resultado = 'FALHA'
                $mensagem = 'o .dwg nao foi gerado (codigo de saida ' + $saiu + ')'
            }
            else {
                $tamanho = (Get-Item -LiteralPath $dwg).Length
                $lido = Ler-Assinatura $dwg
                if ($saiu -ne 0) {
                    $resultado = 'FALHA'
                    $mensagem = 'o accoreconsole terminou com codigo de saida ' + $saiu + ' (esperado 0); .dwg apagado'
                }
                elseif ($lido -cne $Versao.Codigo) {
                    $resultado = 'FALHA'
                    $mensagem = 'assinatura "' + $lido + '" em vez de "' + $Versao.Codigo + '"; .dwg apagado'
                }
                elseif ($tamanho -le $tamanhoMinimo) {
                    $resultado = 'FALHA'
                    $mensagem = 'o .dwg tem so ' + $tamanho + ' bytes (minimo aceito: mais de ' + $tamanhoMinimo + '); .dwg apagado'
                }
                else {
                    $resultado = 'OK'
                }
            }
        }

        # Junta a saida e os erros do accoreconsole num log por arquivo e versao.
        $partes = @()
        $textoOut = Ler-Log $logOut
        $textoErr = Ler-Log $logErr
        if ($textoOut) { $partes += $textoOut }
        if ($textoErr) {
            $partes += '--- erros ---'
            $partes += $textoErr
        }
        [System.IO.File]::WriteAllText($logArq, ($partes -join "`r`n"), (New-Object System.Text.UTF8Encoding($true)))

        # DXF que nao abriu: o SAVEAS ainda grava um desenho vazio com a assinatura certa. Procura no log
        # frases de falha ao abrir (nao verificado num AutoCAD real: o -Teste mostra o log para ajustar).
        if ($resultado -eq 'OK') {
            $falhaAoAbrir = '(?i)(cannot open|can''t open|could not open|unable to open|failed to open|not a valid (drawing|dxf)|invalid dxf|nao foi possivel abrir|n.o foi poss.vel abrir|erro ao abrir)'
            if (($textoOut + "`n" + $textoErr) -match $falhaAoAbrir) {
                $resultado = 'FALHA'
                $mensagem = 'o log do accoreconsole indica que o DXF nao abriu; .dwg apagado'
            }
        }
        # Falha ou tempo esgotado: nenhum .dwg parcial fica na saida (o -Retomar so conhece o que deu certo).
        if ($resultado -ne 'OK') {
            Remove-Item -LiteralPath $dwg -Force -ErrorAction SilentlyContinue
        }
        if ($Teste) {
            Write-Host '--- log do accoreconsole ---' -ForegroundColor DarkGray
            Write-Host ($partes -join "`r`n")
            Write-Host '----------------------------' -ForegroundColor DarkGray
        }
    }
    catch {
        $resultado = 'ERRO'
        $mensagem = $_.Exception.Message
        Remove-Item -LiteralPath $dwg -Force -ErrorAction SilentlyContinue
    }
    finally {
        Remove-Item -LiteralPath $scr, $logOut, $logErr -Force -ErrorAction SilentlyContinue
    }

    $cronometro.Stop()
    return [pscustomobject]@{
        Resultado = $resultado
        Lido      = $lido
        Tamanho   = $tamanho
        Segundos  = [math]::Round($cronometro.Elapsed.TotalSeconds, 1)
        Mensagem  = $mensagem
        Log       = $logArq
    }
}

# ---------------------------------------------------------------- programa principal

$inicio = Get-Date
Write-Host ''
Write-Host 'Gerador de DWG de referencia (primeira versao, nao testada num AutoCAD real)' -ForegroundColor Cyan

if (-not (Test-Path -LiteralPath $AutoCAD -PathType Leaf)) {
    Encerrar ('Nao achei o accoreconsole.exe em: ' + $AutoCAD + '. Use -AutoCAD "caminho\accoreconsole.exe".') 2
}
if (-not (Test-Path -LiteralPath $Entrada -PathType Container)) {
    Encerrar ('A pasta de entrada nao existe: ' + $Entrada + '. Use -Entrada "pasta".') 2
}
$modeloCaminho = Join-Path $PSScriptRoot 'regravar-modelo.scr'
if (-not (Test-Path -LiteralPath $modeloCaminho -PathType Leaf)) {
    Encerrar ('Nao achei regravar-modelo.scr ao lado do script: ' + $modeloCaminho) 2
}
$modelo = [System.IO.File]::ReadAllText($modeloCaminho, $ansi)

$arquivos = @(Get-ChildItem -LiteralPath $Entrada -File | Where-Object { $_.Extension -ieq '.dxf' } | Sort-Object Name)
if ($arquivos.Count -eq 0) {
    Encerrar ('Nenhum .dxf na pasta: ' + $Entrada) 2
}

$versoes = $todasVersoes
if ($Teste) {
    $arquivos = @($arquivos[0])
    $versoes = @($todasVersoes | Where-Object { $_.Nome -eq '2018' })
    Write-Host 'MODO TESTE: so o primeiro arquivo e so a versao 2018.' -ForegroundColor Yellow
}

$pastaDxf = Join-Path $Saida 'dxf'
New-Item -ItemType Directory -Force -Path $pastaDxf | Out-Null
$pastaTrabalho = Join-Path ([System.IO.Path]::GetTempPath()) ('gerar-dwg-referencia-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $pastaTrabalho | Out-Null

$total = $arquivos.Count * $versoes.Count
Write-Host ('Entrada: ' + $Entrada + '  (' + $arquivos.Count + ' arquivos .dxf)')
Write-Host ('Saida:   ' + $Saida)
Write-Host ('Versoes: ' + (($versoes | ForEach-Object { $_.Nome }) -join ', ') + '  => ' + $total + ' gravacoes, limite de ' + $TimeoutSegundos + ' s cada')
Write-Host ''

$linhasLog = New-Object 'System.Collections.Generic.List[object]'
$csv = Join-Path $Saida 'log-geracao.csv'
$contador = 0

try {
    foreach ($arq in $arquivos) {
        $base = [System.IO.Path]::GetFileNameWithoutExtension($arq.Name)
        # Copia o DXF para <Saida>\dxf, menos quando a origem e o proprio destino (-Entrada dentro da saida):
        # copiar um arquivo sobre ele mesmo da erro. Uma falha na copia vira aviso, nao derruba o script.
        $destinoDxf = Join-Path $pastaDxf ($base + '.dxf')
        if ([System.IO.Path]::GetFullPath($arq.FullName) -ine [System.IO.Path]::GetFullPath($destinoDxf)) {
            try { Copy-Item -LiteralPath $arq.FullName -Destination $destinoDxf -Force }
            catch { Write-Host ('Aviso: nao consegui copiar ' + $arq.Name + ' para a pasta dxf: ' + $_.Exception.Message) -ForegroundColor Yellow }
        }

        foreach ($v in $versoes) {
            $contador++
            Write-Host ('[' + $contador + '/' + $total + '] ' + $v.Nome + '  ' + $arq.Name + ' ... ') -NoNewline
            $r = Converter-Um $arq $v $pastaTrabalho $modelo
            $cor = 'Green'
            if ($r.Resultado -ne 'OK') { $cor = 'Red' }
            $extra = ''
            if ($r.Mensagem) { $extra = ' - ' + $r.Mensagem }
            Write-Host ($r.Resultado + ' (' + $r.Segundos + ' s)' + $extra) -ForegroundColor $cor

            $linhasLog.Add([pscustomobject]@{
                    arquivo         = $arq.Name
                    versao          = $v.Nome
                    codigo_esperado = $v.Codigo
                    resultado       = $r.Resultado
                    codigo_lido     = $r.Lido
                    tamanho_bytes   = $r.Tamanho
                    segundos        = $r.Segundos
                    mensagem        = $r.Mensagem
                })
            # Regrava o CSV a cada item: se interromper no meio, o que ja foi feito fica registrado.
            $linhasLog | Export-Csv -LiteralPath $csv -NoTypeInformation -Encoding UTF8
        }
    }
}
finally {
    Remove-Item -LiteralPath $pastaTrabalho -Recurse -Force -ErrorAction SilentlyContinue
}

# ---------------------------------------------------------------- resumo
$duracao = (Get-Date) - $inicio
$ok = @($linhasLog | Where-Object { $_.resultado -eq 'OK' }).Count
$falhas = @($linhasLog | Where-Object { $_.resultado -ne 'OK' })

Write-Host ''
Write-Host '================ RESUMO ================' -ForegroundColor Cyan
Write-Host ('Gravacoes tentadas: ' + $linhasLog.Count)
Write-Host ('Com sucesso:        ' + $ok)
Write-Host ('Com falha:          ' + $falhas.Count)
foreach ($v in $versoes) {
    $deste = @($linhasLog | Where-Object { $_.versao -eq $v.Nome })
    $dosOk = @($deste | Where-Object { $_.resultado -eq 'OK' }).Count
    Write-Host ('  ' + $v.Nome + ' (' + $v.Codigo + '): ' + $dosOk + ' de ' + $deste.Count)
}
if ($falhas.Count -gt 0) {
    Write-Host 'Falhas:' -ForegroundColor Red
    foreach ($f in $falhas) {
        Write-Host ('  ' + $f.versao + '  ' + $f.arquivo + '  ' + $f.resultado + '  ' + $f.mensagem) -ForegroundColor Red
    }
}
Write-Host ('Tempo total: ' + [math]::Round($duracao.TotalMinutes, 1) + ' minutos')
Write-Host ('Log CSV:     ' + $csv)
Write-Host ('Pasta:       ' + $Saida)

if ($falhas.Count -eq 0) { Encerrar '' 0 } else { Encerrar '' 1 }
