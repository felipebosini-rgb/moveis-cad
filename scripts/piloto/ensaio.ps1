# Ensaio do instalador e do programa no Windows (piloto simulado, etapa A1).
# Roda no runner windows-latest pelo workflow piloto-simulado.yml. Valer em pwsh 7 (pai) e
# Windows PowerShell 5.1 (processo do usuário comum): sem ?. ?? nem operador ternário.
# Ver scripts/piloto/README.md para o que não cobre.
#
#   ensaio.ps1 -Escopo todos   roda no próprio processo (administrador do runner)
#   ensaio.ps1 -Escopo mim     cria o usuário comum e chama este script de novo com -Interno
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('todos', 'mim')]
    [string]$Escopo,

    # Processo do usuário comum, chamado pelo pai. Não usar à mão.
    [switch]$Interno
)

$ErrorActionPreference = 'Stop'

# Processo do usuário comum (-Interno): ele herda do administrador as variáveis TEMP, APPDATA,
# LOCALAPPDATA e USERPROFILE, que não podem ser escritas por ele. Aponta todas para o perfil dele
# antes do primeiro Add-Type. Se isto falhar, grava o motivo em C:\piloto\saida e sai com 1.
if ($Interno) {
    try {
        # O pai é o pwsh 7, e o caminho de módulos dele esconde o Get-FileHash do Windows PowerShell 5.1.
        $env:PSModulePath = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\Modules'
        $perfil = [Environment]::GetFolderPath([Environment+SpecialFolder]::UserProfile)
        $env:USERPROFILE = $perfil
        $env:LOCALAPPDATA = Join-Path $perfil 'AppData\Local'
        $env:APPDATA = Join-Path $perfil 'AppData\Roaming'
        $env:TEMP = Join-Path $env:LOCALAPPDATA 'Temp'
        $env:TMP = $env:TEMP
        foreach ($pasta in @($env:LOCALAPPDATA, $env:APPDATA, $env:TEMP)) {
            New-Item -ItemType Directory -Force -Path $pasta | Out-Null
        }
    } catch {
        $pastaErro = 'C:\piloto\saida'
        New-Item -ItemType Directory -Force -Path $pastaErro | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $pastaErro 'mim-erro-inicial.txt'), ('falha antes do Add-Type: ' + $_.Exception.Message), (New-Object System.Text.UTF8Encoding -ArgumentList $false))
        exit 1
    }
}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
if (-not ('Piloto.Janela' -as [type])) {
    Add-Type -Namespace Piloto -Name Janela -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hWnd);'
}

# Pasta de trabalho: a mesma para os dois escopos. O usuário comum grava em $Saida pelo icacls.
$Base = 'C:\piloto'
$Saida = Join-Path $Base 'saida'
$Instalador010 = Join-Path $Base 'instalador-0.1.0.exe'
$Instalador011 = Join-Path $Base 'instalador-0.1.1.exe'
$ArqExemplo = Join-Path $Base 'exemplo-v26.axarq'
$Raiz = ''
if (-not $Interno) { $Raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }

if ($Escopo -eq 'todos') {
    $PastaInstalacao = Join-Path $env:ProgramFiles 'Axiordos\Arq'
    $RaizRegistro = 'HKLM:'
    $Atalho = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Axiordos Arq.lnk'
} else {
    $PastaInstalacao = Join-Path $env:LOCALAPPDATA 'Programs\Axiordos\Arq'
    $RaizRegistro = 'HKCU:'
    $Atalho = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Axiordos Arq.lnk'
}
$ExeInstalado = Join-Path $PastaInstalacao 'axiordos-arq.exe'
$ChaveDesinstalar = $RaizRegistro + '\Software\Microsoft\Windows\CurrentVersion\Uninstall\AxiordosArq'
$ChaveAxarq = $RaizRegistro + '\Software\Classes\.axarq'
$ChaveComando = $RaizRegistro + '\Software\Classes\AxiordosArq.Projeto\shell\open\command'
$PastaConfig = Join-Path $env:APPDATA 'AxiordosArq'
# Num perfil recém-criado a pasta Documentos pode ainda não existir, e o GetFolderPath devolve vazio.
$Documentos = [Environment]::GetFolderPath('MyDocuments')
if ([string]::IsNullOrEmpty($Documentos)) { $Documentos = Join-Path $env:USERPROFILE 'Documents' }
$ProjetoUsuario = Join-Path $Documentos 'Orçamento da José\projeto ção.axarq'

$script:Resultados = @()
$script:Detalhe = ''
$script:JanelaOk = $false
$script:AssociacaoOk = $false
$script:ModoProjeto = ''
$script:Projeto = $null
$script:ShaProjeto = ''
$script:ShaProjetoAntesAtualizar = ''
$script:ShaLicenca = ''
$script:ShaNovidade = ''

# ---------- Registro das conferências ----------

