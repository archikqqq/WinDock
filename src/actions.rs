use super::*;
impl App {
    pub unsafe fn click(&mut self, x: i32, y: i32) {
        let w = match self.view {
            1 => 968,
            2 => 680,
            _ => 440,
        };
        if x >= w - 58 && y <= 58 {
            self.close();
            return;
        }
        self.active = false;
        match self.view {
            1 => {
                if x < 268 && (106..470).contains(&y) {
                    self.page = ((y - 106) / 52) as usize;
                    self.sel = 0;
                    self.paint_sheet()
                } else if (304..932).contains(&x) && y >= 232 {
                    let row = ((y - 232) / 61) as usize;
                    if row < self.rows().len() {
                        self.setting(row)
                    }
                }
            }
            2 => {
                if y >= 82 && y < 498 {
                    self.select_result(self.sel / 8 * 8 + ((y - 82) / 52) as usize)
                }
            }
            3 => {
                if (134..178).contains(&y) && (76..364).contains(&x) {
                    let cmd = ((x - 76) / 100 + 1) as usize;
                    let done = std::thread::spawn(move || shell::media(cmd))
                        .join()
                        .ok()
                        .flatten();
                    if done.is_none() {
                        self.alert(
                            "Проигрыватель не поддерживает эту команду",
                            "Media command unavailable",
                        )
                    }
                    self.show(3)
                } else if (214..394).contains(&y) {
                    let i = (y - 214) / 60 * 2 + (x >= 224) as i32;
                    self.close();
                    match i {
                        4 => shell::notifications(),
                        5 => self.show(1),
                        _ => {
                            shell::open(
                                [
                                    "ms-settings:network-status",
                                    "ms-settings:bluetooth",
                                    "ms-settings:sound",
                                    "ms-settings:display",
                                ][i as usize],
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
    unsafe fn select_result(&mut self, i: usize) {
        if let Some((p, w)) = self.results.get(i).cloned() {
            self.close();
            if let Some(win) = w {
                focus(&win)
            } else if !shell::open(&p) {
                self.alert(
                    "Не удалось открыть приложение",
                    "Unable to launch application",
                )
            }
        }
    }
    unsafe fn setting(&mut self, i: usize) {
        match (self.page, i) {
            (0, 0) => {
                self.c.size = match self.c.size {
                    32 => 40,
                    40 => 48,
                    48 => 56,
                    56 => 64,
                    _ => 32,
                }
            }
            (0, 1) | (5, 2) => self.c.zoom = if self.c.zoom > 100 { 100 } else { 150 },
            (0, 2) => {
                self.c.zoom = match self.c.zoom {
                    100 => 125,
                    125 => 150,
                    150 => 175,
                    _ => 100,
                }
            }
            (0, 3) => self.c.hide = !self.c.hide,
            (0, 4) | (5, 3) => self.c.previews = !self.c.previews,
            (0, 5) => return self.add(),
            (1, 0) => self.c.top = !self.c.top,
            (1, 1) => return self.show(3),
            (1, 2) => {
                self.close();
                shell::notifications();
                return;
            }
            (1, 3..=5) => {
                shell::open(
                    [
                        "ms-settings:dateandtime",
                        "ms-settings:network-status",
                        "ms-settings:batterysaver",
                    ][i - 3],
                );
                return;
            }
            (2, 0) => {
                let displays = screens();
                let mut opts = vec![(1, self.tr("Основной", "Primary").to_string())];
                for (i, s) in displays.iter().enumerate() {
                    opts.push((i + 2, format!("{} · {}%", s.name, px(100, s.dpi))))
                }
                let a = shell::popup(self.sheet, opts);
                if a == 0 {
                    return;
                }
                self.c.display = if a == 1 {
                    String::new()
                } else {
                    displays[a - 2].name.clone()
                };
            }
            (2, 1) => self.c.gap = (self.c.gap + 8) % 40,
            (2, 2) => self.c.fullscreen = !self.c.fullscreen,
            (2, 3) => {
                shell::open("ms-settings:display");
                return;
            }
            (3, 0) => self.c.theme = (self.c.theme + 1) % 3,
            (3, 1) => self.c.solid = !self.c.solid,
            (3, 2) => self.c.reduced = !self.c.reduced,
            (3, 3) | (6, 1) => self.c.english = !self.c.english,
            (4, 0) => {
                let opt = shell::popup(
                    self.sheet,
                    self.items
                        .iter()
                        .enumerate()
                        .map(|(i, a)| (i + 1, name(&a.path)))
                        .collect(),
                );
                if opt != 0 {
                    self.replace(&self.items[opt - 1].path.clone())
                }
                return;
            }
            (4, 1) => return self.import(),
            (4, 2) => {
                self.pack_backup = Some(std::mem::take(&mut self.c.icons));
            }
            (4, 3) => {
                if let Some(b) = self.pack_backup.take() {
                    self.c.icons = b;
                    self.sel = 0
                }
            }
            (5, 0) => self.c.lite = !self.c.lite,
            (5, 1) => self.c.blur = !self.c.blur,
            (5, 4) => self.c.tips = !self.c.tips,
            (6, 0) => {
                let old = self.startup;
                self.startup = shell::startup(Some(!old));
                if old == self.startup {
                    self.alert(
                        "Не удалось изменить автозапуск",
                        "Cannot change startup setting",
                    )
                }
            }
            (6, 2) => {
                if self.c.taskbar {
                    shell::restore();
                    self.c.taskbar = false
                } else if self.confirm(self.tr(
                    "Включить автоскрытие панели задач Windows до выхода из WinDock?",
                    "Auto-hide the Windows taskbar until you quit WinDock?",
                )) {
                    self.c.taskbar = shell::hide_taskbar();
                    if !self.c.taskbar {
                        self.alert(
                            "Автоскрытие уже включено или недоступно",
                            "Auto-hide already enabled or unavailable",
                        )
                    }
                }
            }
            (6, 3) => return self.show(2),
            (6, 4) => {
                if self.confirm(self.tr(
                    "Сбросить настройки? Закрепления сохранятся.",
                    "Reset preferences and keep pins?",
                )) {
                    shell::restore();
                    self.c = Config {
                        pins: self.c.pins.clone(),
                        ..Config::default()
                    };
                    self.startup = shell::startup(Some(false));
                }
            }
            (6, 5) => {
                PostMessageW(self.dock, WM_CLOSE, 0, 0);
                return;
            }
            _ => return,
        }
        self.commit();
    }
    pub unsafe fn keyboard(&mut self, key: u16, sheet: bool) -> bool {
        if key == VK_ESCAPE {
            if sheet {
                self.close()
            } else {
                self.key = false;
                self.leave()
            }
            return true;
        }
        if sheet {
            match self.view {
                1 => {
                    match key {
                        VK_LEFT => self.active = false,
                        VK_RIGHT => self.active = true,
                        VK_TAB => self.active = !self.active,
                        VK_UP | VK_DOWN | VK_HOME | VK_END => {
                            let count = if self.active { self.rows().len() } else { 7 };
                            let j = if self.active {
                                &mut self.sel
                            } else {
                                &mut self.page
                            };
                            *j = match key {
                                VK_HOME => 0,
                                VK_END => count - 1,
                                VK_UP => (*j + count - 1) % count,
                                _ => (*j + 1) % count,
                            };
                            if !self.active {
                                self.sel = 0
                            }
                        }
                        VK_RETURN | VK_SPACE => {
                            if self.active {
                                self.setting(self.sel);
                                return true;
                            } else {
                                self.active = true
                            }
                        }
                        _ => return false,
                    }
                    self.paint_sheet()
                }
                2 => {
                    match key {
                        VK_UP => self.sel = self.sel.saturating_sub(1),
                        VK_DOWN => self.sel += 1,
                        VK_RETURN => {
                            self.select_result(self.sel);
                            return true;
                        }
                        VK_BACK => {
                            self.query.pop();
                            self.sel = 0
                        }
                        _ => return false,
                    }
                    self.paint_sheet()
                }
                _ => return false,
            }
        } else {
            let n = self.count();
            let j = self.hot.unwrap_or(0);
            let i = match key {
                VK_LEFT => (j + n - 1) % n,
                VK_RIGHT | VK_TAB => (j + 1) % n,
                VK_HOME => 0,
                VK_END => n - 1,
                VK_RETURN | VK_SPACE => {
                    self.activate(j);
                    return true;
                }
                VK_APPS | VK_F10 => {
                    self.menu(Some(j));
                    return true;
                }
                _ => return false,
            };
            self.key = true;
            self.hot = Some(i);
            self.render();
        }
        true
    }
}
