//! Fenster selbst verschieben und in der Größe ändern, ohne die Fensterverwaltung von Windows.
//!
//! Über Windows würde das Fenster beim Ziehen andocken oder sich am oberen Rand maximieren.
//! Hier folgt es nur der Maus, bleibt ganz auf dem Bildschirm und springt an nahe Ränder.
// Ohne Windows nur in den Tests genutzt
#![cfg_attr(not(windows), allow(dead_code))]

use eframe::egui::ResizeDirection;

/// Ab diesem Abstand in Pixeln springt das Fenster an den Bildschirmrand
pub const MAGNET: i32 = 12;

/// Rechteck in Bildschirm-Pixeln
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rechteck {
    pub l: i32,
    pub o: i32,
    pub r: i32,
    pub u: i32,
}

impl Rechteck {
    pub fn breite(&self) -> i32 {
        self.r - self.l
    }
    pub fn hoehe(&self) -> i32 {
        self.u - self.o
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Art {
    Verschieben,
    Groesse(ResizeDirection),
}

/// Fenster um `dx`, `dy` verschoben, ganz innerhalb von `bildschirm`, nahe Ränder fangen
pub fn verschoben(start: Rechteck, dx: i32, dy: i32, bildschirm: Rechteck) -> Rechteck {
    let (b, h) = (start.breite(), start.hoehe());
    let l = achse(start.l + dx, b, bildschirm.l, bildschirm.r);
    let o = achse(start.o + dy, h, bildschirm.o, bildschirm.u);
    Rechteck { l, o, r: l + b, u: o + h }
}

/// Anfang auf einer Achse: an nahe Ränder springen, dann ganz hinein schieben
fn achse(mut a: i32, laenge: i32, min: i32, max: i32) -> i32 {
    if (a - min).abs() <= MAGNET {
        a = min;
    }
    if (max - (a + laenge)).abs() <= MAGNET {
        a = max - laenge;
    }
    // Größer als der Bildschirm: links bzw. oben bündig
    a.min(max - laenge).max(min)
}

/// Fenster mit den Kanten aus `richtung` um `dx`, `dy` gezogen.
/// Hält die Mindestgröße ein, bleibt im Bildschirm und fängt nahe Ränder.
pub fn vergroessert(start: Rechteck, dx: i32, dy: i32, richtung: ResizeDirection, min: (i32, i32), bildschirm: Rechteck) -> Rechteck {
    use ResizeDirection::*;
    let west = matches!(richtung, West | NorthWest | SouthWest);
    let ost = matches!(richtung, East | NorthEast | SouthEast);
    let nord = matches!(richtung, North | NorthWest | NorthEast);
    let sued = matches!(richtung, South | SouthWest | SouthEast);
    let mut z = start;
    if west {
        z.l = vordere_kante(start.l + dx, bildschirm.l, z.r - min.0);
    }
    if ost {
        z.r = hintere_kante(start.r + dx, bildschirm.r, z.l + min.0);
    }
    if nord {
        z.o = vordere_kante(start.o + dy, bildschirm.o, z.u - min.1);
    }
    if sued {
        z.u = hintere_kante(start.u + dy, bildschirm.u, z.o + min.1);
    }
    z
}

/// Linke oder obere Kante: nicht vor den Rand, nicht hinter `grenze` (Mindestgröße hat Vorrang)
fn vordere_kante(v: i32, rand: i32, grenze: i32) -> i32 {
    let v = if v - rand <= MAGNET { rand } else { v };
    v.max(rand).min(grenze)
}

/// Rechte oder untere Kante: nicht hinter den Rand, nicht vor `grenze` (Mindestgröße hat Vorrang)
fn hintere_kante(v: i32, rand: i32, grenze: i32) -> i32 {
    let v = if rand - v <= MAGNET { rand } else { v };
    v.min(rand).max(grenze)
}

#[cfg(windows)]
pub use win::{erste_instanz, ist_sichtbar, schliessen, werkzeugfenster, zeigen, Fenster};

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, PostMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut c_void)
    }

    pub fn ist_sichtbar(h: isize) -> bool {
        unsafe { IsWindowVisible(hwnd(h)) }.as_bool()
    }

    /// Ein- oder ausblenden, ohne den Fokus zu nehmen
    pub fn zeigen(h: isize, an: bool) {
        if an {
            werkzeugfenster(h);
        }
        let _ = unsafe { ShowWindow(hwnd(h), if an { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    /// Kein Eintrag in Taskleiste und Alt+Tab, nur das Symbol im Infobereich
    pub fn werkzeugfenster(h: isize) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let neu = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            if neu != ex {
                SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, neu);
            }
        }
    }

    /// Normal schließen, eframe speichert dabei Position und Größe
    pub fn schliessen(h: isize) {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }

    /// Läuft das Overlay schon? Dann `false`, und mit `zeigen` dessen Fenster einblenden.
    pub fn erste_instanz(titel: &str, zeigen_falls_offen: bool) -> bool {
        let name = HSTRING::from(format!("Local\\{}", titel.replace(' ', "")));
        // Der Griff wird nie geschlossen, der Mutex lebt so lange wie der Prozess
        if unsafe { CreateMutexW(None, false, &name) }.is_err() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return true;
        }
        if zeigen_falls_offen {
            if let Ok(h) = unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(titel)) } {
                zeigen(h.0 as isize, true);
            }
        }
        false
    }

    struct Zug {
        art: Art,
        maus: POINT,
        start: Rechteck,
    }

    /// Das eigene Fenster, bewegt per SetWindowPos
    pub struct Fenster {
        hwnd: isize,
        zug: Option<Zug>,
    }

    impl Fenster {
        pub fn neu(hwnd: isize) -> Fenster {
            Fenster { hwnd, zug: None }
        }

        fn hwnd(&self) -> HWND {
            hwnd(self.hwnd)
        }

        pub fn handle(&self) -> isize {
            self.hwnd
        }

        /// Läuft gerade ein Zug, und welcher?
        pub fn art(&self) -> Option<Art> {
            self.zug.as_ref().map(|z| z.art)
        }

        pub fn beginnen(&mut self, art: Art) {
            if let (Some(maus), Some(start)) = (maus(), self.rechteck()) {
                self.zug = Some(Zug { art, maus, start });
            }
        }

        pub fn beenden(&mut self) {
            self.zug = None;
        }

        /// Fenster der Maus nachführen. `min` ist die Mindestgröße in Pixeln.
        pub fn fortsetzen(&self, min: (i32, i32)) {
            let (Some(zug), Some(m)) = (&self.zug, maus()) else { return };
            let (dx, dy) = (m.x - zug.maus.x, m.y - zug.maus.y);
            match zug.art {
                Art::Verschieben => {
                    // Bildschirm unter der Maus: so wechselt das Fenster mit ihr den Monitor
                    let Some(b) = bildschirm(unsafe { MonitorFromPoint(m, MONITOR_DEFAULTTONEAREST) }) else { return };
                    self.setzen(verschoben(zug.start, dx, dy, b), true);
                }
                Art::Groesse(r) => {
                    let Some(b) = self.bildschirm() else { return };
                    self.setzen(vergroessert(zug.start, dx, dy, r, min, b), false);
                }
            }
        }

        /// Ragt das Fenster über den Bildschirm, etwa nach dem Start oder einem Monitorwechsel: zurückholen
        pub fn einpassen(&self) {
            let (Some(jetzt), Some(b)) = (self.rechteck(), self.bildschirm()) else { return };
            let ziel = verschoben(jetzt, 0, 0, b);
            if ziel != jetzt && (jetzt.l < b.l || jetzt.o < b.o || jetzt.r > b.r || jetzt.u > b.u) {
                self.setzen(ziel, true);
            }
        }

        fn rechteck(&self) -> Option<Rechteck> {
            let mut r = RECT::default();
            unsafe { GetWindowRect(self.hwnd(), &mut r) }.ok()?;
            Some(Rechteck { l: r.left, o: r.top, r: r.right, u: r.bottom })
        }

        fn bildschirm(&self) -> Option<Rechteck> {
            bildschirm(unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) })
        }

        fn setzen(&self, z: Rechteck, nur_position: bool) {
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
            if nur_position {
                flags |= SWP_NOSIZE;
            }
            let _ = unsafe { SetWindowPos(self.hwnd(), None, z.l, z.o, z.breite(), z.hoehe(), flags) };
        }
    }

    fn maus() -> Option<POINT> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.ok()?;
        Some(p)
    }

    /// Ganzer Monitor, die Taskleiste zählt mit
    fn bildschirm(monitor: HMONITOR) -> Option<Rechteck> {
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        Some(Rechteck { l: r.left, o: r.top, r: r.right, u: r.bottom })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ResizeDirection::*;

    const BILD: Rechteck = Rechteck { l: 0, o: 0, r: 1920, u: 1080 };
    const FENSTER: Rechteck = Rechteck { l: 100, o: 100, r: 500, u: 220 };

    #[test]
    fn verschieben_bleibt_im_bildschirm() {
        let z = verschoben(FENSTER, -500, -500, BILD);
        assert_eq!(z, Rechteck { l: 0, o: 0, r: 400, u: 120 });
        let z = verschoben(FENSTER, 5000, 5000, BILD);
        assert_eq!(z, Rechteck { l: 1520, o: 960, r: 1920, u: 1080 });
    }

    #[test]
    fn verschieben_faengt_nahe_raender() {
        let z = verschoben(FENSTER, -92, 0, BILD);
        assert_eq!(z.l, 0);
        let z = verschoben(FENSTER, -80, 0, BILD);
        assert_eq!(z.l, 20);
        let z = verschoben(FENSTER, 0, 1080 - 220 - 10, BILD);
        assert_eq!(z.u, 1080);
    }

    #[test]
    fn verschieben_auf_zweiten_monitor() {
        let rechts = Rechteck { l: 1920, o: 0, r: 3840, u: 1080 };
        let z = verschoben(FENSTER, 1700, 0, rechts);
        assert_eq!(z.l, 1920);
        assert_eq!(z.breite(), 400);
    }

    #[test]
    fn groesse_haelt_mindestmass_und_rand() {
        let z = vergroessert(FENSTER, 1000, 0, West, (200, 56), BILD);
        assert_eq!((z.l, z.r), (300, 500));
        let z = vergroessert(FENSTER, 5000, 5000, SouthEast, (200, 56), BILD);
        assert_eq!((z.r, z.u), (1920, 1080));
        let z = vergroessert(FENSTER, -95, -95, NorthWest, (200, 56), BILD);
        assert_eq!((z.l, z.o), (0, 0));
        let z = vergroessert(FENSTER, 0, 50, North, (200, 56), BILD);
        assert_eq!((z.o, z.u), (150, 220));
    }

    #[test]
    fn zu_grosses_fenster_links_oben_buendig() {
        let riesig = Rechteck { l: 50, o: 50, r: 2500, u: 1500 };
        let z = verschoben(riesig, 0, 0, BILD);
        assert_eq!((z.l, z.o), (0, 0));
    }
}
