use super::*;
use windows_sys::Win32::System::{Power::*, SystemInformation::*};
const NAV: [(&str, &str); 7] = [
    ("Dock", "Dock"),
    ("Верхняя панель", "Top bar"),
    ("Мониторы", "Displays"),
    ("Оформление", "Appearance"),
    ("Значки", "Icons"),
    ("Производительность", "Performance"),
    ("Общие", "General"),
];
fn alias(n: &str) -> &str {
    match n {
        "@grid" => "view-app-grid",
        "explorer" => "folder",
        "notepad" | "code" => "accessories-text-editor",
        "chrome" | "firefox" | "msedge" => "web-browser",
        "cmd" | "powershell" | "windowsterminal" => "terminal",
        "music" | "spotify" => "gnome-music",
        "telegram" | "discord" => "empathy",
        "photos" => "eog",
        "systemsettings" => "preferences-system",
        _ => n,
    }
}
impl App {
    pub unsafe fn add(&mut self) {
        if let Some(p) = shell::dialog(
            if self.view == 0 {
                self.dock
            } else {
                self.sheet
            },
            false,
        ) {
            self.c.pin(p, 128);
            self.commit()
        }
    }
    pub unsafe fn replace(&mut self, p: &str) {
        if let Some(file) = shell::dialog(
            if self.view == 0 {
                self.dock
            } else {
                self.sheet
            },
            true,
        ) {
            if let Some(path) = shell::import_icon(&file) {
                self.c.icons.insert(p.into(), path);
                self.commit()
            } else {
                self.alert("Не удалось прочитать значок", "Could not read the icon")
            }
        }
    }
    pub unsafe fn import(&mut self) {
        let Some(dir) = shell::folder(self.sheet) else {
            return;
        };
        let mut files = vec![];
        shell::files(&dir, 7, true, &mut files);
        let mut result = HashMap::new();
        let mut report = String::new();
        for a in &self.items {
            let key = name(&a.path).to_lowercase();
            let mut matches: Vec<_> = files
                .iter()
                .filter(|s| name(s).to_lowercase() == key)
                .collect();
            if matches.is_empty() {
                matches = files
                    .iter()
                    .filter(|s| name(s).to_lowercase() == alias(&key))
                    .collect()
            }
            if matches.len() == 1 {
                if let Some(path) = shell::import_icon(matches[0]) {
                    report += &format!("{}  →  {}\n", name(&a.path), name(matches[0]));
                    result.insert(a.path.clone(), path);
                }
            } else if matches.len() > 1 {
                report += &format!("{}  ·  {} ?\n", key, matches.len());
            }
        }
        if result.is_empty() {
            self.alert(
                "Нет однозначных совпадений. Выберите папку с одним вариантом значков.",
                "No unique matches. Select one icon variant folder.",
            );
            return;
        }
        report += &format!(
            "\n{} {} / {}. {}",
            self.tr("Совпадения", "Matches"),
            result.len(),
            files.len(),
            self.tr("Применить?", "Apply?")
        );
        if self.confirm(&report) {
            self.pack_backup = Some(self.c.icons.clone());
            self.c.icons.extend(result);
            self.commit()
        }
    }
    pub unsafe fn confirm(&self, s: &str) -> bool {
        MessageBoxW(
            self.sheet,
            wide(s).as_ptr(),
            wide("WinDock").as_ptr(),
            MB_OKCANCEL | MB_DEFBUTTON2,
        ) == IDOK
    }
    pub unsafe fn show(&mut self, v: i32) {
        self.no_tip();
        self.hidden = false;
        self.sel = 0;
        self.view = v;
        self.query.clear();
        if v == 2 {
            self.apps = shell::apps()
        }
        if v == 3 {
            self.song = std::thread::spawn(|| shell::media(0))
                .join()
                .ok()
                .flatten()
                .unwrap_or_default()
        }
        self.render();
        self.paint_sheet();
        SetForegroundWindow(self.sheet);
        SetFocus(self.sheet);
    }
    pub unsafe fn close(&mut self) {
        self.view = 0;
        ShowWindow(self.sheet, SW_HIDE);
        self.leave();
    }
    pub unsafe fn bar(&self) {
        if !self.c.top || self.full || self.paused {
            ShowWindow(self.top, SW_HIDE);
            return;
        }
        let t = &self.theme;
        let d = self.screen.dpi;
        let r = self.screen.work;
        let w = ((r.right - r.left) as f32 / d) as i32 - 48;
        if w < 440 {
            return;
        }
        let s = Surface::new(w, 44, d);
        s.round(
            0,
            0,
            w,
            44,
            14,
            if self.c.solid || self.c.lite || t.contrast {
                t.panel
            } else {
                t.panel & 0xd6ffffff
            },
        );
        s.tile(14, 8, 28, "@logo", None);
        s.label("WinDock", 52, 0, 108, 44, 15, t.ink, true, 0);
        let mut time = SYSTEMTIME::default();
        GetLocalTime(&mut time);
        let stamp = format!(
            "{:02}.{:02}     {:02}:{:02}",
            time.wDay, time.wMonth, time.wHour, time.wMinute
        );
        s.label(&stamp, w - 156, 0, 140, 44, 15, t.ink, false, 2);
        for (i, symbol) in ["⌕", "☷", "◉"].iter().enumerate() {
            s.label(
                symbol,
                w - 306 + i as i32 * 48,
                0,
                48,
                44,
                24,
                t.ink,
                true,
                1,
            );
        }
        if w > 720 {
            let mut status = SYSTEM_POWER_STATUS::default();
            GetSystemPowerStatus(&mut status);
            let mut state = 0;
            let connected =
                windows_sys::Win32::Networking::WinInet::InternetGetConnectedState(&mut state, 0)
                    != 0;
            let net = if connected {
                self.tr("В сети", "Online")
            } else {
                self.tr("Нет сети", "Offline")
            };
            let power = if status.BatteryLifePercent <= 100 {
                format!("   {} %", status.BatteryLifePercent)
            } else {
                String::new()
            };
            s.label(
                &format!("{net}{power}"),
                w - 528,
                0,
                208,
                44,
                14,
                t.muted,
                false,
                2,
            );
        }
        s.show(self.top, r.left + px(24, d), r.top + px(16, d));
    }
    pub unsafe fn bar_click(&mut self, x: i32) {
        let r = self.screen.work;
        let w = ((r.right - r.left) as f32 / self.screen.dpi) as i32 - 48;
        if x < 160 {
            self.show(1)
        } else if x >= w - 210 {
            self.close();
            shell::notifications()
        } else if x >= w - 258 {
            self.show(3)
        } else if x >= w - 306 {
            self.show(2)
        } else if x >= w - 528 {
            shell::open("ms-settings:network-status");
        }
    }
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let c = &self.c;
        let l = |r: &'static str, e: &'static str| self.tr(r, e);
        let check = |v: bool| if v { "+" } else { "-" }.to_owned();
        let lang = if c.english {
            "English"
        } else {
            "Русский"
        }
        .to_owned();
        let action = "›".to_string();
        match self.page {
            0 => vec![
                (l("Размер значков", "Icon size"), format!("{} DIP", c.size)),
                (l("Увеличение", "Magnification"), check(c.zoom > 100)),
                (
                    l("Масштаб при наведении", "Hover scale"),
                    format!("{} %", c.zoom),
                ),
                (
                    l("Скрывать автоматически", "Automatically hide Dock"),
                    check(c.hide),
                ),
                (
                    l("Показывать превью окон", "Window previews"),
                    check(c.previews),
                ),
                (l("Добавить приложение", "Pin application"), action),
            ],
            1 => vec![
                (l("Показывать верхнюю панель", "Show top bar"), check(c.top)),
                (l("Центр управления", "Control Center"), action.clone()),
                (
                    l("Центр уведомлений Windows", "Windows notifications"),
                    action.clone(),
                ),
                (l("Дата и время", "Date and time"), action.clone()),
                (l("Сеть и Интернет", "Network and Internet"), action.clone()),
                (l("Батарея и питание", "Battery and power"), action),
            ],
            2 => vec![
                (
                    l("Экран Dock", "Dock display"),
                    if c.display.is_empty() {
                        l("Основной", "Primary").into()
                    } else {
                        c.display.clone()
                    },
                ),
                (
                    l("Отступ от края", "Edge spacing"),
                    format!("{} DIP", c.gap),
                ),
                (
                    l("Скрывать в играх", "Hide in fullscreen"),
                    check(c.fullscreen),
                ),
                (
                    l("Параметры экрана Windows", "Windows display settings"),
                    action,
                ),
            ],
            3 => vec![
                (
                    l("Тема", "Theme"),
                    [
                        l("Системная", "System"),
                        l("Светлая", "Light"),
                        l("Тёмная", "Dark"),
                    ][c.theme]
                        .into(),
                ),
                (
                    l("Уменьшить прозрачность", "Reduce transparency"),
                    check(c.solid),
                ),
                (l("Уменьшить движение", "Reduce motion"), check(c.reduced)),
                (l("Язык", "Language"), lang),
            ],
            4 => vec![
                (l("Назначить вручную", "Assign manually"), action.clone()),
                (l("Импорт набора", "Import icon pack"), action.clone()),
                (
                    l("Сбросить замены", "Reset overrides"),
                    format!("{}  ›", c.icons.len()),
                ),
            ]
            .into_iter()
            .chain(self.pack_backup.as_ref().map(|_| {
                (
                    l("Отменить последнее изменение", "Undo last change"),
                    action,
                )
            }))
            .collect(),
            5 => vec![
                (l("Облегчённый режим", "Lightweight mode"), check(c.lite)),
                (l("Размытие под Dock", "Dock backdrop blur"), check(c.blur)),
                (
                    l("Увеличение значков", "Magnification"),
                    check(c.zoom > 100),
                ),
                (l("Живые миниатюры", "Live thumbnails"), check(c.previews)),
                (l("Подсказки", "Tooltips"), check(c.tips)),
            ],
            _ => vec![
                (
                    l("Запускать вместе с Windows", "Start with Windows"),
                    check(self.startup),
                ),
                (l("Язык интерфейса", "Language"), lang),
                (
                    l(
                        "Автоскрытие панели задач Windows",
                        "Auto-hide Windows taskbar",
                    ),
                    check(c.taskbar),
                ),
                (
                    l("Поиск приложений и окон", "Search apps and windows"),
                    "Alt + /".into(),
                ),
                (
                    l("Восстановить настройки", "Restore defaults"),
                    action.clone(),
                ),
                (l("Выйти из WinDock", "Quit WinDock"), action),
            ],
        }
    }
    pub unsafe fn paint_sheet(&mut self) {
        let r = self.screen.work;
        let t = &self.theme;
        let (w, h) = match self.view {
            1 => (968, 632),
            2 => (680, 514),
            3 => (440, 414),
            _ => return,
        };
        let d = self
            .screen
            .dpi
            .min((r.right - r.left - 16) as f32 / w as f32)
            .min((r.bottom - r.top - 16) as f32 / h as f32)
            .max(0.5);
        self.scale = d;
        let s = Surface::new(w, h, d);
        s.round(0, 0, w, h, 22, t.line);
        s.round(1, 1, w - 2, h - 2, 21, t.canvas);
        s.round(w - 50, 16, 34, 34, 17, t.soft);
        s.label("×", w - 50, 14, 34, 34, 22, t.ink, false, 1);
        if self.view == 1 {
            s.round(1, 1, 267, 630, 21, t.soft);
            s.round(230, 1, 38, 630, 0, t.soft);
            s.tile(24, 24, 44, "@logo", None);
            s.label("WinDock", 80, 24, 170, 44, 18, t.ink, true, 0);
            for (i, (ru, en)) in NAV.iter().enumerate() {
                let y = 106 + i as i32 * 52;
                let on = i == self.page;
                if on {
                    s.round(14, y, 240, 44, 11, t.selected)
                }
                let color = if on { t.link } else { t.ink };
                s.label(
                    ["▤", "▔", "▣", "☼", "▦", "ϟ", "☷"][i],
                    24,
                    y,
                    28,
                    44,
                    19,
                    color,
                    false,
                    1,
                );
                s.label(self.tr(ru, en), 60, y, 192, 44, 15, color, on, 0);
            }
            s.label(
                "VEXER     /     0.1.0-beta.1",
                24,
                568,
                224,
                46,
                13,
                t.muted,
                true,
                0,
            );
            let (ru, en) = NAV[self.page];
            s.label(self.tr(ru, en), 302, 22, 604, 56, 32, t.ink, true, 0);
            s.round(304, 94, 628, 118, 16, t.selected);
            if self.page == 0 || self.page == 4 {
                let n = self.items.len().min(7) as i32;
                let start = 618 - n * 31;
                s.round(start - 10, 120, n * 62 + 20, 70, 19, t.panel);
                for (i, a) in self.items.iter().take(7).enumerate() {
                    let size = if i == 2 && self.c.zoom > 100 && !self.still {
                        56
                    } else {
                        44
                    };
                    s.tile(
                        start + i as i32 * 62 + (62 - size) / 2,
                        176 - size,
                        size,
                        &a.path,
                        self.cache.get(&a.path),
                    );
                }
            } else {
                let info = [
                    ("", ""),
                    ("Быстрый доступ", "Quick access"),
                    ("Рабочая область", "Work area"),
                    ("Цвета и движение", "Color and motion"),
                    ("", ""),
                    ("Графические эффекты", "Graphics effects"),
                    ("Запуск и управление", "Startup and shortcuts"),
                ][self.page];
                s.tile(330, 128, 50, "@logo", None);
                s.label(
                    self.tr(info.0, info.1),
                    402,
                    116,
                    500,
                    34,
                    18,
                    t.ink,
                    true,
                    0,
                );
                let note = if self.page == 2 {
                    format!("{}   ·   {} %", self.screen.name, px(100, self.screen.dpi))
                } else if self.page == 5 {
                    self.tr(
                        "Облегчённый режим отключает эффекты.",
                        "Lightweight mode turns effects off.",
                    )
                    .into()
                } else {
                    self.tr(
                        "Изменения сохраняются автоматически.",
                        "Changes are saved automatically.",
                    )
                    .into()
                };
                s.label(&note, 402, 151, 500, 30, 15, t.muted, false, 0);
            }
            let rows = self.rows();
            s.round(304, 232, 628, 61 * rows.len() as i32, 16, t.panel);
            for (i, (label, value)) in rows.iter().enumerate() {
                let y = 232 + i as i32 * 61;
                if i > 0 {
                    s.round(322, y, 592, 1, 0, t.line)
                }
                if self.active && i == self.sel {
                    s.round(308, y + 3, 620, 55, 12, t.selected);
                    s.round(308, y + 13, 4, 35, 2, t.link)
                }
                s.label(label, 324, y, 405, 61, 15, t.ink, false, 0);
                if value == "+" || value == "-" {
                    let on = value == "+";
                    s.round(
                        868,
                        y + 18,
                        44,
                        25,
                        13,
                        if on { t.action } else { 0xff788599 },
                    );
                    s.round(if on { 889 } else { 870 }, y + 20, 21, 21, 11, 0xffffffff);
                } else {
                    s.label(value, 718, y, 194, 61, 16, t.link, true, 2)
                }
            }
        } else if self.view == 2 {
            s.round(22, 18, 586, 52, 14, t.panel);
            s.label(
                if self.query.is_empty() {
                    self.tr("Поиск приложений и окон", "Search apps and windows")
                } else {
                    &self.query
                },
                38,
                18,
                550,
                52,
                20,
                t.ink,
                false,
                0,
            );
            let q = self.query.to_lowercase();
            self.results.clear();
            for a in &self.items {
                for v in &a.wins {
                    if v.title.to_lowercase().contains(&q) {
                        self.results.push((a.path.clone(), Some(v.clone())))
                    }
                }
            }
            for p in self.c.pins.iter().chain(&self.apps) {
                if name(p).to_lowercase().contains(&q) {
                    self.results.push((p.clone(), None))
                }
            }
            self.sel = self.sel.min(self.results.len().saturating_sub(1));
            if self.results.is_empty() {
                s.label(
                    self.tr("Ничего не найдено", "No results"),
                    28,
                    160,
                    624,
                    100,
                    24,
                    t.muted,
                    true,
                    1,
                )
            }
            for (i, (p, win)) in self
                .results
                .iter()
                .enumerate()
                .skip(self.sel / 8 * 8)
                .take(8)
            {
                let y = 82 + (i % 8) as i32 * 52;
                if i == self.sel {
                    s.round(20, y, 640, 50, 12, t.selected)
                }
                let label = win
                    .as_ref()
                    .map(|v| v.title.clone())
                    .unwrap_or_else(|| name(p));
                s.label(&label, 38, y, 468, 50, 16, t.ink, i == self.sel, 0);
                s.label(
                    if win.is_some() {
                        self.tr("Окно", "Window")
                    } else {
                        self.tr("Приложение", "App")
                    },
                    510,
                    y,
                    130,
                    50,
                    13,
                    t.muted,
                    false,
                    2,
                );
            }
        } else {
            s.label(
                self.tr("Управление", "Control Center"),
                24,
                14,
                342,
                42,
                24,
                t.ink,
                true,
                0,
            );
            s.round(20, 72, 400, 128, 16, t.panel);
            s.label(
                if self.song.is_empty() {
                    self.tr("Нет активного проигрывателя", "No active media session")
                } else {
                    &self.song
                },
                36,
                84,
                368,
                38,
                16,
                t.ink,
                true,
                1,
            );
            for (j, text) in ["|◀", "▶ Ⅱ", "▶|"].iter().enumerate() {
                let x = 76 + j as i32 * 100;
                s.round(x, 134, 88, 44, 12, t.soft);
                s.label(text, x, 134, 88, 44, 18, t.link, true, 1)
            }
            for (j, (ru, en)) in [
                ("Сеть", "Network"),
                ("Bluetooth", "Bluetooth"),
                ("Звук", "Sound"),
                ("Дисплей", "Display"),
                ("Уведомления", "Notifications"),
                ("Настройки", "Settings"),
            ]
            .iter()
            .enumerate()
            {
                let x = 20 + (j % 2) as i32 * 204;
                let y = 214 + (j / 2) as i32 * 60;
                s.round(x, y, 196, 52, 14, t.panel);
                s.label(self.tr(ru, en), x, y, 196, 52, 15, t.link, true, 1)
            }
        }
        let x = if self.view == 3 {
            r.right - px(w + 24, d)
        } else {
            (r.left + r.right - px(w, d)) / 2
        };
        let y = if self.view == 3 {
            r.top + px(72, d)
        } else {
            (r.top + r.bottom - px(h, d)) / 2
        };
        s.show(self.sheet, x, y)
    }
}
