use super::*;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering::Relaxed};
static DOCK: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static RESTART: AtomicU32 = AtomicU32::new(0);
const UPDATE: u32 = WM_APP + 2;
const EXIT: u32 = WM_APP + 3;
const HIDE: u32 = WM_APP + 4;
pub const FRAME: usize = 1;
pub const PREVIEW: usize = 2;
pub const LEAVE: usize = 3;
pub const CLOCK: usize = 4;
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    obj: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if h.is_null() || obj != 0 || event == EVENT_OBJECT_LOCATIONCHANGE && h != GetForegroundWindow()
    {
        return;
    }
    if event >= EVENT_OBJECT_CREATE
        && event != EVENT_OBJECT_DESTROY
        && event != EVENT_OBJECT_HIDE
        && GetAncestor(h, GA_ROOT) != h
    {
        return;
    }
    let dock = DOCK.load(Relaxed);
    if !dock.is_null() {
        SetTimer(dock, 6, 90, None);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let d = DOCK.load(Relaxed);
    if !d.is_null() {
        if m == RESTART.load(Relaxed) && h == d {
            PostMessageW(d, UPDATE, 1, 0);
            return 0;
        }
        match m {
            WM_CLOSE => {
                PostMessageW(d, if h == d { EXIT } else { HIDE }, 0, 0);
                return 0;
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_THEMECHANGED => {
                SetTimer(d, 7, 150, None);
                return 0;
            }
            WM_DROPFILES => {
                PostMessageW(d, WM_APP + 20, w, 0);
                return 0;
            }
            WM_QUERYENDSESSION => return 1,
            WM_ENDSESSION if w != 0 => {
                shell::restore();
                return 0;
            }
            WM_KILLFOCUS => {
                PostMessageW(d, WM_APP + 15, h as usize, 0);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(h, m, w, l)
}
unsafe fn hwnd(class: &[u16], title: &str, flags: u32) -> HWND {
    let h = CreateWindowExW(
        (if title.ends_with("Settings") {
            WS_EX_APPWINDOW
        } else {
            WS_EX_TOOLWINDOW
        }) | WS_EX_TOPMOST
            | flags,
        class.as_ptr(),
        wide(title).as_ptr(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    assert!(!h.is_null());
    h
}
pub unsafe fn run() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--restore") {
        if let Some(pid) = args.get(2).and_then(|s| s.parse().ok()) {
            shell::guard(pid)
        }
        return;
    }
    let qa = args.iter().any(|a| a == "--qa");
    let class = wide(if qa {
        "VEXER.WinDock.QA"
    } else {
        "VEXER.WinDock"
    });
    if args.iter().any(|a| a == "--quit") {
        let old = FindWindowW(class.as_ptr(), wide("WinDock").as_ptr());
        if !old.is_null() {
            PostMessageW(old, WM_CLOSE, 0, 0);
        }
        return;
    }
    let mutex = CreateMutexW(null(), 0, class.as_ptr());
    if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
        let old = FindWindowW(class.as_ptr(), wide("WinDock").as_ptr());
        if !old.is_null() {
            PostMessageW(old, WM_APP + 16, 0, 0);
        }
        return;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
    let _g = Graphics::start();
    let logo = Surface::logo();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: logo,
        ..Default::default()
    };
    assert_ne!(RegisterClassW(&wc), 0);
    let dock = hwnd(&class, "WinDock", WS_EX_LAYERED | WS_EX_ACCEPTFILES);
    let sheet = hwnd(&class, "WinDock · Settings", WS_EX_LAYERED);
    let top = hwnd(&class, "WinDock · Status", WS_EX_LAYERED | WS_EX_NOACTIVATE);
    let tip = hwnd(
        &class,
        "WinDock · Preview",
        WS_EX_LAYERED | WS_EX_NOACTIVATE,
    );
    let glass = hwnd(
        &class,
        "WinDock · Material",
        WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
    );
    let thumb = hwnd(&class, "WinDock · Thumbnail", WS_EX_NOACTIVATE);
    DOCK.store(dock, Relaxed);
    RESTART.store(
        RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        Relaxed,
    );
    shell::restore();
    let dirty = appfile("session.lock");
    let mut c = Config::load();
    if dirty.exists() {
        c.lite = true;
        c.taskbar = false
    }
    let _ = std::fs::write(&dirty, b"running");
    if qa {
        c.taskbar = false;
    }
    if c.taskbar {
        c.taskbar = shell::hide_taskbar();
    }
    let mut a = App {
        dock,
        sheet,
        top,
        tip,
        glass,
        thumb,
        theme: Theme::get(&c),
        c,
        screen: Screen::default(),
        items: vec![],
        cache: HashMap::new(),
        springs: vec![],
        hot: None,
        down: None,
        drag: false,
        key: false,
        paused: false,
        full: false,
        foreground: null_mut(),
        hidden: false,
        last: Instant::now(),
        pos: POINT::default(),
        width: 0,
        page: 0,
        sel: 0,
        query: String::new(),
        apps: vec![],
        results: vec![],
        song: String::new(),
        thumbnail: 0,
        still: false,
        active: false,
        view: 0,
        preview_item: None,
        scale: 1.,
        startup: shell::startup(None),
        hide_level: 0.,
        pack_backup: None,
    };
    let mut hooks = vec![];
    for (first, last) in [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    ] {
        hooks.push(SetWinEventHook(
            first,
            last,
            null_mut(),
            Some(changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        ));
    }
    shell::tray(dock, logo, NIM_ADD);
    DragAcceptFiles(dock, 1);
    let hotkey = RegisterHotKey(dock, 1, MOD_ALT | MOD_NOREPEAT, VK_OEM_2 as _) != 0;
    a.update(true);
    if args.iter().any(|a| a == "--center") {
        a.show(3);
    } else if args.iter().any(|a| a == "--settings") {
        a.show(1);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        let h = msg.hwnd;
        let w = msg.wParam;
        let l = msg.lParam;
        let m = msg.message;
        if m == EXIT {
            break;
        }
        if m == UPDATE {
            shell::tray(dock, logo, NIM_ADD);
            a.update(true);
            continue;
        }
        if m == HIDE {
            a.close();
            continue;
        }
        if m == WM_APP + 16 {
            a.show(1);
            continue;
        }
        if m == WM_APP + 15 {
            if w == dock as usize {
                a.key = false;
                a.leave()
            }
            if w == sheet as usize && a.view > 1 && GetForegroundWindow() != sheet {
                a.close()
            }
            continue;
        }
        if m == WM_APP + 20 {
            let drop = w as HDROP;
            let mut buf = [0; 4096];
            let mut ok = false;
            for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0).min(128) {
                let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), 4096);
                let path = String::from_utf16_lossy(&buf[..n as usize]);
                if supported(&path, false) {
                    a.c.pin(path, 128);
                    ok = true
                }
            }
            DragFinish(drop);
            if ok {
                a.commit()
            } else {
                a.alert(
                    "Перетащите приложение .exe или .lnk",
                    "Drop an .exe or .lnk application",
                )
            };
            continue;
        }
        if m == TRAY {
            if l as u32 == WM_RBUTTONUP {
                a.menu(None)
            } else if l as u32 == WM_LBUTTONUP {
                a.show(1)
            }
            continue;
        }
        if m == WM_HOTKEY {
            a.show(2);
            continue;
        }
        if m == WM_TIMER && h == dock {
            if w != CLOCK {
                KillTimer(dock, w);
            }
            match w {
                FRAME => a.render(),
                PREVIEW => a.preview(),
                LEAVE => {
                    if !a.key && a.down.is_none() && a.hot.is_none() && a.view == 0 {
                        a.hidden = a.c.hide;
                        a.render()
                    }
                }
                CLOCK => a.bar(),
                6 => a.update(false),
                7 => a.update(true),
                8 => a.no_tip(),
                _ => {}
            }
            continue;
        }
        if [sheet, dock, top, tip, thumb].contains(&h) {
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            let d = if h == sheet { a.scale } else { a.screen.dpi };
            let (x, y) = ((p.x as f32 / d) as i32, (p.y as f32 / d) as i32);
            match m {
                WM_MOUSEMOVE if h == dock || h == tip || h == thumb => {
                    let mut tm = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tm);
                    if h == dock {
                        a.hover(x, y)
                    } else {
                        KillTimer(dock, 8);
                        KillTimer(dock, LEAVE);
                    }
                    continue;
                }
                0x02a3 if h == dock || h == tip || h == thumb => {
                    a.leave();
                    continue;
                }
                WM_LBUTTONDOWN if h == dock => {
                    SetCapture(h);
                    a.down = a.hot.map(|i| (i, x));
                    a.render();
                    continue;
                }
                WM_LBUTTONUP if h == dock => {
                    ReleaseCapture();
                    if let Some((i, _)) = a.down.take() {
                        if a.drag {
                            if let Some(item) = a.items.get(i) {
                                a.c.pin(item.path.clone(), a.index(x).saturating_sub(1));
                                a.commit()
                            }
                        } else if a.hot == Some(i) {
                            a.activate(i)
                        }
                    }
                    a.drag = false;
                    a.render();
                    continue;
                }
                WM_LBUTTONUP if h == thumb || h == tip => {
                    if let Some(i) = a.hot.or(a.preview_item) {
                        a.activate(i)
                    }
                    continue;
                }
                WM_LBUTTONUP if h == top => {
                    a.bar_click(x);
                    continue;
                }
                WM_LBUTTONDOWN if h == sheet => {
                    a.click(x, y);
                    continue;
                }
                WM_RBUTTONUP if h == dock => {
                    a.menu(a.hot);
                    continue;
                }
                WM_KEYDOWN | WM_SYSKEYDOWN if h == dock || h == sheet => {
                    if a.keyboard(w as u16, h == sheet) {
                        continue;
                    }
                }
                WM_CHAR if h == sheet && a.view == 2 => {
                    if w == 22 {
                        if let Some(text) = shell::paste(sheet) {
                            a.query.extend(
                                text.chars()
                                    .filter(|c| !c.is_control())
                                    .take(128usize.saturating_sub(a.query.len())),
                            );
                            a.sel = 0;
                            a.paint_sheet()
                        }
                        continue;
                    }
                    if let Some(ch) = char::from_u32(w as u32).filter(|c| !c.is_control()) {
                        if a.query.len() < 128 {
                            a.query.push(ch);
                            a.sel = 0;
                            a.paint_sheet()
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    a.no_tip();
    DOCK.store(null_mut(), Relaxed);
    for hook in hooks {
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
    }
    if hotkey {
        UnregisterHotKey(dock, 1);
    }
    shell::tray(dock, logo, NIM_DELETE);
    shell::restore();
    let _ = std::fs::remove_file(dirty);
    for h in [tip, thumb, glass, top, sheet, dock] {
        DestroyWindow(h);
    }
    DestroyIcon(logo);
    CloseHandle(mutex);
    CoUninitialize();
}