function Registrar {
    param([string]$Nome, $Ok, [string]$Detalhe = '')
    $script:Resultados += [pscustomobject]@{ nome = $Nome; ok = $Ok; detalhe = $Detalhe }
    Write-Host ("[" + $Ok + "] " + $Nome + " - " + $Detalhe)
}

# Cada conferência é um bloco que devolve $true, $false ou 'nao_coberto'. O erro dentro do bloco
# vira falha dessa conferência, e a execução segue para a próxima.
function Conferir {
    param([string]$Nome, [scriptblock]$Teste)
    $script:Detalhe = ''
    $resultado = $null
    try {
        $saidas = @(& $Teste)
        foreach ($item in $saidas) {
            if ($item -is [bool]) { $resultado = $item }
            elseif (($item -is [string]) -and ($item -eq 'nao_coberto')) { $resultado = 'nao_coberto' }
        }
        if ($null -eq $resultado) {
            $resultado = $false
            $script:Detalhe = 'o bloco não devolveu verdadeiro/falso. ' + $script:Detalhe
        }
    } catch {
        $resultado = $false
        $script:Detalhe = 'erro: ' + $_.Exception.Message + ' ' + $script:Detalhe
    }
    Registrar $Nome $resultado $script:Detalhe
}

# Um passo inteiro: se ele lançar erro fora de uma conferência, registra a falha e segue.
function Passo {
    param([string]$Nome, [scriptblock]$Bloco)
    try {
        & $Bloco
    } catch {
        Registrar ($Nome + ': erro inesperado') $false $_.Exception.Message
    }
}

function Resumo {
    param([string]$Texto)
    if ([string]::IsNullOrEmpty($Texto)) { return '' }
    $limpo = ($Texto -replace '\s+', ' ').Trim()
    if ($limpo.Length -gt 300) { return $limpo.Substring($limpo.Length - 300) }
    return $limpo
}

# ---------- Leitura do disco e do registro ----------

function Sha256-De {
    param([string]$Caminho)
    if (-not (Test-Path -LiteralPath $Caminho)) { return '' }
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Caminho).Hash
}

# Dois SHA-256 vazios (arquivo ausente) não contam como iguais.
function Mesmo-Hash {
    param([string]$Antes, [string]$Depois)
    return ((-not [string]::IsNullOrEmpty($Antes)) -and ($Antes -eq $Depois))
}

function Ler-Valor {
    param([string]$Chave, [string]$Nome)
    if (-not (Test-Path -LiteralPath $Chave)) { return '' }
    $item = Get-ItemProperty -LiteralPath $Chave -Name $Nome -ErrorAction SilentlyContinue
    if ($null -eq $item) { return '' }
    return [string]$item.$Nome
}

# Valor padrão de uma chave (a associação e o comando). Chave ausente devolve vazio.
function Ler-Padrao {
    param([string]$Chave)
    if (-not (Test-Path -LiteralPath $Chave)) { return '' }
    return [string](Get-Item -LiteralPath $Chave).GetValue('')
}

