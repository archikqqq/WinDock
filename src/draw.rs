use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
pub struct Graphics(usize);
impl Graphics {
    pub unsafe fn start() -> Self {
        let mut token = 0;
        let mut init: GdiplusStartupInput = zeroed();
        init.GdiplusVersion = 1;
        init.SuppressExternalCodecs = 1;
        assert_eq!(GdiplusStartup(&mut token, &init, null_mut()), 0);
        Self(token)
    }
}
impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}
pub struct Surface {
    g: *mut GpGraphics,
    image: *mut GpBitmap,
    dc: HDC,
    old: HGDIOBJ,
    bmp: HBITMAP,
    w: i32,
    h: i32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.image.cast());
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
pub struct Icon(*mut GpBitmap);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0.cast());
        }
    }
}
impl Icon {
    pub unsafe fn load(p: &str, custom: Option<&String>) -> Self {
        let mut b = null_mut();
        if let Some(file) = custom {
            if supported(file, true) && std::fs::metadata(file).is_ok_and(|m| m.len() <= 4_194_304)
            {
                GdipCreateBitmapFromFile(wide(file).as_ptr(), &mut b);
                if !b.is_null() {
                    let (mut w, mut h) = (0, 0);
                    GdipGetImageWidth(b.cast(), &mut w);
                    GdipGetImageHeight(b.cast(), &mut h);
                    if w > 0 && h > 0 && w <= 2048 && h <= 2048 {
                        return Self(b);
                    }
                    GdipDisposeImage(b.cast());
                    b = null_mut();
                }
            }
        }
        let mut info: SHFILEINFOW = zeroed();
        if SHGetFileInfoW(
            wide(p).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as _,
            SHGFI_ICON | SHGFI_LARGEICON,
        ) != 0
            && !info.hIcon.is_null()
        {
            let surface = Surface::new(64, 64, 1.);
            GdipFlush(surface.g, 1);
            if DrawIconEx(
                surface.dc,
                0,
                0,
                info.hIcon,
                64,
                64,
                0,
                null_mut(),
                DI_NORMAL,
            ) != 0
            {
                GdiFlush();
                GdipCloneBitmapAreaI(0, 0, 64, 64, 0xe200b, surface.image, &mut b);
            }
            if b.is_null() {
                GdipCreateBitmapFromHICON(info.hIcon, &mut b);
            }
            DestroyIcon(info.hIcon);
        }
        Self(b)
    }
}
pub struct Theme {
    pub panel: u32,
    pub canvas: u32,
    pub soft: u32,
    pub ink: u32,
    pub muted: u32,
    pub link: u32,
    pub selected: u32,
    pub line: u32,
    pub action: u32,
    pub contrast: bool,
}
pub unsafe fn reg(path: &str, key: &str, default: u32) -> u32 {
    let mut value = default;
    let mut len = 4;
    if RegGetValueW(
        HKEY_CURRENT_USER,
        wide(path).as_ptr(),
        wide(key).as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut value as *mut u32).cast(),
        &mut len,
    ) == 0
    {
        value
    } else {
        default
    }
}
impl Theme {
    pub unsafe fn get(c: &Config) -> Self {
        let mut hc: HIGHCONTRASTW = zeroed();
        hc.cbSize = size_of::<HIGHCONTRASTW>() as _;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        );
        if hc.dwFlags & 1 != 0 {
            let sys = |i| {
                let v = GetSysColor(i);
                0xff000000 | (v & 255) << 16 | (v & 0xff00) | (v >> 16)
            };
            let p = sys(COLOR_WINDOW);
            let ink = sys(COLOR_WINDOWTEXT);
            return Self {
                panel: p,
                canvas: p,
                soft: p,
                ink,
                muted: ink,
                link: sys(COLOR_HOTLIGHT),
                selected: p,
                line: ink,
                action: sys(COLOR_HIGHLIGHT),
                contrast: true,
            };
        }
        let dark = c.theme == 2
            || c.theme == 0
                && reg(
                    r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                    "AppsUseLightTheme",
                    1,
                ) == 0;
        let [canvas, panel, soft, ink, muted, link, selected, line, action] = if dark {
            [
                0x191D25, 0x262C36, 0x343E50, 0xF4F7FF, 0xB9C4D5, 0x80C2FF, 0x193F68, 0x404854,
                0x1967CF,
            ]
        } else {
            [
                0xF6F8FC, 0xFFFFFF, 0xEAF0F8, 0x151E2F, 0x526075, 0x095CBF, 0xDCEBFF, 0xDEE4ED,
                0x095EC6,
            ]
        }
        .map(|v| v | 0xff000000);
        Self {
            panel,
            canvas,
            soft,
            ink,
            muted,
            link,
            selected,
            line,
            action,
            contrast: false,
        }
    }
}
impl Surface {
    pub unsafe fn new(width: i32, height: i32, dpi: f32) -> Self {
        let w = (width as f32 * dpi).round() as i32;
        let h = (height as f32 * dpi).round() as i32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bi: BITMAPINFO = zeroed();
        let hd = &mut bi.bmiHeader;
        hd.biSize = size_of::<BITMAPINFOHEADER>() as _;
        hd.biWidth = w;
        hd.biHeight = -h;
        hd.biPlanes = 1;
        hd.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bits.is_null());
        let old = SelectObject(dc, bmp);
        let mut image = null_mut();
        assert_eq!(
            GdipCreateBitmapFromScan0(w, h, w * 4, 0xe200b, bits.cast(), &mut image),
            0
        );
        let mut g = null_mut();
        GdipGetImageGraphicsContext(image.cast(), &mut g);
        GdipSetPageUnit(g, UnitPixel);
        GdipGraphicsClear(g, 0);
        GdipScaleWorldTransform(g, dpi, dpi, 0);
        GdipSetSmoothingMode(g, 4);
        GdipSetTextRenderingHint(g, 4);
        GdipSetInterpolationMode(g, 7);
        Self {
            g,
            image,
            dc,
            old,
            bmp,
            w,
            h,
        }
    }
    pub unsafe fn show(&self, h: HWND, x: i32, y: i32) {
        GdipFlush(self.g, 1);
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        UpdateLayeredWindow(
            h,
            null_mut(),
            &POINT { x, y },
            &SIZE {
                cx: self.w,
                cy: self.h,
            },
            self.dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
    }
    pub unsafe fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let mut brush = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        if r == 0 {
            GdipFillRectangleI(self.g, brush.cast(), x, y, w, h);
        } else {
            let mut p = null_mut();
            GdipCreatePath(0, &mut p);
            let d = (2 * r).min(w).min(h);
            for (a, b, ang) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                GdipAddPathArc(p, a as _, b as _, d as _, d as _, ang, 90.);
            }
            GdipClosePathFigure(p);
            GdipFillPath(self.g, brush.cast(), p);
            GdipDeletePath(p);
        }
        GdipDeleteBrush(brush.cast());
    }
    pub unsafe fn label(
        &self,
        s: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        size: i32,
        color: u32,
        bold: bool,
        align: i32,
    ) {
        let mut family = null_mut();
        for face in ["Inter", "Segoe UI", "Arial"] {
            if GdipCreateFontFamilyFromName(wide(face).as_ptr(), null_mut(), &mut family) == 0 {
                break;
            }
        }
        if family.is_null() {
            return;
        }
        let mut font = null_mut();
        GdipCreateFont(family, size as _, bold as _, UnitPixel, &mut font);
        let mut fmt = null_mut();
        GdipCreateStringFormat(4096, 0, &mut fmt);
        GdipSetStringFormatAlign(fmt, align);
        GdipSetStringFormatLineAlign(fmt, 1);
        GdipSetStringFormatTrimming(fmt, 4);
        let mut b = null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipDrawString(
            self.g,
            wide(s).as_ptr(),
            -1,
            font,
            &RectF {
                X: x as _,
                Y: y as _,
                Width: w as _,
                Height: h as _,
            },
            fmt,
            b.cast(),
        );
        GdipDeleteBrush(b.cast());
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        GdipDeleteStringFormat(fmt);
    }
    pub unsafe fn tile(&self, x: i32, y: i32, s: i32, kind: &str, icon: Option<&Icon>) {
        if let Some(i) = icon {
            if !i.0.is_null() {
                GdipDrawImageRectI(self.g, i.0.cast(), x, y, s, s);
                return;
            }
        }
        let mut path = null_mut();
        GdipCreatePath(0, &mut path);
        let d = s / 2;
        for (a, b, ang) in [
            (x, y, 180.),
            (x + s - d, y, 270.),
            (x + s - d, y + s - d, 0.),
            (x, y + s - d, 90.),
        ] {
            GdipAddPathArc(path, a as _, b as _, d as _, d as _, ang, 90.);
        }
        let mut brush = null_mut();
        GdipCreateLineBrushFromRectI(
            &Rect {
                X: x,
                Y: y,
                Width: s,
                Height: s,
            },
            0xff46b7ff,
            0xff114bde,
            1,
            0,
            &mut brush,
        );
        GdipFillPath(self.g, brush.cast(), path);
        GdipDeleteBrush(brush.cast());
        GdipDeletePath(path);
        if kind == "@logo" {
            let mut white = null_mut();
            GdipCreateSolidFill(0xffffffff, &mut white);
            for pts in [
                &[
                    (19, 46),
                    (43, 46),
                    (60, 86),
                    (78, 46),
                    (97, 46),
                    (69, 108),
                    (50, 108),
                ][..],
                &[(85, 108), (113, 46), (138, 46), (109, 108)],
            ] {
                let a: Vec<PointF> = pts
                    .iter()
                    .map(|(i, j)| PointF {
                        X: x as f32 + (s * i) as f32 / 164.,
                        Y: y as f32 + (s * j) as f32 / 164.,
                    })
                    .collect();
                GdipFillPolygon(self.g, white.cast(), a.as_ptr(), a.len() as _, 0);
            }
            GdipDeleteBrush(white.cast());
            self.round(
                x + s / 4,
                y + s * 118 / 164,
                s * 72 / 164,
                (s / 20).max(2),
                2,
                0xff94e6ff,
            );
        } else if kind == "@grid" {
            for j in 0..3 {
                for i in 0..3 {
                    self.round(
                        x + s * (4 + 5 * i) / 21,
                        y + s * (4 + 5 * j) / 21,
                        s * 3 / 21,
                        s * 3 / 21,
                        2,
                        0xffffffff,
                    )
                }
            }
        } else {
            self.label(
                &name(kind).chars().take(1).collect::<String>(),
                x,
                y,
                s,
                s,
                s / 2,
                0xffffffff,
                true,
                1,
            )
        }
    }
    pub unsafe fn logo() -> HICON {
        let s = Self::new(64, 64, 1.);
        s.tile(0, 0, 64, "@logo", None);
        GdipFlush(s.g, 1);
        let mut h = null_mut();
        GdipCreateHICONFromBitmap(s.image, &mut h);
        h
    }
}
