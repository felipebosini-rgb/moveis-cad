# Confere no Windows se o programa abre maximizado na área útil do monitor, e se a janela continua
# certa depois de restaurada e de maximizada de novo (contrato JAN-1). Põe 1920x1080 e a escala
# pedida (padrão 125%), abre o -Exe, mede a janela, restaura, maximiza, fecha e devolve a tela como
# estava. Compatível com Windows PowerShell 5.1 e pwsh 7: sem ?. ?? nem operador ternário.
# Saída: piloto-saida\<Nome>.json e as capturas <Nome>-*.png, na raiz do repositório.
# Ver scripts/piloto/README.md para o que não cobre.
param(
    [Parameter(Mandatory = $true)]
    [string]$Exe,

    [string]$Nome = 'janela',

    [int]$Escala = 125
)

$ErrorActionPreference = 'Stop'

$Raiz = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Saida = Join-Path $Raiz 'piloto-saida'
$EscalasPossiveis = @(100, 125, 150, 175, 200, 225, 250, 300, 350)
$ToleranciaBorda = 24
$ToleranciaCentro = 8
$MargemRestaurada = 16

# Chamadas nativas. Escala (DisplayConfig) usa a API não documentada: GET = -3 (tamanho 32),
# SET = -4 (tamanho 24). O caminho e o modo vêm em byte[]: caminho de 72 bytes, modo de 64 bytes.
$CodigoNativo = @'
using System;
using System.Runtime.InteropServices;