function Esperar-Condicao {
    param([scriptblock]$Teste, [int]$Segundos = 60)
    $limite = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $limite) {
        if (& $Teste) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

# Espera o arquivo existir com mais de 0 byte e começar com PK (ZIP, o formato do .axarq).
function Esperar-ArquivoZip {
    param([string]$Caminho, [int]$Segundos = 20)
    $limite = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $limite) {
        if ((Test-Path -LiteralPath $Caminho) -and ((Get-Item -LiteralPath $Caminho).Length -gt 0)) {
            try {
                $bytes = [System.IO.File]::ReadAllBytes($Caminho)
                if (($bytes.Length -ge 2) -and ($bytes[0] -eq 0x50) -and ($bytes[1] -eq 0x4B)) { return $true }
            } catch {
                # Ainda preso por quem está gravando: tenta de novo até o prazo; o resultado é a conferência.
            }
        }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

# ---------- Processos e janelas ----------

function Executar-Instalador {
    param([string]$Exe, [string]$Argumentos, [string]$Nome)
    $saidaTxt = Join-Path $Saida ($Escopo + '-' + $Nome + '-saida.txt')
    $erroTxt = Join-Path $Saida ($Escopo + '-' + $Nome + '-erro.txt')
    $p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -Wait -PassThru -RedirectStandardOutput $saidaTxt -RedirectStandardError $erroTxt
    $texto = [string](Get-Content -LiteralPath $saidaTxt -Raw -Encoding UTF8 -ErrorAction SilentlyContinue) + "`n" + [string](Get-Content -LiteralPath $erroTxt -Raw -Encoding UTF8 -ErrorAction SilentlyContinue)
    return [pscustomobject]@{ Codigo = $p.ExitCode; Texto = $texto }
}

function Iniciar-App {
    param([string]$Nome)
    $saidaTxt = Join-Path $Saida ($Escopo + '-' + $Nome + '-stdout.txt')
    $erroTxt = Join-Path $Saida ($Escopo + '-' + $Nome + '-stderr.txt')
    return (Start-Process -FilePath $ExeInstalado -PassThru -RedirectStandardOutput $saidaTxt -RedirectStandardError $erroTxt)
}

# Abre o projeto. No escopo mim, se a associação não resolveu, abre com o exe e o caminho.
function Abrir-Projeto {
    if (($Escopo -eq 'mim') -and (-not $script:AssociacaoOk)) {
        $script:ModoProjeto = 'exe com o caminho (a associação não resolveu)'
        return (Start-Process -FilePath $ExeInstalado -ArgumentList ('"' + $ProjetoUsuario + '"') -PassThru)
    }
    $script:ModoProjeto = 'associação do Windows'
    return (Start-Process -FilePath $ProjetoUsuario -PassThru)
}

# 'abriu' (título com ' - Axiordos Arq'), 'caixa_de_erro' (título igual a 'Axiordos Arq': caixa de erro
# do programa), 'saiu' (o programa terminou sozinho), 'sem_janela' ou 'sem_processo'.
function Esperar-Janela {
    param($Processo, [int]$Segundos = 60)
    if ($null -eq $Processo) { return 'sem_processo' }
    $limite = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $limite) {
        if ($Processo.HasExited) { return 'saiu' }
        $Processo.Refresh()
        if (($Processo.MainWindowHandle -ne [IntPtr]::Zero) -and (-not [string]::IsNullOrEmpty($Processo.MainWindowTitle))) {
            $titulo = [string]$Processo.MainWindowTitle
            if ($titulo -eq 'Axiordos Arq') { return 'caixa_de_erro' }
            if ($titulo.Contains(' - Axiordos Arq')) { return 'abriu' }
        }
        Start-Sleep -Milliseconds 500
    }
    return 'sem_janela'
}

# Mesmo resultado para o escopo todos (falha) e para o escopo mim (não coberto, nunca true).
function Valor-Abertura {
    param([string]$Estado)
    if ($Estado -eq 'abriu') { return $true }
    if ($Estado -eq 'caixa_de_erro') { return $false }
    if (($Estado -eq 'sem_janela') -and ($Escopo -eq 'mim')) { return 'nao_coberto' }
    return $false
}

function Sem-Janela {
    param([string]$Nome)
    $valor = Valor-Abertura 'sem_janela'
    Registrar $Nome $valor 'a janela do programa não abriu, então esta conferência não rodou'
}

# Detalhe de uma abertura: o estado e, na caixa de erro, o título dela.
function Detalhe-Abertura {
    param($Processo, [string]$Estado)
    if ($Estado -eq 'caixa_de_erro') { return 'caixa de erro, título: ' + [string]$Processo.MainWindowTitle }
    return 'estado: ' + $Estado
}

# Caixa de erro na abertura: a conferência já falhou (Valor-Abertura). Tira a captura e encerra o processo.
function Fechar-Caixa-De-Erro {
    param($Processo)
    Capturar 'erro-na-abertura'
    Encerrar-App $Processo
}

function Detalhe-Saida {
    param($Processo, [string]$Nome)
    if ($null -eq $Processo) { return 'sem processo' }
    if (-not $Processo.HasExited) { return 'ainda rodando' }
    $erro = Get-Content -LiteralPath (Join-Path $Saida ($Escopo + '-' + $Nome + '-stderr.txt')) -Raw -ErrorAction SilentlyContinue
    return ('código de saída ' + $Processo.ExitCode + '. stderr: ' + (Resumo ([string]$erro)))
}

function Fechar-App {
    param($Processo)
    if ($null -eq $Processo) { return $true }
    if ($Processo.HasExited) { return $true }
    [void]$Processo.CloseMainWindow()
    return $Processo.WaitForExit(15000)
}

function Parar-App {
    param($Processo)
    if (($null -ne $Processo) -and (-not $Processo.HasExited)) {
        Stop-Process -Id $Processo.Id -Force -ErrorAction SilentlyContinue
    }
}

function Encerrar-App {
    param($Processo)
    if (-not (Fechar-App $Processo)) { Parar-App $Processo }
}

# Captura da tela inteira em PNG. Ela própria é uma conferência: o arquivo tem de existir.
function Capturar {
    param([string]$Nome)
    $arquivo = Join-Path $Saida ($Escopo + '-' + $Nome + '.png')
    Conferir ('captura ' + $Nome) {
        $tela = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = New-Object System.Drawing.Bitmap -ArgumentList $tela.Width, $tela.Height
        try {
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.CopyFromScreen($tela.Location, [System.Drawing.Point]::Empty, $tela.Size)
            } finally {
                $g.Dispose()
            }
            $bmp.Save($arquivo, [System.Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $bmp.Dispose()
        }
        $script:Detalhe = $arquivo
        (Test-Path -LiteralPath $arquivo) -and ((Get-Item -LiteralPath $arquivo).Length -gt 0)
    }
}

# ---------- Fluxo do ensaio (usado pelo escopo todos e pelo processo do usuário comum) ----------

function Rodar-Fluxo {
    $script:JanelaOk = $false
    Remove-Item Env:SLINT_WGPU_CPU -ErrorAction SilentlyContinue

    # 1. Instalar 0.1.0 e conferir o registro, o atalho e a associação.
    Passo 'instalar 0.1.0' {
        $argumentos = 'instalar --pasta "' + $PastaInstalacao + '"'
        if ($Escopo -eq 'todos') { $argumentos = $argumentos + ' --todos-usuarios' }
        $r = Executar-Instalador $Instalador010 $argumentos 'instalar-0.1.0'
        Conferir 'instalar 0.1.0: código de saída 0' {
            $script:Detalhe = 'código ' + $r.Codigo + '. ' + (Resumo $r.Texto)
            $r.Codigo -eq 0
        }
        Conferir 'instalar: axiordos-arq.exe, manutencao.exe, instalacao.json e so-na-010.txt existem' {
            $faltando = @('axiordos-arq.exe', 'manutencao.exe', 'instalacao.json', 'so-na-010.txt') |
                Where-Object { -not (Test-Path -LiteralPath (Join-Path $PastaInstalacao $_)) }
            $script:Detalhe = 'faltando: ' + (@($faltando) -join ', ')
            @($faltando).Count -eq 0
        }
        Conferir 'registro: DisplayVersion 0.1.0' {
            $script:Detalhe = 'DisplayVersion = ' + (Ler-Valor $ChaveDesinstalar 'DisplayVersion')
            (Ler-Valor $ChaveDesinstalar 'DisplayVersion') -eq '0.1.0'
        }
        Conferir 'registro: UninstallString aponta para manutencao.exe dentro da pasta' {
            $desinstalar = Ler-Valor $ChaveDesinstalar 'UninstallString'
            $script:Detalhe = $desinstalar
            $desinstalar.ToLowerInvariant().Contains((Join-Path $PastaInstalacao 'manutencao.exe').ToLowerInvariant())
        }
        Conferir 'atalho do menu Iniciar existe' {
            Test-Path -LiteralPath $Atalho
        }
        $script:AssociacaoOk = ((Ler-Padrao $ChaveAxarq) -eq 'AxiordosArq.Projeto')
        Conferir 'associação: .axarq aponta para AxiordosArq.Projeto' {
            $script:Detalhe = 'valor: ' + (Ler-Padrao $ChaveAxarq)
            $script:AssociacaoOk
        }
        Conferir 'associação: comando do tipo aponta para o exe instalado' {
            $comando = Ler-Padrao $ChaveComando
            $script:Detalhe = $comando
            $comando.ToLowerInvariant().Contains($ExeInstalado.ToLowerInvariant())
        }
    }

    # 2. Região pt-BR (só neste usuário). Set-Culture só vale em processo novo: a conferência
    #    pergunta a um powershell.exe recém-aberto, não ao processo atual.
    Passo 'regiao pt-BR' {
        Conferir 'região do usuário: pt-BR' {
            Set-Culture pt-BR | Out-Null
            $cultura = (& powershell.exe -NoProfile -Command '(Get-Culture).Name') | Out-String
            $script:Detalhe = 'cultura de processo novo: ' + $cultura.Trim()
            $cultura.Trim() -eq 'pt-BR'
        }
    }

    # 3. Primeira abertura, sem o arquivo de configuração. Se o programa sair sozinho ou não mostrar
    #    janela, refaz com SLINT_WGPU_CPU=1 em conferência separada.
    Passo 'primeira abertura' {
        $p = Iniciar-App 'primeira-abertura'
        $estado = Esperar-Janela $p 60
        if ($estado -eq 'abriu') {
            Start-Sleep -Seconds 10
            Conferir 'primeira abertura: janela com título em 60 s' {
                $script:Detalhe = 'título: ' + $p.MainWindowTitle
                Valor-Abertura $estado
            }
            Conferir 'primeira abertura: processo ainda vivo depois de 10 s' {
                $p.Refresh()
                -not $p.HasExited
            }
            $script:JanelaOk = $true
            Capturar '01-primeira-abertura'
            Parar-App $p
        } elseif ($estado -eq 'caixa_de_erro') {
            # Sem refazer com SLINT_WGPU_CPU: a caixa de erro não é 'saiu' nem 'sem_janela', que são os casos do refazer.
            Conferir 'primeira abertura: janela com título em 60 s' {
                $script:Detalhe = Detalhe-Abertura $p $estado
                Valor-Abertura $estado
            }
            Fechar-Caixa-De-Erro $p
        } else {
            Conferir 'primeira abertura: janela com título em 60 s' {
                $script:Detalhe = 'estado: ' + $estado + '. ' + (Detalhe-Saida $p 'primeira-abertura')
                Valor-Abertura $estado
            }
            Parar-App $p
            $env:SLINT_WGPU_CPU = '1'
            $p2 = Iniciar-App 'abre-com-placa-simulada'
            $estado2 = Esperar-Janela $p2 60
            if ($estado2 -eq 'abriu') { Start-Sleep -Seconds 10 }
            Conferir 'abre_com_placa_simulada' {
                $script:Detalhe = (Detalhe-Abertura $p2 $estado2) + '. ' + (Detalhe-Saida $p2 'abre-com-placa-simulada')
                Valor-Abertura $estado2
            }
            $script:JanelaOk = ($estado2 -eq 'abriu')
            if ($estado2 -eq 'caixa_de_erro') { Fechar-Caixa-De-Erro $p2 }
            Parar-App $p2
        }
    }

    # 4. Projeto: configuração gravada antes de abrir, cópia do exemplo e abertura pela associação.
    Passo 'projeto aberto' {
        New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $PastaConfig 'configuracao.json'), '{"versao":1,"esquema_mouse":"sketchup"}', (New-Object System.Text.UTF8Encoding -ArgumentList $false))
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $ProjetoUsuario) | Out-Null
        Copy-Item -LiteralPath $ArqExemplo -Destination $ProjetoUsuario -Force
        $script:ShaProjeto = Sha256-De $ProjetoUsuario
        Conferir 'projeto copiado: mesmo SHA-256 do exemplo' {
            Mesmo-Hash $script:ShaProjeto (Sha256-De $ArqExemplo)
        }
        if (-not $script:JanelaOk) {
            Sem-Janela 'projeto aberto: janela com título'
        } else {
            $script:Projeto = Abrir-Projeto
            $estado = Esperar-Janela $script:Projeto 60
            Conferir 'projeto aberto: janela com título em 60 s' {
                $script:Detalhe = 'aberto por ' + $script:ModoProjeto + '. ' + (Detalhe-Abertura $script:Projeto $estado)
                Valor-Abertura $estado
            }
            $script:JanelaOk = ($estado -eq 'abriu')
            if ($estado -eq 'abriu') {
                Start-Sleep -Seconds 10
                Conferir 'projeto aberto: título contém o nome do arquivo (projeto ção)' {
                    $script:Projeto.Refresh()
                    $titulo = [string]$script:Projeto.MainWindowTitle
                    $script:Detalhe = 'título: ' + $titulo
                    $titulo.Contains('projeto ção')
                }
                Capturar '02-projeto-aberto'
            } elseif ($estado -eq 'caixa_de_erro') {
                Fechar-Caixa-De-Erro $script:Projeto
            } else {
                Parar-App $script:Projeto
            }
        }
    }

    # 5. Salvar pela janela nativa (Ctrl+Shift+S), colando o caminho, e fechar.
    Passo 'salvar pela janela nativa' {
        if (-not $script:JanelaOk) {
            Sem-Janela 'janela nativa: arquivo salvo'
        } else {
            $destino = Join-Path $Saida ('copia-' + $Escopo + '.axarq')
            $foco = [Piloto.Janela]::SetForegroundWindow($script:Projeto.MainWindowHandle)
            Registrar 'foco na janela (SetForegroundWindow)' 'registro' ('retorno ' + $foco)
            Start-Sleep -Milliseconds 500
            [System.Windows.Forms.SendKeys]::SendWait('^+s')
            Start-Sleep -Seconds 4
            Capturar '03-janela-salvar'
            Set-Clipboard -Value $destino
            [System.Windows.Forms.SendKeys]::SendWait('^v')
            Start-Sleep -Milliseconds 500
            [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
            $gravou = Esperar-ArquivoZip $destino 20
            Conferir 'janela nativa: arquivo salvo com mais de 0 byte e começa com PK, em 20 s' {
                $script:Detalhe = $destino
                $gravou
            }
            Capturar '04-depois-de-salvar'
            $fechou = Fechar-App $script:Projeto
            Conferir 'programa fechou em até 15 s depois de CloseMainWindow' {
                $fechou
            }
            if (-not $fechou) {
                Capturar '05-nao-fechou'
                Parar-App $script:Projeto
            }
        }
    }

    # 6. Atualizar para 0.1.1, conferir os arquivos e reabrir o projeto.
    Passo 'atualizar para 0.1.1' {
        $script:ShaProjetoAntesAtualizar = Sha256-De $ProjetoUsuario
        $r = Executar-Instalador $Instalador011 ('atualizar --pasta "' + $PastaInstalacao + '"') 'atualizar-0.1.1'
        Conferir 'atualizar 0.1.1: código de saída 0' {
            $script:Detalhe = 'código ' + $r.Codigo + '. ' + (Resumo $r.Texto)
            $r.Codigo -eq 0
        }
        Conferir 'registro: DisplayVersion 0.1.1' {
            $script:Detalhe = 'DisplayVersion = ' + (Ler-Valor $ChaveDesinstalar 'DisplayVersion')
            (Ler-Valor $ChaveDesinstalar 'DisplayVersion') -eq '0.1.1'
        }
        Conferir 'atualizar: novidade-011.txt chegou' {
            Test-Path -LiteralPath (Join-Path $PastaInstalacao 'novidade-011.txt')
        }
        Conferir 'atualizar: so-na-010.txt sumiu' {
            -not (Test-Path -LiteralPath (Join-Path $PastaInstalacao 'so-na-010.txt'))
        }
        Conferir 'atualizar: projeto com o mesmo SHA-256 de antes de atualizar' {
            Mesmo-Hash $script:ShaProjetoAntesAtualizar (Sha256-De $ProjetoUsuario)
        }
        $script:ShaLicenca = Sha256-De (Join-Path $PastaInstalacao 'LICENSE-OpenSKP.txt')
        $script:ShaNovidade = Sha256-De (Join-Path $PastaInstalacao 'novidade-011.txt')

        if (-not $script:JanelaOk) {
            Sem-Janela 'reabrir projeto na 0.1.1: janela com título'
        } else {
            $script:Projeto = Abrir-Projeto
            $estado = Esperar-Janela $script:Projeto 60
            Conferir 'reabrir projeto na 0.1.1: janela com título em 60 s' {
                $script:Detalhe = Detalhe-Abertura $script:Projeto $estado
                Valor-Abertura $estado
            }
            if ($estado -eq 'abriu') {
                Start-Sleep -Seconds 10
                Capturar '06-na-011'
            }
            if ($estado -eq 'caixa_de_erro') {
                Fechar-Caixa-De-Erro $script:Projeto
            } else {
                Encerrar-App $script:Projeto
            }
        }
    }

    # 7. Reparar com o programa aberto (só registro: sem ok nem falha).
    Passo 'reparar com o programa aberto' {
        $abertoAgora = $false
        if ($script:JanelaOk) {
            $script:Projeto = Abrir-Projeto
            $estado = Esperar-Janela $script:Projeto 60
            if ($estado -eq 'abriu') {
                Start-Sleep -Seconds 10
                $abertoAgora = $true
            } else {
                # Sem 'abriu' o processo não pode ficar vivo no reparo e na desinstalação.
                Encerrar-App $script:Projeto
            }
        }
        $r = Executar-Instalador $Instalador011 ('reparar --pasta "' + $PastaInstalacao + '"') 'reparar-com-programa'
        Registrar 'reparar com o programa aberto: código e mensagem' 'registro' ('programa aberto: ' + $abertoAgora + '. código ' + $r.Codigo + '. ' + (Resumo $r.Texto))
        if ($abertoAgora) { Encerrar-App $script:Projeto }
    }

    # 8. Apagar novidade-011.txt, trocar 1 byte de LICENSE-OpenSKP.txt e reparar: os dois voltam.
    Passo 'reparar depois de apagar e alterar' {
        Conferir 'preparo: novidade-011.txt apagado e 1 byte trocado em LICENSE-OpenSKP.txt' {
            $licenca = Join-Path $PastaInstalacao 'LICENSE-OpenSKP.txt'
            $bytes = [System.IO.File]::ReadAllBytes($licenca)
            $bytes[0] = [byte]($bytes[0] -bxor 1)
            [System.IO.File]::WriteAllBytes($licenca, $bytes)
            Remove-Item -LiteralPath (Join-Path $PastaInstalacao 'novidade-011.txt') -Force
            -not (Test-Path -LiteralPath (Join-Path $PastaInstalacao 'novidade-011.txt'))
        }
        $r = Executar-Instalador $Instalador011 ('reparar --pasta "' + $PastaInstalacao + '"') 'reparar-depois-de-alterar'
        Conferir 'reparar: código de saída 0' {
            $script:Detalhe = 'código ' + $r.Codigo + '. ' + (Resumo $r.Texto)
            $r.Codigo -eq 0
        }
        Conferir 'reparar: novidade-011.txt voltou com o SHA-256 anotado depois da atualização' {
            Mesmo-Hash $script:ShaNovidade (Sha256-De (Join-Path $PastaInstalacao 'novidade-011.txt'))
        }
        Conferir 'reparar: LICENSE-OpenSKP.txt voltou com o SHA-256 anotado depois da atualização' {
            Mesmo-Hash $script:ShaLicenca (Sha256-De (Join-Path $PastaInstalacao 'LICENSE-OpenSKP.txt'))
        }
    }

    # 9. Desinstalar pelo instalador 0.1.1 (não pelo manutencao.exe). O código 0 só quer dizer
    #    que a cópia temporária foi lançada: o resultado se confere no disco e no registro.
    Passo 'desinstalar' {
        $r = Executar-Instalador $Instalador011 ('desinstalar --pasta "' + $PastaInstalacao + '"') 'desinstalar'
        Registrar 'desinstalar: código de saída (0 só quer dizer cópia lançada)' 'registro' ('código ' + $r.Codigo + '. ' + (Resumo $r.Texto))
        $null = Esperar-Condicao { (-not (Test-Path -LiteralPath $PastaInstalacao)) -and (-not (Test-Path -LiteralPath $ChaveDesinstalar)) } 60
        Conferir 'desinstalar: pasta da instalação sumiu em até 60 s' {
            -not (Test-Path -LiteralPath $PastaInstalacao)
        }
        Conferir 'desinstalar: chave de Programas e Recursos sumiu' {
            -not (Test-Path -LiteralPath $ChaveDesinstalar)
        }
        Conferir 'desinstalar: atalho sumiu' {
            -not (Test-Path -LiteralPath $Atalho)
        }
        Conferir 'desinstalar: .axarq não aponta mais para AxiordosArq.Projeto' {
            $script:Detalhe = 'valor: ' + (Ler-Padrao $ChaveAxarq)
            (Ler-Padrao $ChaveAxarq) -ne 'AxiordosArq.Projeto'
        }
        Conferir 'desinstalar: projeto do usuário com o mesmo SHA-256' {
            Mesmo-Hash $script:ShaProjetoAntesAtualizar (Sha256-De $ProjetoUsuario)
        }
        Conferir 'desinstalar: configuração continua (sem --apagar-config)' {
            Test-Path -LiteralPath $PastaConfig
        }
    }
}

