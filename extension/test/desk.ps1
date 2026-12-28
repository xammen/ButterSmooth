# Starts the program in $env:HIDDEN_CMD on a desktop that is never shown, and ends it after so many seconds: desk.ps1 <name> [seconds]
param([string]$name,[int]$secs=90)
$cmd=$env:HIDDEN_CMD
Add-Type @"
using System;using System.Runtime.InteropServices;
public static class D{
[StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]public struct SI{public int cb;public string r;public string desk;public string t;public int x,y,xs,ys,xc,yc,fa,fl;public short sw,c2;public IntPtr r2,i,o,e;}
[StructLayout(LayoutKind.Sequential)]public struct PI{public IntPtr p,t;public int pid,tid;}
[DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)]public static extern IntPtr CreateDesktopW(string n,IntPtr a,IntPtr b,int f,uint acc,IntPtr s);
[DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]public static extern bool CreateProcessW(string a,string c,IntPtr p,IntPtr t,bool i,uint f,IntPtr e,string d,ref SI si,out PI pi);
[DllImport("kernel32.dll")]public static extern uint WaitForSingleObject(IntPtr h,uint ms);
[DllImport("kernel32.dll")]public static extern bool TerminateProcess(IntPtr h,uint c);
}
"@
$d=[D]::CreateDesktopW($name,[IntPtr]::Zero,[IntPtr]::Zero,0,0x10000000,[IntPtr]::Zero)
if($d -eq [IntPtr]::Zero){'no desktop';exit 1}
$si=New-Object D+SI;$si.cb=[Runtime.InteropServices.Marshal]::SizeOf($si);$si.desk=$name;$pi=New-Object D+PI
$ok=[D]::CreateProcessW([NullString]::Value,$cmd,[IntPtr]::Zero,[IntPtr]::Zero,$false,0,[IntPtr]::Zero,[NullString]::Value,[ref]$si,[ref]$pi)
"pid $($pi.pid) $ok"
[void][D]::WaitForSingleObject($pi.p,$secs*1000);[void][D]::TerminateProcess($pi.p,0)