namespace PilotoJanela
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct MONITORINFO
    {
        public int cbSize;
        public RECT rcMonitor;
        public RECT rcWork;
        public uint dwFlags;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DEVMODE
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
        public string dmDeviceName;
        public short dmSpecVersion;
        public short dmDriverVersion;
        public short dmSize;
        public short dmDriverExtra;
        public int dmFields;
        public int dmPositionX;
        public int dmPositionY;
        public int dmDisplayOrientation;
        public int dmDisplayFixedOutput;
        public short dmColor;
        public short dmDuplex;
        public short dmYResolution;
        public short dmTTOption;
        public short dmCollate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
        public string dmFormName;
        public short dmLogPixels;
        public int dmBitsPerPel;
        public int dmPelsWidth;
        public int dmPelsHeight;
        public int dmDisplayFlags;
        public int dmDisplayFrequency;
        public int dmICMMethod;
        public int dmICMIntent;
        public int dmMediaType;
        public int dmDitherType;
        public int dmReserved1;
        public int dmReserved2;
        public int dmPanningWidth;
        public int dmPanningHeight;
    }

    public static class Win
    {
        [DllImport("user32.dll")]
        public static extern bool SetProcessDpiAwarenessContext(IntPtr valor);

        [DllImport("user32.dll")]
        public static extern bool IsZoomed(IntPtr janela);

        [DllImport("user32.dll")]
        public static extern bool GetWindowRect(IntPtr janela, out RECT retangulo);

        [DllImport("user32.dll")]
        public static extern IntPtr MonitorFromWindow(IntPtr janela, uint sinalizador);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern bool GetMonitorInfo(IntPtr monitor, ref MONITORINFO info);

        [DllImport("user32.dll")]
        public static extern bool ShowWindow(IntPtr janela, int comando);

        [DllImport("user32.dll")]
        public static extern uint GetDpiForWindow(IntPtr janela);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern bool EnumDisplaySettings(string dispositivo, int modo, ref DEVMODE dm);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern int ChangeDisplaySettings(ref DEVMODE dm, uint flags);

        [DllImport("user32.dll")]
        public static extern int GetDisplayConfigBufferSizes(uint flags, out uint numCaminhos, out uint numModos);

        [DllImport("user32.dll")]
        public static extern int QueryDisplayConfig(uint flags, ref uint numCaminhos, byte[] caminhos, ref uint numModos, byte[] modos, IntPtr topologia);

        [DllImport("user32.dll")]
        public static extern int DisplayConfigGetDeviceInfo(byte[] pacote);

        [DllImport("user32.dll")]
        public static extern int DisplayConfigSetDeviceInfo(byte[] pacote);
    }

    public static class Medida
    {
        // {esquerda, topo, direita, base} da janela, em pixels físicos.
        public static int[] Retangulo(IntPtr janela)
        {
            RECT r;
            if (!Win.GetWindowRect(janela, out r)) return null;
            return new int[] { r.Left, r.Top, r.Right, r.Bottom };
        }

        // Área útil (sem a barra de tarefas) do monitor da janela, no mesmo formato.
        public static int[] AreaUtil(IntPtr janela)
        {
            IntPtr monitor = Win.MonitorFromWindow(janela, 2);
            MONITORINFO info = new MONITORINFO();
            info.cbSize = Marshal.SizeOf(typeof(MONITORINFO));
            if (!Win.GetMonitorInfo(monitor, ref info)) return null;
            return new int[] { info.rcWork.Left, info.rcWork.Top, info.rcWork.Right, info.rcWork.Bottom };
        }

        // Monitor inteiro (rcMonitor) do monitor da janela, no mesmo formato.
        public static int[] MonitorInteiro(IntPtr janela)
        {
            IntPtr monitor = Win.MonitorFromWindow(janela, 2);
            MONITORINFO info = new MONITORINFO();
            info.cbSize = Marshal.SizeOf(typeof(MONITORINFO));
            if (!Win.GetMonitorInfo(monitor, ref info)) return null;
            return new int[] { info.rcMonitor.Left, info.rcMonitor.Top, info.rcMonitor.Right, info.rcMonitor.Bottom };
        }
    }

    public static class Resolucao
    {
        // {largura, altura} do monitor principal, ou null.
        public static int[] Ler()
        {
            DEVMODE dm = new DEVMODE();
            dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
            if (!Win.EnumDisplaySettings(null, -1, ref dm)) return null;
            return new int[] { dm.dmPelsWidth, dm.dmPelsHeight };
        }

        // Troca a resolução do monitor principal. Devolve 0 quando o sistema aceitou.
        public static int Trocar(int largura, int altura)
        {
            DEVMODE dm = new DEVMODE();
            dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
            if (!Win.EnumDisplaySettings(null, -1, ref dm)) return -2;
            dm.dmPelsWidth = largura;
            dm.dmPelsHeight = altura;
            dm.dmFields = 0x80000 | 0x100000;
            return Win.ChangeDisplaySettings(ref dm, 0);
        }
    }

    public static class Escala
    {
        // Primeiro caminho ativo do DisplayConfig: 72 bytes (o adapterId fica nos bytes 0-7 e o id da origem nos 8-11).
        static bool PrimeiroCaminho(out byte[] caminho)
        {
            caminho = null;
            uint numCaminhos;
            uint numModos;
            if (Win.GetDisplayConfigBufferSizes(2, out numCaminhos, out numModos) != 0) return false;
            byte[] caminhos = new byte[(int)numCaminhos * 72];
            byte[] modos = new byte[(int)numModos * 64];
            uint c = numCaminhos;
            uint m = numModos;
            if (Win.QueryDisplayConfig(2, ref c, caminhos, ref m, modos, IntPtr.Zero) != 0) return false;
            if (c == 0) return false;
            caminho = new byte[72];
            Array.Copy(caminhos, 0, caminho, 0, 72);
            return true;
        }

        // Escala atual do monitor, relativa à recomendada: {minimo, atual, maximo}. Null se falhar.
        // A recomendada é o índice -minimo na tabela de escalas.
        public static int[] Ler()
        {
            byte[] c;
            if (!PrimeiroCaminho(out c)) return null;
            byte[] pacote = new byte[32];
            Array.Copy(BitConverter.GetBytes(-3), 0, pacote, 0, 4);
            Array.Copy(BitConverter.GetBytes(32), 0, pacote, 4, 4);
            Array.Copy(c, 0, pacote, 8, 8);
            Array.Copy(c, 8, pacote, 16, 4);
            if (Win.DisplayConfigGetDeviceInfo(pacote) != 0) return null;
            return new int[] {
                BitConverter.ToInt32(pacote, 20),
                BitConverter.ToInt32(pacote, 24),
                BitConverter.ToInt32(pacote, 28)
            };
        }

        // Põe a escala com passo relativo à recomendada. Devolve o código da API, ou -1 sem caminho.
        public static int Aplicar(int passo)
        {
            byte[] c;
            if (!PrimeiroCaminho(out c)) return -1;
            byte[] pacote = new byte[24];
            Array.Copy(BitConverter.GetBytes(-4), 0, pacote, 0, 4);
            Array.Copy(BitConverter.GetBytes(24), 0, pacote, 4, 4);
            Array.Copy(c, 0, pacote, 8, 8);
            Array.Copy(c, 8, pacote, 16, 4);
            Array.Copy(BitConverter.GetBytes(passo), 0, pacote, 20, 4);
            return Win.DisplayConfigSetDeviceInfo(pacote);
        }
    }
}
'@

