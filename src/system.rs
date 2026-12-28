//! Windows: Autostart über die Registry und Erkennen des YouTube-Music-Fensters.

use std::ffi::c_void;
use windows::core::{BOOL, HSTRING};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, PROPERTYKEY};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToBSTR};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, IsWindowVisible};

/// App-ID der YouTube-Music-PWA in Chrome und Edge, steckt in der AppUserModelId ihres Fensters
/// und ihrer Mediensitzung
pub const YTM_APP_ID: &str = "cinhimbnkkaeohfgghhklpknlkffjgod";

/// System.AppUserModel.ID
const AUMID: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Startargument aus dem Autostart: unsichtbar starten, wenn YouTube Music noch zu ist
pub const HINTERGRUND: &str = "--hintergrund";

// ---------------------------------------------------------------- Autostart

/// Befehl für den Autostart: diese exe mit `--hintergrund`
fn befehl() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" {HINTERGRUND}", exe.display()))
}

fn autostart_wert() -> Option<String> {
    let (run, name) = (HSTRING::from(RUN), HSTRING::from(crate::APP_NAME));
    let mut laenge = 0u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &run, &name, RRF_RT_REG_SZ, None, None, Some(&mut laenge)) };
    if r != ERROR_SUCCESS || laenge == 0 {
        return None;
    }
    let mut puffer = vec![0u16; laenge as usize / 2 + 1];
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &run, &name, RRF_RT_REG_SZ, None, Some(puffer.as_mut_ptr().cast::<c_void>()), Some(&mut laenge))
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let ende = puffer.iter().position(|c| *c == 0).unwrap_or(puffer.len());
    Some(String::from_utf16_lossy(&puffer[..ende]))
}

pub fn autostart_an() -> bool {
    autostart_wert().is_some()
}

pub fn autostart_setzen(an: bool) {
    let (run, name) = (HSTRING::from(RUN), HSTRING::from(crate::APP_NAME));
    if !an {
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &run, &name) };
        return;
    }
    let Some(befehl) = befehl() else { return };
    let daten: Vec<u16> = befehl.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = (daten.len() * 2) as u32;
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &run, &name, REG_SZ.0, Some(daten.as_ptr().cast::<c_void>()), bytes) };
}

/// Wurde die exe verschoben, den Autostart auf den neuen Pfad setzen
pub fn autostart_aktualisieren() {
    if let Some(wert) = autostart_wert() {
        if Some(wert) != befehl() {
            autostart_setzen(true);
        }
    }
}

// ---------------------------------------------------------------- YouTube Music erkennen

/// Ist ein Fenster von YouTube Music offen, auch minimiert?
pub fn youtube_music_offen() -> bool {
    unsafe extern "system" fn je_fenster(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if ist_youtube_music(hwnd) {
            // Gefunden: merken und die Suche beenden
            unsafe { *(lparam.0 as *mut bool) = true };
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut gefunden = false;
    let _ = unsafe { EnumWindows(Some(je_fenster), LPARAM(&mut gefunden as *mut bool as isize)) };
    gefunden
}

/// Fenster der PWA: Chromium-Fenster mit der App-ID von YouTube Music,
/// oder ein Chromium-Fenster ohne Browser-Zusatz im Titel, das auf "YouTube Music" endet
fn ist_youtube_music(hwnd: HWND) -> bool {
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    let mut klasse = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut klasse) }.max(0) as usize;
    if !String::from_utf16_lossy(&klasse[..n]).starts_with("Chrome_WidgetWin") {
        return false;
    }
    let mut titel = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut titel) }.max(0) as usize;
    if String::from_utf16_lossy(&titel[..n]).trim_end().ends_with("YouTube Music") {
        return true;
    }
    app_id(hwnd).is_some_and(|id| id.to_lowercase().contains(YTM_APP_ID))
}

/// AppUserModelId eines Fensters
fn app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let mut wert = store.GetValue(&AUMID).ok()?;
        let text = PropVariantToBSTR(&wert).ok().and_then(|b| String::try_from(b).ok());
        let _ = PropVariantClear(&mut wert);
        text.filter(|t| !t.is_empty())
    }
}
