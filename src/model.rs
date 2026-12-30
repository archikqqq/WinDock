use super::*;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub pins: Vec<String>,
    pub icons: HashMap<String, String>,
    pub english: bool,
    pub size: i32,
    pub zoom: i32,
    pub hide: bool,
    pub reduced: bool,
    pub lite: bool,
    pub solid: bool,
    pub theme: usize,
    pub display: String,
    pub gap: i32,
    pub fullscreen: bool,
    pub tips: bool,
    pub top: bool,
    pub previews: bool,
    pub blur: bool,
    pub taskbar: bool,
}
impl Default for Config {
    fn default() -> Self {
        let root = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        Self {
            pins: [
                r"explorer.exe",
                r"System32\notepad.exe",
                r"System32\calc.exe",
            ]
            .map(|s| format!(r"{}\{}", root, s))
            .to_vec(),
            icons: HashMap::new(),
            english: false,
            size: 48,
            zoom: 150,
            hide: false,
            reduced: false,
            lite: false,
            solid: false,
            theme: 0,
            display: String::new(),
            gap: 16,
            fullscreen: true,
            tips: true,
            top: false,
            previews: true,
            blur: true,
            taskbar: false,
        }
    }
}
pub fn appfile(name: &str) -> PathBuf {
    let mut p = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into_os_string()),
    )
    .join("VEXER")
    .join("WinDock");
    if let Ok(exe) = std::env::current_exe() {
        if exe.with_file_name("portable.flag").is_file() {
            p = exe.with_file_name("data");
        }
    }
    if cfg!(test) {
        p = std::env::temp_dir().join(format!("WinDock-tests-{}", std::process::id()));
    }
    if std::env::args().any(|a| a == "--qa") {
        p.push("QA")
    }
    let _ = fs::create_dir_all(&p);
    p.join(name)
}
pub fn supported(p: &str, icons: bool) -> bool {
    let ext = Path::new(p)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if icons {
        matches!(ext.as_str(), "png" | "ico" | "svg")
    } else {
        matches!(ext.as_str(), "lnk" | "exe")
    }
}
fn read(p: &Path) -> Option<Config> {
    if fs::metadata(p).ok()?.len() > 2_000_000 {
        return None;
    }
    let mut c: Config = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
    c.size = c.size.clamp(32, 72);
    c.zoom = c.zoom.clamp(100, 175);
    c.gap = c.gap.clamp(0, 64);
    c.theme %= 3;
    c.pins
        .retain(|p| supported(p, false) && Path::new(p).is_absolute());
    c.pins.truncate(128);
    c.icons
        .retain(|_, p| supported(p, true) && Path::new(p).is_absolute());
    Some(c)
}
impl Config {
    pub fn load() -> Self {
        read(&appfile("settings.json"))
            .or_else(|| read(&appfile("backup.json")))
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        use windows_sys::Win32::Storage::FileSystem::*;
        let path = appfile("settings.json");
        let tmp = appfile("settings.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::File::options().write(true).open(&tmp)?.sync_all()?;
        if read(&path).is_some() {
            fs::copy(&path, appfile("backup.json"))?;
        }
        unsafe {
            if MoveFileExW(
                wide(&tmp.to_string_lossy()).as_ptr(),
                wide(&path.to_string_lossy()).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }
    pub fn lang<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.english {
            en
        } else {
            ru
        }
    }
    pub fn pin(&mut self, path: String, index: usize) {
        if !supported(&path, false) {
            return;
        }
        self.pins
            .retain(|p| p.to_lowercase() != path.to_lowercase());
        if self.pins.len() < 128 {
            self.pins.insert(index.min(self.pins.len()), path)
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Spring {
    pub x: f32,
    v: f32,
}
impl Spring {
    pub fn step(&mut self, target: f32, dt: f32, instant: bool) -> bool {
        let diff = self.x - target;
        let b = self.v + 36. * diff;
        let k = (-36. * dt).exp();
        self.x = target + (diff + b * dt) * k;
        self.v = (self.v - 36. * b * dt) * k;
        if instant || ((self.x - target).abs() < 0.1 && self.v.abs() < 1.) {
            self.x = target;
            self.v = 0.;
            false
        } else {
            true
        }
    }
}
pub fn name(p: &str) -> String {
    Path::new(p)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub h: HWND,
    pub pid: u32,
    pub title: String,
}
#[derive(Clone, Default, PartialEq)]
pub struct Item {
    pub path: String,
    pub wins: Vec<Win>,
}
pub unsafe fn valid(w: &Win) -> bool {
    let mut p = 0;
    GetWindowThreadProcessId(w.h, &mut p);
    p == w.pid && IsWindowVisible(w.h) != 0
}
pub unsafe fn focus(w: &Win) {
    if !valid(w) {
        return;
    }
    if IsIconic(w.h) != 0 {
        ShowWindowAsync(w.h, SW_RESTORE);
    }
    if SetForegroundWindow(w.h) == 0 {
        FlashWindow(w.h, 1);
    }
}
unsafe extern "system" fn collect(h: HWND, arg: LPARAM) -> i32 {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == GetCurrentProcessId() || IsWindowVisible(h) == 0 || h == GetShellWindow() {
        return 1;
    }
    let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if style & WS_EX_TOOLWINDOW != 0
        || (style & WS_EX_APPWINDOW == 0 && !GetWindow(h, GW_OWNER).is_null())
    {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, (&mut cloaked as *mut u32).cast(), 4);
    if cloaked != 0 {
        return 1;
    }
    let mut title = [0; 512];
    let n = GetWindowTextW(h, title.as_mut_ptr(), 512);
    if n == 0 {
        return 1;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return 1;
    }
    let mut buf = [0; 4096];
    let mut len = 4096;
    let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(process);
    if ok == 0 {
        return 1;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let items = &mut *(arg as *mut Vec<Item>);
    let win = Win {
        h,
        pid,
        title: String::from_utf16_lossy(&title[..n as usize]),
    };
    if let Some(item) = items
        .iter_mut()
        .find(|i| i.path.eq_ignore_ascii_case(&path))
    {
        item.wins.push(win)
    } else {
        items.push(Item {
            path,
            wins: vec![win],
        })
    }
    1
}
pub unsafe fn items(cfg: &Config, old: &[Item]) -> Vec<Item> {
    let mut v = vec![Item {
        path: "@grid".into(),
        ..Default::default()
    }];
    for p in &cfg.pins {
        v.push(Item {
            path: shell::shortcut(p),
            wins: vec![],
        })
    }
    EnumWindows(Some(collect), (&mut v as *mut Vec<Item>) as isize);
    for (item, path) in v.iter_mut().skip(1).zip(&cfg.pins) {
        item.path = path.clone();
    }
    v[cfg.pins.len() + 1..].sort_by_key(|i| {
        old.iter()
            .position(|o| o.path == i.path)
            .unwrap_or(usize::MAX)
    });
    v.push(Item {
        path: "@logo".into(),
        ..Default::default()
    });
    v
}
#[derive(Default, Clone)]
pub struct Screen {
    pub name: String,
    pub work: RECT,
    pub full: RECT,
    pub dpi: f32,
    pub main: bool,
}
unsafe extern "system" fn mon(h: HMONITOR, _: HDC, _: *mut RECT, arg: LPARAM) -> i32 {
    let mut m: MONITORINFOEXW = zeroed();
    m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
    if GetMonitorInfoW(h, (&mut m as *mut MONITORINFOEXW).cast()) != 0 {
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (*(arg as *mut Vec<Screen>)).push(Screen {
            name: String::from_utf16_lossy(&m.szDevice)
                .trim_end_matches('\0')
                .into(),
            work: m.monitorInfo.rcWork,
            full: m.monitorInfo.rcMonitor,
            dpi: x as f32 / 96.,
            main: m.monitorInfo.dwFlags & 1 != 0,
        });
    }
    1
}
pub unsafe fn screens() -> Vec<Screen> {
    let mut s: Vec<Screen> = vec![];
    EnumDisplayMonitors(
        null_mut(),
        null(),
        Some(mon),
        (&mut s as *mut Vec<Screen>) as _,
    );
    s.sort_by_key(|m| !m.main);
    s
}
pub unsafe fn covered(s: &Screen) -> bool {
    let h = GetForegroundWindow();
    let mut r = RECT::default();
    let f = s.full;
    if h.is_null() || h == GetShellWindow() || IsIconic(h) != 0 || GetWindowRect(h, &mut r) == 0 {
        return false;
    }
    let mut class = [0; 128];
    let n = GetClassNameW(h, class.as_mut_ptr(), 128);
    !matches!(
        &*String::from_utf16_lossy(&class[..n as usize]),
        "Progman" | "WorkerW" | "Shell_TrayWnd"
    ) && r.left <= f.left
        && r.top <= f.top
        && r.right >= f.right
        && r.bottom >= f.bottom
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decay() {
        let mut s = Spring::default();
        s.step(100., 0.162, false);
        assert!((s.x - 98.).abs() < 0.1);
        for _ in 0..60 {
            s.step(0., 0.016, false);
        }
        assert_eq!(s.x, 0.)
    }
    #[test]
    fn pins() {
        let mut c = Config::default();
        c.pins.clear();
        for p in ["a.exe", "b.lnk", "A.EXE", "bad.bat"] {
            c.pin(p.into(), 99)
        }
        assert_eq!(c.pins, ["b.lnk", "A.EXE"])
    }
    #[test]
    fn backwards() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.size, 48);
        assert_eq!(c.lang("р", "e"), "р");
    }
}
#[test]
fn recover_corrupt_profile() {
    let mut c = Config {
        size: 56,
        english: true,
        ..Config::default()
    };
    c.save().unwrap();
    c.size = 40;
    c.save().unwrap();
    assert_eq!(Config::load().size, 40);
    fs::write(appfile("settings.json"), b"{").unwrap();
    assert_eq!(Config::load().size, 56);
}
