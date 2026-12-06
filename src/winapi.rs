//! Direct Win32 calls: lock screen, turn off display, read system language,
//! detect full-screen foreground window. No powershell, no extra deps beyond
//! the `windows` crate (already pulled in by fc-gpui).
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, SendMessageW, SC_MONITORPOWER, WM_SYSCOMMAND,
};

/// Lock the workstation (equivalent to Win+L).
pub fn lock_workstation() {
    unsafe {
        let _ = LockWorkStation();
    }
}

/// Power off the display. lParam = 2 means "the screen is being powered off".
pub fn turn_off_display() {
    unsafe {
        let _ = SendMessageW(
            HWND(0xFFFFisize as *mut std::ffi::c_void), // HWND_BROADCAST
            WM_SYSCOMMAND,
            Some(WPARAM(SC_MONITORPOWER as usize)),
            Some(LPARAM(2isize)),
        );
    }
}

/// Show the native Windows color picker, seeded with `current` (r, g, b).
/// Returns the chosen color, or `None` if the user cancelled.
pub fn pick_color(current: (u8, u8, u8)) -> Option<(u8, u8, u8)> {
    let (r, g, b) = current;
    let mut custom = [COLORREF(0); 16];
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: unsafe { GetForegroundWindow() },
        rgbResult: COLORREF(((b as u32) << 16) | ((g as u32) << 8) | r as u32),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut cc).as_bool() } {
        let v = cc.rgbResult.0;
        Some((
            (v & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            ((v >> 16) & 0xff) as u8,
        ))
    } else {
        None
    }
}

/// Read the Windows UI locale and map to our language code.
pub fn system_language() -> String {
    let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if len <= 0 {
        return "en".into();
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    let name = full.split('\0').next().unwrap_or("");
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("zh") {
        if lower.contains("tw") || lower.contains("hk") || lower.contains("mo") || lower.contains("hant")
        {
            "zh-Hant".into()
        } else {
            "zh-Hans".into()
        }
    } else {
        "en".into()
    }
}

/// True if the foreground window covers an entire monitor (full-screen app).
pub fn is_foreground_fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon.0.is_null() {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).0 == 0 {
            return false;
        }
        let mon = mi.rcMonitor;
        rect.left <= mon.left
            && rect.top <= mon.top
            && rect.right >= mon.right
            && rect.bottom >= mon.bottom
    }
}

/// Current local wall-clock time formatted as "HH:MM".
pub fn local_time_hhmm() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

/// Current local time broken down into the string forms the message
/// scheduler compares against.
pub struct LocalNow {
    /// "YYYY-MM-DD"
    pub date: String,
    /// "HH:MM:SS"
    pub time: String,
    /// "YYYY-MM-DD HH:MM:SS"
    pub datetime: String,
    /// 0 = Sunday .. 6 = Saturday
    pub weekday: u16,
}

pub fn now() -> LocalNow {
    let st = unsafe { GetLocalTime() };
    let date = format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay);
    let time = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
    LocalNow {
        datetime: format!("{} {}", date, time),
        date,
        time,
        weekday: st.wDayOfWeek,
    }
}

/// Equivalent of `shutdown /p /f`: force-close every application and power
/// off immediately, with no warning or delay.
pub fn shutdown_poweroff() {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
        SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Shutdown::{
        EWX_FORCE, EWX_POWEROFF, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED,
        SHTDN_REASON_MAJOR_APPLICATION, SHTDN_REASON_MINOR_OTHER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        // Shutdown requires the SeShutdownPrivilege privilege on the token.
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_ok()
        {
            let mut luid = LUID::default();
            if LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid).is_ok() {
                let privileges = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES {
                        Luid: luid,
                        Attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                let _ = AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None);
            }
            let _ = CloseHandle(token);
        }

        let _ = ExitWindowsEx(
            EWX_POWEROFF | EWX_FORCE,
            SHTDN_REASON_MAJOR_APPLICATION | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
        );
    }
}

/// Delete the notification-area icon registered by gpui's tray implementation.
///
/// gpui registers the icon on its hidden message-only window (class
/// `Zed::PlatformWindow`, icon id 1). It normally deletes the icon in
/// `WindowsTray::drop`, but our tray callbacks keep the platform state alive,
/// so that drop never runs and Explorer keeps a stale icon after exit.
/// Deleting it explicitly while the message window still exists fixes that.
pub fn remove_tray_icon() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetClassNameW, GetWindowThreadProcessId, HWND_MESSAGE,
    };
    use windows::core::PCWSTR;

    unsafe {
        let pid = std::process::id();
        let mut after: Option<HWND> = None;
        loop {
            let Ok(hwnd) = FindWindowExW(Some(HWND_MESSAGE), after, PCWSTR::null(), PCWSTR::null())
            else {
                break;
            };
            after = Some(hwnd);

            // Only touch our own gpui platform window; other gpui-based apps
            // (e.g. Zed) use the same class name and must not lose their icon.
            let mut win_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid != pid {
                continue;
            }
            let mut buf = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut buf);
            let class = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
            if class != "Zed::PlatformWindow" {
                continue;
            }

            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            break;
        }
    }
}
