#![windows_subsystem = "windows"]
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
    UI::{
        Accessibility::*, Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
        WindowsAndMessaging::*,
    },
};
mod draw;
use draw::*;
mod model;
use model::*;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
mod shell;
const TRAY: u32 = WM_APP + 10;
mod runtime;
use runtime::*;
mod dock;
use dock::*;
mod actions;
mod ui;
fn main() {
    unsafe { runtime::run() }
}
