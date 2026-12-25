# For a computer that is thrown away afterwards: locks the screen and takes
# pictures of it, which only Windows itself may do. Runs three times: as the
# administrator who starts it, as the system in the background, and as the
# system on the locked screen. There it signs in with LoginWiz, first with a
# wrong password and then with the right one, which it has made up before.
param([string]$Out = 'target\pictures', [ValidateSet('lock', 'cross', 'look')][string]$Step = 'lock')
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Screen {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Start {
        public int size; public string reserved, desktop, title;
        public int x, y, width, height, columns, rows, fill, flags;
        public short show, more; public IntPtr rest, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Started { public IntPtr process, thread; public int id, threadId; }
    [DllImport("user32.dll")] public static extern bool LockWorkStation();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, int flags, IntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(int what, int x, int y, int data, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScanW(char letter);
    [DllImport("kernel32.dll")] public static extern int WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool OpenProcessToken(IntPtr process, int access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool DuplicateTokenEx(IntPtr token, int access, IntPtr about, int level, int kind, out IntPtr copy);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool SetTokenInformation(IntPtr token, int what, ref int value, int length);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessAsUserW(IntPtr token, string program, string command, IntPtr a, IntPtr b,
        bool inherit, int flags, IntPtr environment, string folder, ref Start start, out Started started);
    static void Check(bool good) { if (!good) throw new System.ComponentModel.Win32Exception(); }

    // Starts a program as the system on the screen that asks for passwords.
    public static void Cross(string command) {
        IntPtr token, copy; Started started;
        int session = WTSGetActiveConsoleSessionId();
        Check(OpenProcessToken(GetCurrentProcess(), 0xF01FF, out token));
        Check(DuplicateTokenEx(token, 0xF01FF, IntPtr.Zero, 2, 1, out copy));
        Check(SetTokenInformation(copy, 12, ref session, 4));
        var start = new Start { desktop = "winsta0\\winlogon" };
        start.size = Marshal.SizeOf(start);
        Check(CreateProcessAsUserW(copy, null, command, IntPtr.Zero, IntPtr.Zero, false, 0x08000000,
            IntPtr.Zero, null, ref start, out started));
    }
}
'@

function Again([string]$Step) {
    "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Step $Step -Out `"$Out`""
}

switch ($Step) {
    'lock' {
        $Out = (New-Item $Out -ItemType Directory -Force).FullName
        # A server wants Ctrl+Alt+Delete first. Other versions do not.
        Set-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System DisableCAD 1
        $password = 'Wiz' + [guid]::NewGuid().ToString('N')
        Set-LocalUser $env:USERNAME -Password (ConvertTo-SecureString $password -AsPlainText -Force)
        # Not next to the pictures, because those are kept.
        $password | Set-Content $env:windir\Temp\wiz-look.txt
        [Screen]::LockWorkStation()
        Start-Sleep 5
        $run = New-ScheduledTaskAction -Execute powershell.exe -Argument ((Again cross) -replace '^\S+ ')
        Register-ScheduledTask wiz-look -Action $run -User SYSTEM -Force | Out-Null
        Start-ScheduledTask wiz-look
        for ($i = 0; $i -lt 90 -and -not (Test-Path "$Out\done.txt"); $i++) { Start-Sleep 1 }
        Unregister-ScheduledTask wiz-look -Confirm:$false
        Get-ChildItem $Out | Select-Object Name, Length | Format-Table
        Get-Content "$Out\*.txt"
        if ("$(Get-Content "$Out\result.txt" -ErrorAction SilentlyContinue)" -ne 'wrong: locked, right: open') {
            throw 'Signing in on the locked screen did not go as it should.'
        }
    }
    'cross' {
        try { [Screen]::Cross((Again look)) } catch { "$_" | Set-Content "$Out\cross.txt" }
    }
    'look' {
        try {
            Add-Type -AssemblyName System.Drawing, System.Windows.Forms
            function Shot($Name) {
                $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
                $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
                [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
                $picture.Save("$Out\$Name.png")
            }
            function Key([byte]$Key) {
                [Screen]::keybd_event($Key, 0, 0, 0); [Screen]::keybd_event($Key, 0, 2, 0)
                Start-Sleep -Milliseconds 400
            }
            function Click($X, $Y) {
                [Screen]::SetCursorPos($X, $Y) | Out-Null
                Start-Sleep -Milliseconds 300
                [Screen]::mouse_event(2, 0, 0, 0, 0); [Screen]::mouse_event(4, 0, 0, 0, 0)
                Start-Sleep 2
            }
            function Send-Text($Text) {
                foreach ($letter in $Text.ToCharArray()) {
                    $key = [Screen]::VkKeyScanW($letter)
                    if ($key -band 256) { [Screen]::keybd_event(0x10, 0, 0, 0) }
                    [Screen]::keybd_event($key -band 255, 0, 0, 0)
                    [Screen]::keybd_event($key -band 255, 0, 2, 0)
                    if ($key -band 256) { [Screen]::keybd_event(0x10, 0, 2, 0) }
                    Start-Sleep -Milliseconds 30
                }
            }
            # Windows ends this program when the screen opens.
            function State {
                $own = (Get-Process -Id $PID).SessionId
                $screen = Get-Process LogonUI -ErrorAction SilentlyContinue | Where-Object SessionId -eq $own
                if ($screen) { 'locked' } else { 'open' }
            }
            $password = Get-Content $env:windir\Temp\wiz-look.txt
            Remove-Item $env:windir\Temp\wiz-look.txt
            Shot 1-locked
            Key 0x20; Start-Sleep 3
            Shot 2-opened
            Click 512 500
            Shot 3-options
            # The way that was not chosen before.
            Click 480 562
            Shot 4-ours
            Send-Text 'wrong'
            Shot 5-typed
            Key 0x0D; Start-Sleep 3
            Shot 6-wrong
            Key 0x0D; Start-Sleep 2
            Shot 7-again
            Get-Process LogonUI | ForEach-Object { $_.Modules.ModuleName } |
                Where-Object { $_ -match 'provider|cred' } | Set-Content "$Out\loaded.txt"
            $wrong = State
            Send-Text $password
            Key 0x0D; Start-Sleep 4
            "wrong: $wrong, right: $(State)" | Set-Content "$Out\result.txt"
        } catch { "$_" | Set-Content "$Out\look.txt" }
        'done' | Set-Content "$Out\done.txt"
    }
}
