//! Symbol im Infobereich statt Eintrag in der Taskleiste.
//!
//! Linksklick blendet das Overlay ein und aus, Rechtsklick öffnet das Menü mit den Einstellungen.
//! Ein Zeitgeber prüft jede Sekunde, ob YouTube Music offen ist, und blendet das Overlay
//! samt Symbol mit ein und aus, wenn das eingestellt ist.
//!
//! Alles hier läuft im UI-Thread: Symbol, Menü, Klicks und Zeitgeber kommen über dessen
//! Nachrichtenschleife, auch solange das Overlay versteckt ist. Der Zustand liegt deshalb
//! in einem thread_local.

use crate::einstellungen::Einstellungen;
use crate::{fenster, system};
use eframe::egui::{self, Color32};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

/// Prüfintervall für YouTube Music
const TAKT_MS: u32 = 1000;
const TIMER_ID: usize = 0x594d;

thread_local! {
    static ZUSTAND: RefCell<Option<Zustand>> = const { RefCell::new(None) };
}

/// Stand beim Programmstart
pub struct Start {
    pub einstellungen: Einstellungen,
    /// Overlay startet unsichtbar und wartet auf YouTube Music
    pub versteckt: bool,
}

struct Zustand {
    hwnd: isize,
    ctx: egui::Context,
    symbol: TrayIcon,
    symbol_an: bool,
    umschalten: MenuItem,
    /// Text von `umschalten` zeigt gerade "Ausblenden"
    umschalten_zeigt_aus: bool,
    autostart: CheckMenuItem,
    mit_youtube_music: CheckMenuItem,
    id_beenden: MenuId,
    einstellungen: Einstellungen,
    youtube_music_offen: bool,
}

/// Hält das Symbol am Leben. Beim Beenden entfernt Drop es aus dem Infobereich.
pub struct Tray;

impl Drop for Tray {
    fn drop(&mut self) {
        ZUSTAND.with(|z| {
            if let Ok(mut z) = z.try_borrow_mut() {
                z.take();
            }
        });
    }
}

/// Symbol anlegen. Muss im UI-Thread laufen.
pub fn starten(hwnd: isize, ctx: &egui::Context, titel: &str, akzent: Color32, start: Start) -> Option<Tray> {
    system::autostart_aktualisieren();
    let umschalten = MenuItem::new(if start.versteckt { "Anzeigen" } else { "Ausblenden" }, true, None);
    let autostart = CheckMenuItem::new("Mit Windows starten", true, system::autostart_an(), None);
    let mit_youtube_music = CheckMenuItem::new("Mit YouTube Music öffnen und schließen", true, start.einstellungen.mit_youtube_music, None);
    let einstellungen = Submenu::with_items("Einstellungen", true, &[&autostart, &mit_youtube_music]).ok()?;
    let beenden = MenuItem::new("Beenden", true, None);
    let menu = Menu::new();
    menu.append_items(&[&umschalten, &einstellungen, &PredefinedMenuItem::separator(), &beenden]).ok()?;

    let symbol = TrayIconBuilder::new()
        .with_icon(bild(akzent)?)
        .with_tooltip(titel)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()?;
    let mut z = Zustand {
        hwnd,
        ctx: ctx.clone(),
        symbol,
        symbol_an: true,
        umschalten,
        umschalten_zeigt_aus: !start.versteckt,
        autostart,
        mit_youtube_music,
        id_beenden: beenden.id().clone(),
        einstellungen: start.einstellungen,
        // Erst der Zeitgeber prüft: Ist YouTube Music schon offen, blendet sein erster Takt das Overlay ein
        youtube_music_offen: false,
    };
    z.symbol_pruefen(!start.versteckt);
    ZUSTAND.with(|s| *s.borrow_mut() = Some(z));

    // Die Handler laufen im UI-Thread, aus dessen Nachrichtenschleife das Symbol seine Klicks bekommt
    TrayIconEvent::set_event_handler(Some(|e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            mit_zustand(|z| z.anzeigen(!fenster::ist_sichtbar(z.hwnd)));
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(|e: MenuEvent| {
        mit_zustand(|z| z.menue(&e.id));
    })));
    unsafe { SetTimer(Some(HWND(hwnd as *mut _)), TIMER_ID, TAKT_MS, Some(takt)) };
    Some(Tray)
}