$script:Resultados = @()

# Conferência que reprova quando falha.
function Conferir {
    param([string]$Titulo, [bool]$Ok, [string]$Detalhe = '')
    $script:Resultados += [pscustomobject]@{ nome = $Titulo; ok = $Ok; detalhe = $Detalhe }
    Write-Host ('[' + $Ok + '] ' + $Titulo + ' - ' + $Detalhe)
}

# Registro que não reprova (o valor é 'registro').
function Anotar {
    param([string]$Titulo, [string]$Detalhe = '')
    $script:Resultados += [pscustomobject]@{ nome = $Titulo; ok = 'registro'; detalhe = $Detalhe }
    Write-Host ('[registro] ' + $Titulo + ' - ' + $Detalhe)
}

function Descrever {
    param([IntPtr]$Janela)
    $r = [PilotoJanela.Medida]::Retangulo($Janela)
    $a = [PilotoJanela.Medida]::AreaUtil($Janela)
    if (($null -eq $r) -or ($null -eq $a)) { return 'sem medida' }
    return ('retangulo ' + ($r -join ',') + '; area util ' + ($a -join ','))
}

# Cada borda da janela a no máximo $ToleranciaBorda pixels da área útil.
function Ocupa-Area-Util {
    param([IntPtr]$Janela)
    $r = [PilotoJanela.Medida]::Retangulo($Janela)
    $a = [PilotoJanela.Medida]::AreaUtil($Janela)
    if (($null -eq $r) -or ($null -eq $a)) { return $false }
    $ok = $true
    for ($i = 0; $i -lt 4; $i++) {
        if ([Math]::Abs($r[$i] - $a[$i]) -gt $ToleranciaBorda) { $ok = $false }
    }
    return $ok
}

# Começa dentro da tela: esquerda e topo não passam da área útil, com a margem.
function Dentro-Da-Tela {
    param([IntPtr]$Janela)
    $r = [PilotoJanela.Medida]::Retangulo($Janela)
    $a = [PilotoJanela.Medida]::AreaUtil($Janela)
    if (($null -eq $r) -or ($null -eq $a)) { return $false }
    return (($r[0] -ge ($a[0] - $MargemRestaurada)) -and ($r[1] -ge ($a[1] - $MargemRestaurada)))
}

function Descrever-Monitor {
    param([IntPtr]$Janela)
    $m = [PilotoJanela.Medida]::MonitorInteiro($Janela)
    if ($null -eq $m) { return 'monitor sem medida' }
    return ('monitor ' + ($m -join ','))
}

# Restaurada cabe na área útil (com a folga de $ToleranciaBorda, direita e base) e o centro da janela
# fica a até $ToleranciaCentro do centro do monitor, em x e em y.
function Cabe-E-Centro {
    param([IntPtr]$Janela)
    $r = [PilotoJanela.Medida]::Retangulo($Janela)
    $a = [PilotoJanela.Medida]::AreaUtil($Janela)
    $m = [PilotoJanela.Medida]::MonitorInteiro($Janela)
    if (($null -eq $r) -or ($null -eq $a) -or ($null -eq $m)) { return $false }
    $cabe = ($r[2] -le ($a[2] + $ToleranciaBorda)) -and ($r[3] -le ($a[3] + $ToleranciaBorda))
    $centroX = ($r[0] + $r[2]) / 2
    $centroY = ($r[1] + $r[3]) / 2
    $monitorX = ($m[0] + $m[2]) / 2
    $monitorY = ($m[1] + $m[3]) / 2
    $centrada = ([Math]::Abs($centroX - $monitorX) -le $ToleranciaCentro) -and ([Math]::Abs($centroY - $monitorY) -le $ToleranciaCentro)
    return ($cabe -and $centrada)
}

function Capturar {
    param([string]$Sufixo)
    $arquivo = Join-Path $Saida ($Nome + $Sufixo + '.png')
    try {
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
        $gravou = (Test-Path -LiteralPath $arquivo) -and ((Get-Item -LiteralPath $arquivo).Length -gt 0)
        Anotar ('captura ' + $Sufixo) ('arquivo ' + $arquivo + ', gravado: ' + $gravou)
    } catch {
        Anotar ('captura ' + $Sufixo) ('falhou: ' + $_.Exception.Message)
    }
}

