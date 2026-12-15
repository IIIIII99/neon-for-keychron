param(
    [ValidateSet('ping','rgb_toggle','rgb_on','rgb_off','rgb_brightness','rgb_next','rgb_prev','rgb_hue','nkro_toggle')]
    [string]$Command = 'ping',
    [int]$Param = 0,
    [int]$BitDelayMs = 25
)

$cmdMap = @{
    ping           = 0x1
    rgb_toggle     = 0x2
    rgb_on         = 0x3
    rgb_off        = 0x4
    rgb_brightness = 0x5
    rgb_next       = 0x6
    rgb_prev       = 0x7
    rgb_hue        = 0x8
    nkro_toggle    = 0x9
}

$cmdId = $cmdMap[$Command]
$p4 = $Param -band 0x0F
$magic = 0xA
$crc = ($magic -bxor $cmdId -bxor $p4) -band 0x0F
$frame = ($magic -shl 12) -bor ($cmdId -shl 8) -bor ($p4 -shl 4) -bor $crc

$code = @"
using System;
using System.Threading;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public class NkBtDownlink {
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Auto)]
    static extern IntPtr SetupDiGetClassDevs(ref Guid ClassGuid, IntPtr Enumerator, IntPtr hwndParent, uint Flags);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiEnumDeviceInterfaces(IntPtr DeviceInfoSet, IntPtr DeviceInfoData, ref Guid InterfaceClassGuid, uint MemberIndex, ref SP_DEVICE_INTERFACE_DATA DeviceInterfaceData);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Auto)]
    static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr DeviceInfoSet, ref SP_DEVICE_INTERFACE_DATA DeviceInterfaceData, IntPtr DeviceInterfaceDetailData, uint DeviceInterfaceDetailDataSize, out uint RequiredSize, IntPtr DeviceInfoData);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr DeviceInfoSet);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Auto)]
    static extern SafeFileHandle CreateFile(string lpFileName, uint dwDesiredAccess, uint dwShareMode, IntPtr lpSecurityAttributes, uint dwCreationDisposition, uint dwFlagsAndAttributes, IntPtr hTemplateFile);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(SafeFileHandle hDevice, uint dwIoControlCode, ref KEYBOARD_INDICATOR_PARAMETERS lpInBuffer, uint nInBufferSize, out KEYBOARD_INDICATOR_PARAMETERS lpOutBuffer, uint nOutBufferSize, out uint lpBytesReturned, IntPtr lpOverlapped);
    [DllImport("user32.dll")]
    static extern short GetKeyState(int nVirtKey);

    [StructLayout(LayoutKind.Sequential)] struct SP_DEVICE_INTERFACE_DATA { public uint cbSize; public Guid InterfaceClassGuid; public uint Flags; public IntPtr Reserved; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBOARD_INDICATOR_PARAMETERS { public ushort UnitId; public ushort LedFlags; }

    static string FindBtK8ProKeyboard() {
        Guid kbdGuid = new Guid("884b96c3-56ef-11d1-bc8c-00a0c91405dd");
        IntPtr set = SetupDiGetClassDevs(ref kbdGuid, IntPtr.Zero, IntPtr.Zero, 0x12);
        try {
            SP_DEVICE_INTERFACE_DATA did = new SP_DEVICE_INTERFACE_DATA();
            did.cbSize = (uint)Marshal.SizeOf(typeof(SP_DEVICE_INTERFACE_DATA));
            for (uint i = 0; SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref kbdGuid, i, ref did); i++) {
                uint req = 0;
                SetupDiGetDeviceInterfaceDetail(set, ref did, IntPtr.Zero, 0, out req, IntPtr.Zero);
                IntPtr buf = Marshal.AllocHGlobal((int)req);
                try {
                    Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 6);
                    if (SetupDiGetDeviceInterfaceDetail(set, ref did, buf, req, out req, IntPtr.Zero)) {
                        string path = Marshal.PtrToStringAuto(IntPtr.Add(buf, 4));
                        if (path.IndexOf("00001124", StringComparison.OrdinalIgnoreCase) >= 0 &&
                            path.IndexOf("3434", StringComparison.OrdinalIgnoreCase) >= 0 &&
                            path.IndexOf("0280", StringComparison.OrdinalIgnoreCase) >= 0 &&
                            path.IndexOf("col01", StringComparison.OrdinalIgnoreCase) >= 0) {
                            return path;
                        }
                    }
                } finally { Marshal.FreeHGlobal(buf); }
            }
        } finally { SetupDiDestroyDeviceInfoList(set); }
        return null;
    }

    public static void SendFrame(ushort frame, int delayMs) {
        string path = FindBtK8ProKeyboard();
        if (path == null) { Console.WriteLine("K8 Pro BT keyboard (Col01) not found!"); return; }
        using (var h = CreateFile(path, 0u, 3, IntPtr.Zero, 3, 0, IntPtr.Zero)) {
            if (h.IsInvalid) { Console.WriteLine("Failed to open K8 Pro BT keyboard!"); return; }
            ushort baseFlags = 0;
            if ((GetKeyState(0x90) & 1) != 0) baseFlags |= 0x0002; // NumLock
            if ((GetKeyState(0x14) & 1) != 0) baseFlags |= 0x0004; // CapsLock
            KEYBOARD_INDICATOR_PARAMETERS outp; uint ret;

            bool clk = false;
            // Ensure known idle state (CLK=0, DATA=0)
            var idle = new KEYBOARD_INDICATOR_PARAMETERS { UnitId = 0, LedFlags = baseFlags };
            DeviceIoControl(h, 0x000B0008u, ref idle, 4, out outp, 0, out ret, IntPtr.Zero);
            Thread.Sleep(delayMs);

            for (int bit = 15; bit >= 0; bit--) {
                clk = !clk;
                bool data = ((frame >> bit) & 1) != 0;
                ushort flags = baseFlags;
                if (clk)  flags |= 0x0001; // ScrollLock = CLK
                if (data) flags |= 0x0008; // Kana = DATA
                var p = new KEYBOARD_INDICATOR_PARAMETERS { UnitId = 0, LedFlags = flags };
                DeviceIoControl(h, 0x000B0008u, ref p, 4, out outp, 0, out ret, IntPtr.Zero);
                Thread.Sleep(delayMs);
            }
            // Restore clean baseFlags (preserve user's NumLock/CapsLock)
            DeviceIoControl(h, 0x000B0008u, ref idle, 4, out outp, 0, out ret, IntPtr.Zero);
            Console.WriteLine(string.Format("Sent NK-BT-LINK frame 0x{0:X4} ({1} ms total) over {2}", frame, 17 * delayMs, path));
        }
    }
}
"@
Add-Type -TypeDefinition $code -Language CSharp
[NkBtDownlink]::SendFrame([uint16]$frame, $BitDelayMs)