# ---------- Preparação, usuário comum e publicação ----------

# Acha o projeto de exemplo: o pedido (exemplo-v26) ou, se não existir, o de maior número.
function Achar-Exemplo {
    $pastaDados = Join-Path $Raiz 'crates\arquivo\tests\dados'
    $padrao = Join-Path $pastaDados 'exemplo-v26.axarq'
    if (Test-Path -LiteralPath $padrao) { return $padrao }
    $maior = Get-ChildItem -LiteralPath $pastaDados -Filter 'exemplo-v*.axarq' |
        Sort-Object { [int]([regex]::Match($_.BaseName, '(\d+)$').Groups[1].Value) } |
        Select-Object -Last 1
    if ($null -eq $maior) { throw 'não achei projeto de exemplo em crates\arquivo\tests\dados' }
    return $maior.FullName
}

function Preparar-Piloto {
    New-Item -ItemType Directory -Force -Path $Base | Out-Null
    if (Test-Path -LiteralPath $Saida) { Remove-Item -LiteralPath $Saida -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $Saida | Out-Null
    $dist = Join-Path $Raiz 'dist'
    Copy-Item -LiteralPath (Join-Path $dist 'instalador-0.1.0.exe') -Destination $Instalador010 -Force
    Copy-Item -LiteralPath (Join-Path $dist 'instalador-0.1.1.exe') -Destination $Instalador011 -Force
    Copy-Item -LiteralPath (Achar-Exemplo) -Destination $ArqExemplo -Force
}

# Senha aleatória de 24 caracteres. Nunca impressa nem gravada em lugar nenhum.
function Nova-Senha {
    $caracteres = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789'
    $bytes = New-Object byte[] 20
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $rng.GetBytes($bytes)
    } finally {
        $rng.Dispose()
    }
    $sb = New-Object System.Text.StringBuilder -ArgumentList 'Aa1!'
    foreach ($b in $bytes) { [void]$sb.Append($caracteres[$b % $caracteres.Length]) }
    return $sb.ToString()
}