# True quando a janela tem título com ' - Axiordos Arq' em até 60 s.
function Esperar-Janela {
    param($Processo, [int]$Segundos = 60)
    $limite = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $limite) {
        if ($Processo.HasExited) { return $false }
        $Processo.Refresh()
        if (($Processo.MainWindowHandle -ne [IntPtr]::Zero) -and ([string]$Processo.MainWindowTitle).Contains(' - Axiordos Arq')) {
            return $true
        }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

# Fecha com CloseMainWindow e espera 15 s. Só mata o processo que este script abriu.
function Encerrar {
    param($Processo)
    if ($null -eq $Processo) { return }
    if ($Processo.HasExited) { return }
    [void]$Processo.CloseMainWindow()
    $fechou = $Processo.WaitForExit(15000)
    if (-not $fechou) {
        Stop-Process -Id $Processo.Id -Force -ErrorAction SilentlyContinue
    }
    Anotar 'programa fechou em 15 s depois de CloseMainWindow' ('fechou: ' + $fechou)
}

$resolucaoAntes = $null
$resolucaoTrocada = $false
$escalaLida = $null
$escalaReal = $null
$envAntes = $env:SLINT_SCALE_FACTOR
$p = $null

try {
    if (-not (Test-Path -LiteralPath $Exe)) { throw ('exe não encontrado: ' + $Exe) }
    New-Item -ItemType Directory -Force -Path $Saida | Out-Null

    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    if (-not ('PilotoJanela.Win' -as [type])) {
        Add-Type -TypeDefinition $CodigoNativo -Language CSharp
    }

    # Antes de qualquer medida: sem isto, GetWindowRect devolve coordenadas virtualizadas.
    # Falha não derruba (ex.: Windows antigo sem a função).
    try {
        $dpiAjustado = [PilotoJanela.Win]::SetProcessDpiAwarenessContext([IntPtr](-4))
        Anotar 'DPI awareness por monitor' ('retorno ' + $(if ($dpiAjustado) { 'verdadeiro' } else { 'falso' }))
    } catch {
        Anotar 'DPI awareness por monitor' ('falhou: ' + $_.Exception.Message)
    }

    # 2. Resolução de 1920x1080. Se não trocar, registra a real e segue.
    $resolucaoAntes = [PilotoJanela.Resolucao]::Ler()
    $codigoRes = [PilotoJanela.Resolucao]::Trocar(1920, 1080)
    $resolucaoTrocada = ($codigoRes -eq 0)
    $resolucaoDepois = [PilotoJanela.Resolucao]::Ler()
    Anotar 'resolução: pedido 1920x1080' ('antes ' + ($resolucaoAntes -join 'x') + '; código ' + $codigoRes + '; agora ' + ($resolucaoDepois -join 'x'))

    # 3. Escala pela API do DisplayConfig. Se não pegar, o passo de DPI abaixo usa SLINT_SCALE_FACTOR.
    $idxPedido = [array]::IndexOf($EscalasPossiveis, $Escala)
    if ($idxPedido -lt 0) {
        Anotar 'escala: fora da tabela' ('escala ' + $Escala + ' não está na tabela; uso SLINT_SCALE_FACTOR se o DPI não bater')
    } else {
        $escalaLida = [PilotoJanela.Escala]::Ler()
        if ($null -eq $escalaLida) {
            Anotar 'escala: leitura do DisplayConfig' 'falhou; uso SLINT_SCALE_FACTOR se o DPI não bater'
        } else {
            $idxRecomendado = -$escalaLida[0]
            $passo = $idxPedido - $idxRecomendado
            $codigoEsc = [PilotoJanela.Escala]::Aplicar($passo)
            Anotar 'escala: pedido pelo DisplayConfig' ('escala ' + $Escala + '%, recomendada no índice ' + $idxRecomendado + ', passo ' + $passo + ', código ' + $codigoEsc)
        }
    }

    # 4. Abre o programa com o perfil normal do usuário.
    $p = Start-Process -FilePath $Exe -PassThru
    $abriu = Esperar-Janela $p 60
    if ($abriu) {
        # Confere a escala real na janela. Se não bater, fecha e abre de novo com SLINT_SCALE_FACTOR.
        $dpi = [PilotoJanela.Win]::GetDpiForWindow($p.MainWindowHandle)
        $dpiEsperado = [int][Math]::Round($Escala * 96 / 100)
        $escalaReal = [Math]::Round([double]$dpi * 100 / 96)
        Anotar 'escala real na janela (GetDpiForWindow)' ('dpi ' + $dpi + ', escala real ' + $escalaReal + '%, esperado dpi ' + $dpiEsperado)
        if ($dpi -ne $dpiEsperado) {
            Write-Host ('::warning::escala pedida ' + $Escala + '%, escala real ' + $escalaReal + '% (dpi ' + $dpi + '); o programa vai com SLINT_SCALE_FACTOR')
            Encerrar $p
            $env:SLINT_SCALE_FACTOR = ([double]$Escala / 100).ToString('0.00', [System.Globalization.CultureInfo]::InvariantCulture)
            Anotar 'escala: não pegou pelo DisplayConfig, usou SLINT_SCALE_FACTOR' ('valor ' + $env:SLINT_SCALE_FACTOR)
            $p = Start-Process -FilePath $Exe -PassThru
            $abriu = Esperar-Janela $p 60
            if ($abriu) {
                # A escala que vale agora é a da segunda abertura: é ela que as conferências usam.
                $dpi = [PilotoJanela.Win]::GetDpiForWindow($p.MainWindowHandle)
                $escalaReal = [Math]::Round([double]$dpi * 100 / 96)
                Anotar 'escala real depois de SLINT_SCALE_FACTOR' ('dpi ' + $dpi + ', escala real ' + $escalaReal + '%')
            }
        }
    }
    Conferir 'janela com título em 60 s' $abriu ('abriu: ' + $abriu)

    if ($abriu) {
        Start-Sleep -Seconds 5
        $h = $p.MainWindowHandle
        Conferir 'abre maximizada' ([PilotoJanela.Win]::IsZoomed($h)) (Descrever $h)
        Conferir 'ocupa a área útil' (Ocupa-Area-Util $h) (Descrever $h)
        Capturar '-aberta'

        # Restaura: tem de sair da maximização e começar dentro da tela.
        [void][PilotoJanela.Win]::ShowWindow($h, 9)
        Start-Sleep -Seconds 2
        Conferir 'restaura sem maximizar' (-not [PilotoJanela.Win]::IsZoomed($h)) (Descrever $h)
        Conferir 'restaurada começa dentro da tela' (Dentro-Da-Tela $h) (Descrever $h)
        # Abaixo de 150%, a restaurada cabe na área útil e fica no centro. A partir de 150%, o tamanho
        # mínimo (1280 lógicos) já ocupa 1920 px, e a conta não se aplica.
        if ($escalaReal -lt 150) {
            Conferir 'restaurada cabe e fica no centro' (Cabe-E-Centro $h) ((Descrever $h) + '; ' + (Descrever-Monitor $h))
        } else {
            Anotar 'restaurada cabe e fica no centro' ('não se aplica: escala real ' + $escalaReal + '%; o tamanho mínimo 1280x620 lógicos já ocupa 1920 px')
        }
        Capturar '-restaurada'

        # Maximiza de novo: tem de ficar certo outra vez (maximizada e ocupando a área útil).
        [void][PilotoJanela.Win]::ShowWindow($h, 3)
        Start-Sleep -Seconds 2
        $deNovo = ([PilotoJanela.Win]::IsZoomed($h)) -and (Ocupa-Area-Util $h)
        Conferir 'maximiza de novo certo' $deNovo (Descrever $h)
        Capturar '-de-novo'
    }
} catch {
    Conferir 'erro inesperado no ensaio da janela' $false $_.Exception.Message
} finally {
    Encerrar $p

    # Devolve a tela como estava: escala, resolução e a variável de ambiente.
    if ($null -ne $escalaLida) {
        $codigoVolta = [PilotoJanela.Escala]::Aplicar($escalaLida[1])
        Anotar 'escala devolvida ao valor anterior' ('código ' + $codigoVolta)
    }
    if ($resolucaoTrocada -and ($null -ne $resolucaoAntes)) {
        $codigoVoltaRes = [PilotoJanela.Resolucao]::Trocar($resolucaoAntes[0], $resolucaoAntes[1])
        Anotar 'resolução devolvida' ('código ' + $codigoVoltaRes + ', ' + ($resolucaoAntes -join 'x'))
    }
    if ($null -eq $envAntes) {
        Remove-Item Env:SLINT_SCALE_FACTOR -ErrorAction SilentlyContinue
    } else {
        $env:SLINT_SCALE_FACTOR = $envAntes
    }
}

$json = ConvertTo-Json -InputObject @($script:Resultados) -Depth 4
[System.IO.File]::WriteAllText((Join-Path $Saida ($Nome + '.json')), $json, (New-Object System.Text.UTF8Encoding -ArgumentList $false))

$falhas = @($script:Resultados | Where-Object { ($_.ok -is [bool]) -and (-not $_.ok) })
if ($falhas.Count -gt 0) { exit 1 }
exit 0
