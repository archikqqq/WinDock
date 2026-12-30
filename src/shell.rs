use super::*;
use std::fs;
pub unsafe fn shortcut(p: &str) -> String {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    let resolve = || -> windows::core::Result<String> {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(PCWSTR(wide(p).as_ptr()), STGM_READ)?;
        let mut buf = [0; 4096];
        link.GetPath(&mut buf, null_mut(), 0)?;
        Ok(String::from_utf16_lossy(&buf)
            .trim_end_matches('\0')
            .to_owned())
    };
    if p.to_ascii_lowercase().ends_with(".lnk") {
        if let Ok(s) = resolve() {
            if !s.is_empty() {
                return s;
            }
        }
    }
    p.to_owned()
}
pub unsafe fn open(p: &str) -> bool {
    ShellExecuteW(
        null_mut(),
        null(),
        wide(p).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as usize
        > 32
}
pub unsafe fn dialog(h: HWND, icons: bool) -> Option<String> {
    let mut data: OPENFILENAMEW = zeroed();
    let mut file = [0u16; 4096];
    let filter = wide(if icons {
        "Icons\0*.png;*.ico;*.svg\0"
    } else {
        "Apps\0*.lnk;*.exe\0"
    });
    data.lStructSize = size_of::<OPENFILENAMEW>() as _;
    data.hwndOwner = h;
    data.lpstrFilter = filter.as_ptr();
    data.lpstrFile = file.as_mut_ptr();
    data.nMaxFile = 4096;
    data.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT;
    (GetOpenFileNameW(&mut data) != 0).then(|| {
        String::from_utf16_lossy(&file)
            .trim_end_matches('\0')
            .into()
    })
}
pub unsafe fn folder(h: HWND) -> Option<PathBuf> {
    let mut b: BROWSEINFOW = zeroed();
    b.hwndOwner = h;
    b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    let mut display = [0; 260];
    b.pszDisplayName = display.as_mut_ptr();
    let id = SHBrowseForFolderW(&b);
    if id.is_null() {
        return None;
    }
    let mut buf = [0; 260];
    let ok = SHGetPathFromIDListW(id, buf.as_mut_ptr());
    CoTaskMemFree(id.cast());
    (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf).trim_end_matches('\0')))
}
pub fn files(root: &Path, depth: u8, icons: bool, res: &mut Vec<String>) {
    use std::os::windows::fs::MetadataExt;
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            if res.len() >= 4096 {
                break;
            }
            let p = entry.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_attributes() & 0x400 != 0 {
                continue;
            }
            if m.is_dir() {
                files(&p, depth - 1, icons, res)
            } else {
                let s = p.to_string_lossy().to_string();
                if (icons && supported(&s, true) && m.len() < 4194304)
                    || (!icons && s.to_lowercase().ends_with(".lnk"))
                {
                    res.push(s)
                }
            }
        }
    }
}
pub fn apps() -> Vec<String> {
    let mut list = vec![];
    for dir in ["APPDATA", "ProgramData"] {
        if let Some(root) = std::env::var_os(dir) {
            files(
                &PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"),
                6,
                false,
                &mut list,
            )
        }
    }
    list.sort_by_cached_key(|s| name(s).to_lowercase());
    list.dedup();
    list
}
pub unsafe fn tray(h: HWND, icon: HICON, action: u32) -> bool {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    d.hWnd = h;
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = TRAY;
    d.hIcon = icon;
    d.szTip[..8].copy_from_slice(&wide("WinDock"));
    Shell_NotifyIconW(action, &d) != 0
}
pub unsafe fn popup(h: HWND, rows: Vec<(usize, String)>) -> usize {
    let m = CreatePopupMenu();
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    for (id, s) in rows {
        AppendMenuW(
            m,
            if id == 0 { MF_SEPARATOR } else { MF_STRING },
            id,
            wide(&s.replace('&', "&&")).as_ptr(),
        );
    }
    SetForegroundWindow(h);
    let a = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    a as usize
}
pub unsafe fn startup(set: Option<bool>) -> bool {
    let mut key = null_mut();
    let n = wide("VEXER WinDock");
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        wide(r"Software\Microsoft\Windows\CurrentVersion\Run").as_ptr(),
        0,
        KEY_QUERY_VALUE | if set.is_some() { KEY_SET_VALUE } else { 0 },
        &mut key,
    ) != 0
    {
        return false;
    }
    if let Some(on) = set {
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let path = wide(&format!("\"{}\"", exe.display()));
                RegSetValueExW(
                    key,
                    n.as_ptr(),
                    0,
                    REG_SZ,
                    path.as_ptr().cast(),
                    (path.len() * 2) as _,
                );
            }
        } else {
            RegDeleteValueW(key, n.as_ptr());
        }
    }
    let active = RegQueryValueExW(key, n.as_ptr(), null(), null_mut(), null_mut(), null_mut()) == 0;
    RegCloseKey(key);
    active
}
pub fn media(action: usize) -> Option<String> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Sessions;
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).ok()?;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    let _apartment = Apartment;
    let s = Sessions::RequestAsync()
        .ok()?
        .join()
        .ok()?
        .GetCurrentSession()
        .ok()?;
    if action == 0 {
        let m = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        return Some(format!("{}  ·  {}", m.Artist().ok()?, m.Title().ok()?));
    }
    let op = match action {
        1 => s.TrySkipPreviousAsync(),
        2 => s.TryTogglePlayPauseAsync(),
        _ => s.TrySkipNextAsync(),
    };
    op.ok()?.join().ok()?.then(String::new)
}
pub unsafe fn notifications() {
    let mut inputs = [INPUT::default(); 4];
    for (i, key) in [VK_LWIN, 0x4e, 0x4e, VK_LWIN].into_iter().enumerate() {
        inputs[i].r#type = INPUT_KEYBOARD;
        inputs[i].Anonymous.ki.wVk = key;
        if i >= 2 {
            inputs[i].Anonymous.ki.dwFlags = KEYEVENTF_KEYUP
        }
    }
    SendInput(4, inputs.as_ptr(), size_of::<INPUT>() as _);
}
unsafe fn state(value: Option<usize>) -> usize {
    let mut d: APPBARDATA = zeroed();
    d.cbSize = size_of::<APPBARDATA>() as _;
    if let Some(v) = value {
        d.lParam = v as _;
        SHAppBarMessage(ABM_SETSTATE, &mut d);
    }
    SHAppBarMessage(ABM_GETSTATE, &mut d)
}
pub unsafe fn restore() {
    let path = appfile("shell-state");
    if let Ok(old) = fs::read_to_string(&path) {
        if let Ok(v) = old.parse::<usize>() {
            if v <= 3 && state(None) == v | 1 {
                state(Some(v));
            }
            if state(None) & 1 == v & 1 {
                let _ = fs::remove_file(path);
            }
        }
    }
}
pub unsafe fn guard(pid: u32) {
    let handle = OpenProcess(0x100000, 0, pid);
    if !handle.is_null() {
        WaitForSingleObject(handle, INFINITE);
        CloseHandle(handle);
    }
    restore();
}
pub unsafe fn hide_taskbar() -> bool {
    use std::os::windows::process::CommandExt;
    let old = state(None);
    if old & 1 != 0 {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    if fs::write(appfile("shell-state"), old.to_string()).is_err() {
        return false;
    }
    if std::process::Command::new(exe)
        .args(["--restore", &std::process::id().to_string()])
        .args(std::env::args().filter(|a| a == "--qa"))
        .creation_flags(0x08000000)
        .spawn()
        .is_err()
    {
        restore();
        return false;
    }
    state(Some(old | 1)) & 1 != 0
}
pub fn import_icon(path: &str) -> Option<String> {
    if !supported(path, true) || fs::metadata(path).ok()?.len() > 4194304 {
        return None;
    }
    if !path.to_lowercase().ends_with(".svg") {
        return Some(path.into());
    }
    let mut buf = fs::read_to_string(path).ok()?;
    while let Some(i) = buf.find("<filter ") {
        let j = buf[i..].find("</filter>")?;
        buf.replace_range(i..i + j + 9, "");
    }
    let lower = buf.to_ascii_lowercase();
    if [
        "<script",
        "<!doctype",
        "<foreignobject",
        "<style",
        "@import",
        "javascript:",
        "onload=",
    ]
    .iter()
    .any(|x| lower.contains(x))
    {
        return None;
    }
    let mut opts = resvg::usvg::Options::default();
    opts.image_href_resolver.resolve_string = Box::new(|_, _| None);
    opts.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    let tree = resvg::usvg::Tree::from_str(&buf, &opts).ok()?;
    let mut map = resvg::tiny_skia::Pixmap::new(192, 192)?;
    let scale = 192. / tree.size().width().max(tree.size().height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut map.as_mut(),
    );
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    buf.hash(&mut h);
    let out = appfile(&format!("icon-{}.png", h.finish()));
    map.save_png(&out).ok()?;
    Some(out.to_string_lossy().into())
}
pub unsafe fn paste(hwnd: HWND) -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    if OpenClipboard(hwnd) == 0 {
        return None;
    }
    let h = GetClipboardData(13);
    let mut result = None;
    if !h.is_null() {
        let p = GlobalLock(h) as *const u16;
        if !p.is_null() {
            let raw = std::slice::from_raw_parts(p, (GlobalSize(h) / 2).min(128));
            result = Some(String::from_utf16_lossy(
                raw.split(|c| *c == 0).next().unwrap_or_default(),
            ));
            GlobalUnlock(h);
        }
    }
    CloseClipboard();
    result
}
#[test]
fn local_pack() {
    let mut fileset = vec![];
    if Path::new("WhiteSur").exists() {
        files(Path::new("WhiteSur"), 7, true, &mut fileset);
        assert!(!fileset.is_empty());
        for p in &fileset {
            assert!(import_icon(p).is_some(), "{}", name(p));
        }
    }
    let p = appfile("unsafe.svg");
    fs::write(&p, "<svg><script>alert()</script></svg>").unwrap();
    assert!(import_icon(p.to_str().unwrap()).is_none());
}