function Rodar-Mim-Pai {
    Preparar-Piloto
    Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $Base 'ensaio.ps1') -Force

    $nome = 'João Marceneiro'
    $senhaTexto = Nova-Senha
    $segura = ConvertTo-SecureString -String $senhaTexto -AsPlainText -Force
    $senhaTexto = $null
    try {
        if (Get-LocalUser -Name $nome -ErrorAction SilentlyContinue) { Remove-LocalUser -Name $nome }
        New-LocalUser -Name $nome -Password $segura -PasswordNeverExpires | Out-Null
        $membros = @(Get-LocalGroupMember -SID 'S-1-5-32-545' | Where-Object { $_.Name -like ('*\' + $nome) })
        if ($membros.Count -eq 0) { Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $nome }

        icacls $Saida /grant ($nome + ':(OI)(CI)M') | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "icacls falhou com código $LASTEXITCODE" }

        $codigoFilho = -1
        try {
            $credencial = New-Object System.Management.Automation.PSCredential -ArgumentList @(($env:COMPUTERNAME + '\' + $nome), $segura)
            $argumentos = '-NoProfile -ExecutionPolicy Bypass -File "C:\piloto\ensaio.ps1" -Escopo mim -Interno'
            $filho = Start-Process -FilePath 'powershell.exe' -Credential $credencial -LoadUserProfile -Wait -PassThru -WorkingDirectory $Base -ArgumentList $argumentos -RedirectStandardOutput (Join-Path $Saida 'mim-processo-saida.txt') -RedirectStandardError (Join-Path $Saida 'mim-processo-erro.txt')
            $codigoFilho = $filho.ExitCode
        } catch {
            Registrar 'processo do usuário comum: iniciou' $false $_.Exception.Message
        }

        Publicar-Saida
        $caminhoFilho = Join-Path (Join-Path $Raiz 'piloto-saida') 'resultado-mim.json'
        if (Test-Path -LiteralPath $caminhoFilho) {
            $lista = @(Get-Content -LiteralPath $caminhoFilho -Raw -Encoding UTF8 | ConvertFrom-Json)
            foreach ($item in $lista) { $script:Resultados += $item }
        } else {
            $resumoErroFilho = ''
            $erroFilho = Join-Path $Saida 'mim-processo-erro.txt'
            if (Test-Path -LiteralPath $erroFilho) {
                $resumoErroFilho = Resumo (Get-Content -LiteralPath $erroFilho -Raw -ErrorAction SilentlyContinue)
            }
            $erroInicial = Join-Path $Saida 'mim-erro-inicial.txt'
            if (Test-Path -LiteralPath $erroInicial) {
                $resumoErroFilho = ($resumoErroFilho + ' ' + (Resumo (Get-Content -LiteralPath $erroInicial -Raw -ErrorAction SilentlyContinue))).Trim()
            }
            Registrar 'resultado do processo do usuário comum' $false ('resultado-mim.json não foi gerado. stderr: ' + $resumoErroFilho)
        }
        Registrar 'processo do usuário comum: código de saída 0' ($codigoFilho -eq 0) ('código ' + $codigoFilho)
    } finally {
        if (Get-LocalUser -Name $nome -ErrorAction SilentlyContinue) { Remove-LocalUser -Name $nome }
    }
}

function Publicar-Saida {
    $destino = Join-Path $Raiz 'piloto-saida'
    New-Item -ItemType Directory -Force -Path $destino | Out-Null
    if (@(Get-ChildItem -LiteralPath $Saida).Count -gt 0) {
        Copy-Item -Path (Join-Path $Saida '*') -Destination $destino -Recurse -Force
    }
}

function Gravar-Resultado {
    $json = ConvertTo-Json -InputObject @($script:Resultados) -Depth 4
    [System.IO.File]::WriteAllText((Join-Path $Saida ('resultado-' + $Escopo + '.json')), $json, (New-Object System.Text.UTF8Encoding -ArgumentList $false))
}

function Mostrar-Resultado {
    $linhas = New-Object System.Collections.Generic.List[string]
    $linhas.Add('| Escopo | Conferência | Resultado | Detalhe |')
    $linhas.Add('|---|---|---|---|')
    foreach ($r in $script:Resultados) {
        $detalhe = (Resumo ([string]$r.detalhe)) -replace '\|', '/'
        $linhas.Add("| $Escopo | $($r.nome) | $($r.ok) | $detalhe |")
    }
    # Não reprova: só avisa o que não foi coberto neste ambiente.
    $naoCobertos = @($script:Resultados | Where-Object { ($_.ok -is [string]) -and ($_.ok -eq 'nao_coberto') } | ForEach-Object { $_.nome })
    if ($naoCobertos.Count -gt 0) {
        $linhas.Add('')
        $linhas.Add('Não coberto: ' + ($naoCobertos -join '; '))
    }
    $texto = $linhas -join "`n"
    Write-Host $texto
    if ($env:GITHUB_STEP_SUMMARY) {
        [System.IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, $texto + "`n", (New-Object System.Text.UTF8Encoding -ArgumentList $false))
    }
}

# 1 se alguma conferência deu falso. 'nao_coberto' e 'registro' não reprovam.
function Codigo-Saida {
    $falhas = @($script:Resultados | Where-Object { ($_.ok -is [bool]) -and (-not $_.ok) })
    if ($falhas.Count -gt 0) { return 1 }
    return 0
}

# ---------- Ponto de entrada ----------

try {
    if ($Interno) {
        if ($Escopo -ne 'mim') { throw '-Interno só vale com -Escopo mim' }
        Rodar-Fluxo
    } elseif ($Escopo -eq 'todos') {
        Preparar-Piloto
        Rodar-Fluxo
    } else {
        Rodar-Mim-Pai
    }
} catch {
    Registrar 'erro inesperado no ensaio' $false $_.Exception.Message
}

Gravar-Resultado
if (-not $Interno) {
    Publicar-Saida
    Mostrar-Resultado
}
exit (Codigo-Saida)
