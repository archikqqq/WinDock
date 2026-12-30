use super::*;
pub struct App {
    pub dock: HWND,
    pub sheet: HWND,
    pub top: HWND,
    pub glass: HWND,
    pub tip: HWND,
    pub thumb: HWND,
    pub c: Config,
    pub theme: Theme,
    pub screen: Screen,
    pub items: Vec<Item>,
    pub cache: HashMap<String, Icon>,
    pub springs: Vec<Spring>,
    pub hot: Option<usize>,
    pub down: Option<(usize, i32)>,
    pub drag: bool,
    pub key: bool,
    pub paused: bool,
    pub full: bool,
    pub foreground: HWND,
    pub hidden: bool,
    pub last: Instant,
    pub pos: POINT,
    pub width: i32,
    pub page: usize,
    pub sel: usize,
    pub query: String,
    pub apps: Vec<String>,
    pub results: Vec<(String, Option<Win>)>,
    pub song: String,
    pub thumbnail: isize,
    pub still: bool,
    pub active: bool,
    pub view: i32,
    pub scale: f32,
    pub startup: bool,
    pub hide_level: f32,
    pub preview_item: Option<usize>,
    pub pack_backup: Option<HashMap<String, String>>,
}
pub fn px(i: i32, d: f32) -> i32 {
    (i as f32 * d).round() as i32
}
impl App {
    pub fn tr<'a>(&self, r: &'a str, e: &'a str) -> &'a str {
        self.c.lang(r, e)
    }
    pub unsafe fn alert(&self, r: &str, e: &str) {
        MessageBoxW(
            if self.view == 0 {
                self.dock
            } else {
                self.sheet
            },
            wide(self.tr(r, e)).as_ptr(),
            wide("WinDock").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
    pub unsafe fn commit(&mut self) {
        if self.c.save().is_err() {
            self.alert(
                "Не удалось сохранить настройки",
                "Could not save preferences",
            )
        }
        self.cache.clear();
        self.update(true);
    }
    pub unsafe fn update(&mut self, force: bool) {
        if force {
            let all = screens();
            let Some(mon) = all
                .iter()
                .find(|m| m.name == self.c.display)
                .or_else(|| all.first())
            else {
                return;
            };
            self.screen = mon.clone();
            self.theme = Theme::get(&self.c);
            let mut enabled = 1i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            );
            self.still = self.c.lite || self.c.reduced || enabled == 0 || self.theme.contrast;
            self.hidden = false;
            self.hide_level = 0.;
            if self.c.top {
                SetTimer(self.dock, CLOCK, 15000, None);
            } else {
                KillTimer(self.dock, CLOCK);
            }
        }
        let full = self.c.fullscreen && covered(&self.screen);
        let next = items(&self.c, &self.items);
        let fg = GetForegroundWindow();
        if !force && fg == self.foreground && self.full == full && next == self.items {
            return;
        }
        self.foreground = fg;
        self.full = full;
        self.no_tip();
        if next
            .iter()
            .map(|i| &i.path)
            .ne(self.items.iter().map(|i| &i.path))
        {
            self.down = None;
            self.drag = false;
            self.hot = None;
            self.springs.clear();
            if GetCapture() == self.dock {
                ReleaseCapture();
            }
        }
        self.items = next;
        self.cache
            .retain(|p, _| self.items.iter().any(|i| i.path == *p));
        for i in &self.items {
            if !i.path.starts_with('@') || self.c.icons.contains_key(&i.path) {
                self.cache
                    .entry(i.path.clone())
                    .or_insert_with(|| Icon::load(&i.path, self.c.icons.get(&i.path)));
            }
        }
        self.render();
        self.bar();
        if self.view != 0 {
            self.paint_sheet()
        }
        if force && self.c.hide {
            SetTimer(self.dock, LEAVE, 1600, None);
        }
    }
    pub fn pitch(&self) -> i32 {
        self.c.size + 16
    }
    pub fn capacity(&self) -> usize {
        let r = self.screen.work;
        let max = ((r.right - r.left) as f32 / self.screen.dpi) as i32 - 96;
        ((max - 24) / self.pitch()).max(3) as usize
    }
    pub fn count(&self) -> usize {
        self.items.len().min(self.capacity())
    }
    pub fn index(&self, x: i32) -> usize {
        ((x - (self.width - self.pitch() * self.count() as i32) / 2) / self.pitch())
            .clamp(0, self.count() as i32 - 1) as usize
    }
    pub unsafe fn render(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.032);
        self.last = now;
        if self.full || self.paused {
            ShowWindow(self.dock, SW_HIDE);
            ShowWindow(self.glass, SW_HIDE);
            return;
        }
        let c = &self.c;
        let d = self.screen.dpi;
        let work = self.screen.work;
        let n = self.count();
        if n == 0 {
            return;
        }
        let pitch = self.pitch();
        let size = c.size;
        let base = n as i32 * pitch + 24;
        self.width = base + 88;
        let h = size + 96;
        let w = self.width;
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        self.pos.x = (work.left + work.right - px(w, d)) / 2;
        let cursor = (pt.x - self.pos.x) as f32 / d;
        let target = if self.hidden { 1. } else { 0. };
        let step = if self.still { 1. } else { dt / 0.22 };
        self.hide_level += (target - self.hide_level).clamp(-step, step);
        let level = (1. - (self.hide_level * std::f32::consts::PI).cos()) / 2.;
        let bottom = h - 24;
        self.pos.y =
            work.bottom - px(h + c.gap, d) + px(((h + c.gap - 58) as f32 * level) as i32, d);
        let mut moving = (self.hide_level - target).abs() > 0.001;
        let mut widths = Vec::new();
        self.springs.resize(n, Spring::default());
        for i in 0..n {
            let center = (w - pitch * n as i32) / 2 + pitch * i as i32 + pitch / 2;
            let z = if self.key {
                if self.hot == Some(i) {
                    0.
                } else {
                    9.
                }
            } else {
                (cursor - center as f32) / (0.85 * pitch as f32)
            };
            let amp = if self.hot.is_some() && !self.still && !self.drag {
                (c.zoom - 100) as f32 / 100. * (-z * z).exp()
            } else {
                0.
            };
            let goal = size as f32
                * (amp
                    - if self.down.map(|p| p.0) == Some(i) {
                        0.04
                    } else {
                        0.
                    });
            moving |= self.springs[i].step(goal, dt, self.still);
            widths.push(size + self.springs[i].x.round() as i32)
        }
        let total = widths.iter().sum::<i32>() + 16 * n as i32 + 24;
        let left = (w - total) / 2;
        let surface = Surface::new(w, h, d);
        let th = &self.theme;
        let translucent = !c.lite && !c.solid && !th.contrast;
        let panel = if translucent {
            th.panel & 0xd6ffffff
        } else {
            th.panel
        };
        let y = 56;
        let hh = size + 40;
        if translucent && c.blur && !self.hidden && self.hide_level == 0. {
            let b = 3i32;
            let dark = (th.panel == 0xff262c36) as i32;
            DwmSetWindowAttribute(self.glass, 20, (&dark as *const i32).cast(), 4);
            let margins = [-1i32; 4];
            extend(self.glass, margins.as_ptr());
            if DwmSetWindowAttribute(self.glass, 38, (&b as *const i32).cast(), 4) >= 0 {
                let (gw, gh) = (px(total, d), px(hh, d));
                let rr = px(48, d);
                let region = CreateRoundRectRgn(0, 0, gw + 1, gh + 1, rr, rr);
                if SetWindowRgn(self.glass, region, 0) == 0 {
                    DeleteObject(region);
                }
                SetWindowPos(
                    self.glass,
                    self.dock,
                    self.pos.x + px(left, d),
                    self.pos.y + px(y, d),
                    gw,
                    gh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        } else {
            ShowWindow(self.glass, SW_HIDE);
        }
        surface.round(left, y, total, hh, 24, panel);
        let mut x = left + 16;
        let mut dragged = None;
        for (i, s) in widths.into_iter().enumerate() {
            let item = &self.items[i];
            let p = &item.path;
            if i == 1 {
                surface.round(x - 12, y + 18, 1, hh - 36, 0, th.line);
                x += 8;
            }
            let overflow = i + 1 == n && self.items.len() > n;
            if self.hot == Some(i) && (self.key || self.still) {
                surface.round(x - 4, bottom - s - 4, s + 8, s + 8, 12, th.selected);
                if self.key {
                    surface.round(x, bottom + 1, s, 3, 1, th.link)
                }
            }
            if overflow {
                surface.label("•••", x, bottom - s, s, s, 20, th.ink, true, 1)
            } else if self.drag && self.down.is_some_and(|p| p.0 == i) {
                dragged = Some((p, s));
            } else {
                surface.tile(x, bottom - s, s, p, self.cache.get(p));
            }
            if !item.wins.is_empty() && !overflow {
                let dot = if item.wins.iter().any(|v| v.h == GetForegroundWindow()) {
                    18
                } else {
                    6
                };
                surface.round(x + (s - dot) / 2, bottom + 9, dot, 5, 3, th.link)
            }
            x += s + 16;
        }
        if let Some((p, s)) = dragged {
            surface.tile(
                (cursor as i32 - s / 2).clamp(0, w - s),
                bottom - s - 8,
                s,
                p,
                self.cache.get(p),
            )
        }
        if self.hide_level == 1. {
            let edge = Surface::new(base, 3, d);
            edge.round(0, 0, base, 3, 1, 0x44329cff);
            edge.show(
                self.dock,
                (work.left + work.right - px(base, d)) / 2,
                work.bottom - px(3, d),
            );
        } else {
            surface.show(self.dock, self.pos.x, self.pos.y);
        }
        if moving {
            SetTimer(self.dock, FRAME, 15, None);
        }
    }
    pub unsafe fn hover(&mut self, x: i32, _y: i32) {
        KillTimer(self.dock, LEAVE);
        KillTimer(self.dock, 8);
        self.key = false;
        let i = self.index(x);
        if self.hot != Some(i) {
            self.no_tip();
            SetTimer(self.dock, PREVIEW, 350, None);
        }
        self.hot = Some(i);
        self.hidden = false;
        if let Some((j, s)) = self.down {
            if j > 0 && j <= self.c.pins.len() && (s - x).abs() > 5 {
                self.drag = true;
                self.no_tip()
            }
        }
        self.render()
    }
    pub unsafe fn leave(&mut self) {
        if self.down.is_some() || self.key {
            return;
        }
        self.hot = None;
        KillTimer(self.dock, PREVIEW);
        SetTimer(self.dock, 8, 180, None);
        SetTimer(self.dock, LEAVE, 500, None);
        self.render()
    }
    pub unsafe fn no_tip(&mut self) {
        self.preview_item = None;
        if self.thumbnail != 0 {
            DwmUnregisterThumbnail(self.thumbnail);
            self.thumbnail = 0;
        }
        ShowWindow(self.thumb, SW_HIDE);
        ShowWindow(self.tip, SW_HIDE);
    }
    pub unsafe fn preview(&mut self) {
        if self.drag || self.full || self.paused || self.view != 0 {
            return;
        }
        let Some(i) = self.hot else { return };
        let Some(a) = self.items.get(i) else { return };
        self.preview_item = Some(i);
        let label = match &*a.path {
            "@grid" => self.tr("Поиск", "Search").into(),
            "@logo" => "WinDock".to_string(),
            _ => {
                if a.wins.len() == 1 {
                    a.wins[0].title.clone()
                } else {
                    name(&a.path)
                }
            }
        };
        let d = self.screen.dpi;
        let r = self.screen.work;
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let x = pt.x.clamp(
            r.left + px(158, d),
            r.right.max(r.left + px(316, d)) - px(158, d),
        );
        let mut y = self.pos.y + px(18, d);
        if self.c.previews && !self.c.lite {
            if let Some(win) = a.wins.first().filter(|v| valid(v)) {
                if DwmRegisterThumbnail(self.thumb, win.h, &mut self.thumbnail) == 0 {
                    let mut sz = SIZE::default();
                    DwmQueryThumbnailSourceSize(self.thumbnail, &mut sz);
                    let scale = (px(280, d) as f32 / sz.cx.max(1) as f32)
                        .min(px(160, d) as f32 / sz.cy.max(1) as f32);
                    let (w, h) = (px(sz.cx, scale).max(1), px(sz.cy, scale).max(1));
                    y -= h;
                    let params = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                        rcDestination: RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        },
                        opacity: 255,
                        fVisible: 1,
                        ..Default::default()
                    };
                    SetWindowPos(
                        self.thumb,
                        HWND_TOPMOST,
                        x - w / 2,
                        y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    DwmUpdateThumbnailProperties(self.thumbnail, &params);
                }
            }
        }
        if self.c.tips {
            let w = (label.chars().count() as i32 * 8 + 32).clamp(86, 310);
            let s = Surface::new(w, 36, d);
            s.round(0, 0, w, 36, 12, self.theme.panel);
            s.label(&label, 8, 0, w - 16, 36, 14, self.theme.ink, false, 1);
            s.show(self.tip, x - px(w, d) / 2, y - px(38, d));
        }
    }
    pub unsafe fn activate(&mut self, i: usize) {
        self.no_tip();
        if i == 0 {
            self.show(2);
            return;
        }
        if i + 1 == self.count() && self.items.len() > self.count() {
            let id = shell::popup(
                self.dock,
                self.items
                    .iter()
                    .enumerate()
                    .skip(i)
                    .map(|(j, a)| (j + 1, name(&a.path)))
                    .collect(),
            );
            if id > 0 {
                self.launch(id - 1)
            }
            return;
        }
        self.launch(i)
    }
    unsafe fn launch(&mut self, i: usize) {
        if let Some(a) = self.items.get(i) {
            if a.path == "@logo" {
                self.show(1)
            } else if a.wins.is_empty() {
                if !shell::open(&a.path) {
                    self.alert(
                        "Не удалось открыть приложение",
                        "Unable to start application",
                    )
                }
            } else if a.wins.len() == 1 {
                focus(&a.wins[0])
            } else {
                let choice = shell::popup(
                    self.dock,
                    a.wins
                        .iter()
                        .enumerate()
                        .map(|(i, w)| (i + 1, w.title.clone()))
                        .collect(),
                );
                if choice != 0 {
                    focus(&a.wins[choice - 1])
                }
            }
        }
    }
    pub unsafe fn menu(&mut self, idx: Option<usize>) {
        self.no_tip();
        KillTimer(self.dock, PREVIEW);
        let tr = |r, e| self.tr(r, e).to_string();
        let mut rows = vec![];
        let item = idx
            .and_then(|i| self.items.get(i))
            .filter(|i| !i.path.starts_with('@'))
            .cloned();
        if let Some(a) = &item {
            rows.push((10, tr("Новое окно", "New window")));
            for (j, v) in a.wins.iter().enumerate() {
                rows.push((100 + j, v.title.clone()))
            }
            rows.push((0, String::new()));
            rows.push((
                11,
                if self.c.pins.contains(&a.path) {
                    tr("Открепить от Dock", "Unpin from Dock")
                } else {
                    tr("Закрепить в Dock", "Pin to Dock")
                },
            ));
            rows.push((12, tr("Изменить значок…", "Change icon…")));
            if self.c.icons.contains_key(&a.path) {
                rows.push((13, tr("Системный значок", "Restore icon")))
            }
            if !a.wins.is_empty() {
                rows.push((14, tr("Закрыть окно", "Close window")))
            }
            rows.push((0, String::new()));
        }
        rows.extend([
            (1, tr("Настройки", "Settings")),
            (2, tr("Добавить приложение…", "Add app…")),
            (
                3,
                if self.paused {
                    tr("Показать Dock", "Show Dock")
                } else {
                    tr("Приостановить", "Pause")
                },
            ),
            (4, tr("Управление", "Control Center")),
            (5, tr("Поиск", "Search")),
            (0, String::new()),
            (6, tr("Выйти из WinDock", "Quit WinDock")),
        ]);
        let cmd = shell::popup(self.dock, rows);
        match cmd {
            1 => self.show(1),
            2 => self.add(),
            3 => {
                self.paused = !self.paused;
                self.update(true)
            }
            4 => self.show(3),
            5 => self.show(2),
            6 => {
                PostMessageW(self.dock, WM_CLOSE, 0, 0);
            }
            _ => {
                if let Some(a) = item {
                    match cmd {
                        10 => {
                            shell::open(&a.path);
                        }
                        11 => {
                            if self.c.pins.contains(&a.path) {
                                self.c.pins.retain(|p| p != &a.path)
                            } else {
                                self.c.pin(a.path, 128)
                            }
                            self.commit()
                        }
                        12 => self.replace(&a.path),
                        13 => {
                            self.c.icons.remove(&a.path);
                            self.commit()
                        }
                        14 => {
                            if let Some(v) = a.wins.first().filter(|v| valid(v)) {
                                PostMessageW(v.h, WM_CLOSE, 0, 0);
                            }
                        }
                        100.. => {
                            if let Some(win) = a.wins.get(cmd - 100) {
                                focus(win)
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        self.leave();
    }
}
#[link(name = "dwmapi")]
extern "system" {
    #[link_name = "DwmExtendFrameIntoClientArea"]
    fn extend(h: HWND, m: *const i32) -> i32;
}
