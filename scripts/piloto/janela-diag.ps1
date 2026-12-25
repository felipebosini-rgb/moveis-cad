param([string]$Exe,[int]$Passo,[string]$Nome)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;using System.Runtime.InteropServices;
public static class D{
[StructLayout(LayoutKind.Sequential)]public struct R{public int l,t,r,b;}
[StructLayout(LayoutKind.Sequential)]public struct P{public int x,y;}
[DllImport("user32.dll")]public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr h,ref P p);
[DllImport("user32.dll")]public static extern bool ShowWindow(IntPtr h,int n);
[DllImport("user32.dll")]public static extern bool SetCursorPos(int x,int y);
}
'@
[void][D]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Medir($h,$rotulo,$seg){
  $t0=Get-Date; $ant=''
  while(((Get-Date)-$t0).TotalSeconds -lt $seg){
    $r=New-Object D+R; $p=New-Object D+P
    [void][D]::GetClientRect($h,[ref]$r); [void][D]::ClientToScreen($h,[ref]$p)
    $w=$r.r; $a=$r.b
    if($w -gt 10){
      $bmp=New-Object Drawing.Bitmap $w,1; $g=[Drawing.Graphics]::FromImage($bmp)
      $g.CopyFromScreen($p.x,($p.y+3),0,0,(New-Object Drawing.Size $w,1)); $g.Dispose()
      $ref=$bmp.GetPixel(5,0).ToArgb(); $n=0; for($x=5;$x -lt $w;$x+=5){ if($bmp.GetPixel($x,0).ToArgb() -eq $ref){$n=$x} }
      $bmp.Dispose()
      $s="cliente ${w}x$a desenho ate $n"
      if($s -ne $ant){ "{0} +{1:N1}s {2}" -f $rotulo,((Get-Date)-$t0).TotalSeconds,$s; $ant=$s }
    }
    Start-Sleep -Milliseconds 200
  }
}
$p=Start-Process $Exe -PassThru
for($i=0;$i -lt 300;$i++){ $p.Refresh(); if($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle -like '* - Axiordos Arq'){break}; Start-Sleep -Milliseconds 200 }
$h=$p.MainWindowHandle
Medir $h "$Nome abrir" 30
[void][D]::SetCursorPos(900,500); Start-Sleep 1; [void][D]::SetCursorPos(950,520)
Medir $h "$Nome depois do mouse" 10
[void][D]::ShowWindow($h,9); Medir $h "$Nome restaurar" 15
[void][D]::ShowWindow($h,3); Medir $h "$Nome maximizar" 25
Stop-Process -Id $p.Id -Force
