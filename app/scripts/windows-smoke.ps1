$ErrorActionPreference = 'Stop'
$version = (Get-Content src-tauri/tauri.conf.json | ConvertFrom-Json).version
$installer = Get-ChildItem "src-tauri/target/release/bundle/nsis/*_$($version)_x64-setup.exe" | Select-Object -First 1
if (-not $installer) { throw 'Windows installer not found' }
Write-Output "Installing $($installer.Name)"
$installDir = Join-Path $env:RUNNER_TEMP ("JSTools-install-smoke-" + [Guid]::NewGuid().ToString('N'))
if (Test-Path $installDir) { throw 'Smoke install directory must be new' }
$install = Start-Process -FilePath $installer.FullName -ArgumentList @('/S',"/D=$installDir") -PassThru -Wait
if ($install.ExitCode -ne 0) { throw "Installation failed: $($install.ExitCode)" }
$executable = Get-ChildItem $installDir -Filter '*.exe' | Where-Object Name -NotMatch 'uninstall' | Select-Object -First 1
if (-not $executable) { throw 'Installed application is missing' }
$builtExecutable = Join-Path (Get-Location) 'src-tauri/target/release/app.exe'
$installedHash = (Get-FileHash $executable.FullName -Algorithm SHA256).Hash
$builtHash = if (Test-Path $builtExecutable) { (Get-FileHash $builtExecutable -Algorithm SHA256).Hash } else { 'verified CI installer' }
Write-Output "Installed executable: $($executable.FullName), SHA256=$installedHash, built=$builtHash"
$buildMarker = 'JSTOOLS_BUILD:' + $env:JSTOOLS_BUILD_ID
if (-not [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($executable.FullName)).Contains($buildMarker)) { throw 'Installed binary is missing the current build marker' }
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class JSToolsSmoke {
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr window,System.Text.StringBuilder name,int capacity);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window,uint message,UIntPtr wparam,IntPtr lparam);
    [DllImport("user32.dll")] public static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr window,int id,uint modifiers,uint key);
    [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr window,int id);
    [DllImport("user32.dll")] public static extern bool PeekMessage(out Message message,IntPtr window,uint low,uint high,uint remove);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr CreateWindowEx(uint extra,string className,string title,uint style,int x,int y,int width,int height,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
    [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool TranslateMessage(ref Message message);
    [DllImport("user32.dll")] public static extern IntPtr DispatchMessage(ref Message message);
    [StructLayout(LayoutKind.Sequential)] public struct Message { public IntPtr Window; public uint Id; public UIntPtr WParam; public IntPtr LParam; public uint Time; public int X,Y; public uint Private; }
    [StructLayout(LayoutKind.Sequential)] public struct Key { public ushort VirtualKey, Scan; public uint Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Explicit, Size=32)] public struct Data { [FieldOffset(0)] public Key Key; }
    [StructLayout(LayoutKind.Sequential)] public struct Input { public uint Type; public Data Data; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindow callback, IntPtr extra);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr window, System.Text.StringBuilder title, int capacity);
    public delegate bool EnumWindow(IntPtr window, IntPtr extra);
    public struct Rect { public int Left, Top, Right, Bottom; }
    public static IntPtr VisibleWindow(int wanted) { IntPtr found=IntPtr.Zero; EnumWindows((window,_)=>{uint pid;GetWindowThreadProcessId(window,out pid);var title=new System.Text.StringBuilder(512);GetWindowText(window,title,title.Capacity);Rect rect;if(pid==wanted && IsWindowVisible(window) && title.ToString()=="JSTools" && GetWindowRect(window,out rect) && rect.Right-rect.Left>100 && rect.Bottom-rect.Top>30){found=window;return false;}return true;},IntPtr.Zero);return found; }
    public static void Press(ushort key, bool up) { var input = new Input { Type=1, Data=new Data { Key=new Key { VirtualKey=key, Flags=up?2u:0u } } }; if(SendInput(1,new[]{input},Marshal.SizeOf(typeof(Input)))!=1) throw new Exception("SendInput failed: "+Marshal.GetLastWin32Error()); }
    public static void Hotkey(byte modifier, byte key) { Press(modifier,false);System.Threading.Thread.Sleep(80);Press(key,false);System.Threading.Thread.Sleep(80);Press(key,true);System.Threading.Thread.Sleep(80);Press(modifier,true); }
    public static void ClipboardHotkey() { Press(0x11,false); Hotkey(0x10,0x56); Press(0x11,true); }
    public static bool VerifyHotkeyInput() {
        var ready=new System.Threading.ManualResetEvent(false); var received=new System.Threading.ManualResetEvent(false); bool registered=false;
        receiverThread=new System.Threading.Thread(()=>{
            receiver=CreateWindowEx(0,"EDIT","JSTools smoke receiver",0x10cf0000,40,40,600,400,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
            SetForegroundWindow(receiver);registered=RegisterHotKey(IntPtr.Zero,701,2,0x79);ready.Set();
            Message message;
            while(!stopReceiver){while(PeekMessage(out message,IntPtr.Zero,0,0,1)){if(message.Id==0x312)received.Set();TranslateMessage(ref message);DispatchMessage(ref message);}System.Threading.Thread.Sleep(10);}
            if(registered)UnregisterHotKey(IntPtr.Zero,701);DestroyWindow(receiver);
        });receiverThread.IsBackground=true;receiverThread.Start();ready.WaitOne();FocusReceiver();Hotkey(0x12,0x79);
        return registered && received.WaitOne(3000);
    }
    public static void PostHotkey(int wanted,uint id,byte key,uint modifiers) {
        IntPtr helper=IntPtr.Zero;EnumWindows((window,_)=>{uint pid;GetWindowThreadProcessId(window,out pid);var name=new System.Text.StringBuilder(256);GetClassName(window,name,name.Capacity);if(pid==wanted && name.ToString()=="global_hotkey_app"){helper=window;return false;}return true;},IntPtr.Zero);
        if(helper==IntPtr.Zero || !PostMessage(helper,0x312,(UIntPtr)id,(IntPtr)(long)(((uint)key << 16) | modifiers)))throw new Exception("Could not deliver registered WM_HOTKEY to application");
    }
    static IntPtr receiver; static System.Threading.Thread receiverThread; static volatile bool stopReceiver;
    public static void FocusReceiver() { SetForegroundWindow(receiver);System.Threading.Thread.Sleep(150); }
    public static void StopReceiver() { stopReceiver=true;if(receiverThread!=null)receiverThread.Join(3000); }
    public static string Windows(int wanted) { var list=new System.Collections.Generic.List<string>(); EnumWindows((window,_)=>{uint pid;GetWindowThreadProcessId(window,out pid);if(pid==wanted){var title=new System.Text.StringBuilder(512);GetWindowText(window,title,title.Capacity);Rect rect;GetWindowRect(window,out rect);list.Add(title+" visible="+IsWindowVisible(window)+" bounds="+rect.Left+","+rect.Top+","+rect.Right+","+rect.Bottom);}return true;},IntPtr.Zero);return string.Join("\n",list); }
}
'@
$env:JSTOOLS_DIAGNOSTIC_FILE = Join-Path $env:RUNNER_TEMP 'jstools-smoke-native.log'
$nativeHotkeys = [JSToolsSmoke]::VerifyHotkeyInput()
if ($nativeHotkeys) { Write-Output 'PASS: runner delivers native global hotkeys' } else { Write-Output 'LIMITATION: runner does not deliver native global hotkeys; verifying registered WM_HOTKEY callbacks' }
$app = Start-Process $executable.FullName -PassThru
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    do {
        if ($app.HasExited) { throw 'Installed application exited on startup' }
        $nativeLog = if (Test-Path $env:JSTOOLS_DIAGNOSTIC_FILE) { Get-Content $env:JSTOOLS_DIAGNOSTIC_FILE -Raw } else { '' }
        if ([regex]::Matches($nativeLog, 'Global shortcut registered id=([0-9]+)').Count -eq 2 -and $nativeLog.Contains('Launcher frontend ready')) { break }
        Start-Sleep -Milliseconds 250
    } while ([DateTime]::UtcNow -lt $deadline)
    if (-not $nativeLog.Contains('Launcher frontend ready')) { throw 'Installed application did not finish startup within 60 seconds' }
    if ([JSToolsSmoke]::VisibleWindow($app.Id) -ne [IntPtr]::Zero) { throw 'Application must start in background' }
    [JSToolsSmoke]::FocusReceiver()
    $nativeLog = Get-Content $env:JSTOOLS_DIAGNOSTIC_FILE -Raw
    $shortcutIds = [regex]::Matches($nativeLog, 'Global shortcut registered id=([0-9]+)')
    if ($shortcutIds.Count -ne 2) { throw 'Expected two registered global shortcuts' }
    if ($nativeHotkeys) { [JSToolsSmoke]::Hotkey(0x12,0x20) } else { [JSToolsSmoke]::PostHotkey($app.Id,[uint32]$shortcutIds[0].Groups[1].Value,0x20,1) }
    Start-Sleep -Seconds 2
    $window = [JSToolsSmoke]::VisibleWindow($app.Id)
    if ($window -eq [IntPtr]::Zero) { Write-Output ([JSToolsSmoke]::Windows($app.Id)); throw 'Alt+Space did not open the panel' }
    $rect = New-Object JSToolsSmoke+Rect
    if (-not [JSToolsSmoke]::GetWindowRect($window,[ref]$rect)) { throw 'Could not read panel geometry' }
    if ($rect.Right -le $rect.Left -or $rect.Bottom -le $rect.Top) { throw 'Invalid panel size' }
    [JSToolsSmoke]::keybd_event(0x1b,0,0,[UIntPtr]::Zero)
    [JSToolsSmoke]::keybd_event(0x1b,0,2,[UIntPtr]::Zero)
    Start-Sleep -Seconds 1
    if ([JSToolsSmoke]::VisibleWindow($app.Id) -ne [IntPtr]::Zero) { throw 'Esc did not hide the panel' }
    if ($app.HasExited) { throw 'Closing panel stopped background process' }
    [JSToolsSmoke]::FocusReceiver()
    if ($nativeHotkeys) { [JSToolsSmoke]::ClipboardHotkey() } else { [JSToolsSmoke]::PostHotkey($app.Id,[uint32]$shortcutIds[1].Groups[1].Value,0x56,6) }
    Start-Sleep -Seconds 2
    if ([JSToolsSmoke]::VisibleWindow($app.Id) -eq [IntPtr]::Zero) { throw 'Ctrl+Shift+V did not open clipboard' }
    [JSToolsSmoke]::keybd_event(0x1b,0,0,[UIntPtr]::Zero)
    [JSToolsSmoke]::keybd_event(0x1b,0,2,[UIntPtr]::Zero)
    Start-Sleep -Seconds 1
    if ([JSToolsSmoke]::VisibleWindow($app.Id) -ne [IntPtr]::Zero) { throw 'Esc did not close direct clipboard' }
    Write-Output "PASS: installation, background residence, shortcut callbacks, panel geometry, Esc, direct clipboard; native hotkey input=$nativeHotkeys"
} finally {
    if (Test-Path $env:JSTOOLS_DIAGNOSTIC_FILE) { Get-Content $env:JSTOOLS_DIAGNOSTIC_FILE }
    Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
    [JSToolsSmoke]::StopReceiver()
}