/// Overlay ein- oder ausblenden, etwa über das × im Overlay
pub fn sichtbar(hwnd: isize, an: bool) {
    if !mit_zustand(|z| z.anzeigen(an)) {
        fenster::zeigen(hwnd, an);
    }
}

/// Mit dem Zustand arbeiten, falls er da und frei ist
fn mit_zustand(f: impl FnOnce(&mut Zustand)) -> bool {
    ZUSTAND.with(|z| match z.try_borrow_mut() {
        Ok(mut z) => match z.as_mut() {
            Some(z) => {
                f(z);
                true
            }
            None => false,
        },
        Err(_) => false,
    })
}

unsafe extern "system" fn takt(_: HWND, _: u32, _: usize, _: u32) {
    mit_zustand(Zustand::takt);
}

impl Zustand {
    /// Jede Sekunde: YouTube Music folgen, Symbol und Menütext abgleichen
    fn takt(&mut self) {
        let offen = system::youtube_music_offen();
        if self.einstellungen.mit_youtube_music && offen != self.youtube_music_offen {
            self.anzeigen(offen);
        }
        self.youtube_music_offen = offen;
        let sichtbar = fenster::ist_sichtbar(self.hwnd);
        if sichtbar {
            // winit setzt die Fensterstile bei manchen Änderungen neu, dann fehlt die Markierung
            fenster::werkzeugfenster(self.hwnd);
        }
        self.beschriften(sichtbar);
        self.symbol_pruefen(sichtbar);
    }

    fn anzeigen(&mut self, an: bool) {
        fenster::zeigen(self.hwnd, an);
        self.beschriften(an);
        self.symbol_pruefen(an);
        if an {
            self.ctx.request_repaint();
        }
    }

    fn beschriften(&mut self, sichtbar: bool) {
        if self.umschalten_zeigt_aus != sichtbar {
            self.umschalten.set_text(if sichtbar { "Ausblenden" } else { "Anzeigen" });
            self.umschalten_zeigt_aus = sichtbar;
        }
    }

    /// Symbol nur verstecken, wenn das Overlay YouTube Music folgt, dieses zu ist und das Overlay auch
    fn symbol_pruefen(&mut self, overlay_sichtbar: bool) {
        let an = overlay_sichtbar || self.youtube_music_offen || !self.einstellungen.mit_youtube_music;
        if an != self.symbol_an && self.symbol.set_visible(an).is_ok() {
            self.symbol_an = an;
        }
    }

    fn menue(&mut self, id: &MenuId) {
        if id == self.umschalten.id() {
            self.anzeigen(!fenster::ist_sichtbar(self.hwnd));
        } else if id == self.autostart.id() {
            system::autostart_setzen(self.autostart.is_checked());
            self.autostart.set_checked(system::autostart_an());
        } else if id == self.mit_youtube_music.id() {
            self.einstellungen.mit_youtube_music = self.mit_youtube_music.is_checked();
            self.einstellungen.speichern();
        } else if *id == self.id_beenden {
            beenden(self.hwnd, &self.ctx);
        }
    }
}

fn beenden(hwnd: isize, ctx: &egui::Context) {
    fenster::schliessen(hwnd);
    ctx.request_repaint();
    // Rückfall, falls das versteckte Fenster das Schließen nicht verarbeitet
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });
}

/// Symbol für den Infobereich, 32 × 32
fn bild(akzent: Color32) -> Option<Icon> {
    const N: usize = 32;
    Icon::from_rgba(crate::symbol::pixel(N, akzent), N as u32, N as u32).ok()
}
