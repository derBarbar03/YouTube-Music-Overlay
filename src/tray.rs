//! Symbol im Infobereich statt Eintrag in der Taskleiste.
//! Linksklick blendet das Overlay ein und aus, Rechtsklick öffnet das Menü.

use crate::fenster;
use eframe::egui::{self, Color32};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

thread_local! {
    /// Menüeintrag Ausblenden/Anzeigen. Menü und Ereignisse leben beide im UI-Thread.
    static UMSCHALTEN: RefCell<Option<MenuItem>> = const { RefCell::new(None) };
}

pub struct Tray {
    _symbol: TrayIcon,
}

impl Tray {
    /// Symbol anlegen. Muss im UI-Thread laufen, dessen Nachrichtenschleife auch die Klicks liefert.
    pub fn starten(hwnd: isize, ctx: &egui::Context, titel: &str, akzent: Color32) -> Option<Tray> {
        let umschalten = MenuItem::new("Ausblenden", true, None);
        let ende = MenuItem::new("Beenden", true, None);
        let menu = Menu::new();
        menu.append_items(&[&umschalten, &PredefinedMenuItem::separator(), &ende]).ok()?;
        let symbol = TrayIconBuilder::new()
            .with_icon(bild(akzent)?)
            .with_tooltip(titel)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;

        let (id_umschalten, id_beenden) = (umschalten.id().clone(), ende.id().clone());
        UMSCHALTEN.with(|u| *u.borrow_mut() = Some(umschalten));

        // Fenster direkt über Windows ein- und ausblenden: Das klappt auch, solange eframe für das
        // versteckte Fenster keinen Durchlauf macht.
        let c = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                sichtbar(hwnd, !fenster::ist_sichtbar(hwnd));
                c.request_repaint();
            }
        }));
        let c = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if e.id == id_umschalten {
                sichtbar(hwnd, !fenster::ist_sichtbar(hwnd));
                c.request_repaint();
            } else if e.id == id_beenden {
                beenden(hwnd, &c);
            }
        })));
        Some(Tray { _symbol: symbol })
    }
}

/// Overlay ein- oder ausblenden und den Menüeintrag anpassen
pub fn sichtbar(hwnd: isize, an: bool) {
    fenster::zeigen(hwnd, an);
    UMSCHALTEN.with(|u| {
        if let Some(m) = u.borrow().as_ref() {
            m.set_text(if an { "Ausblenden" } else { "Anzeigen" });
        }
    });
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

/// Kreis im Akzent mit weißem Wiedergabe-Dreieck, 32 × 32, mit geglätteten Kanten
fn bild(akzent: Color32) -> Option<Icon> {
    const N: usize = 32;
    const PROBEN: usize = 4;
    let im_dreieck = |x: f32, y: f32| {
        let (a, b, c) = ((12.5, 9.5), (12.5, 22.5), (23.0, 16.0));
        let seite = |p: (f32, f32), q: (f32, f32)| (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0);
        let (s1, s2, s3) = (seite(a, b), seite(b, c), seite(c, a));
        (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0)
    };
    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (mut kreis, mut dreieck) = (0usize, 0usize);
            for sy in 0..PROBEN {
                for sx in 0..PROBEN {
                    let px = x as f32 + (sx as f32 + 0.5) / PROBEN as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / PROBEN as f32;
                    let (dx, dy) = (px - 16.0, py - 16.0);
                    if dx * dx + dy * dy <= 15.0 * 15.0 {
                        kreis += 1;
                        if im_dreieck(px, py) {
                            dreieck += 1;
                        }
                    }
                }
            }
            let weiss = if kreis > 0 { dreieck as f32 / kreis as f32 } else { 0.0 };
            let farbe = akzent.lerp_to_gamma(Color32::WHITE, weiss);
            let deckung = (kreis * 255 / (PROBEN * PROBEN)) as u8;
            rgba.extend_from_slice(&[farbe.r(), farbe.g(), farbe.b(), deckung]);
        }
    }
    Icon::from_rgba(rgba, N as u32, N as u32).ok()
}
