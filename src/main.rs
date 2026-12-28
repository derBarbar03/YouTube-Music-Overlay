#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Kleines Fenster, immer im Vordergrund, mit dem Lied, das gerade in YouTube Music läuft.
//! Ziehen verschiebt es, die Ränder ändern die Größe. Position und Größe bleiben gespeichert.

// Unveränderte Kopie aus dem Plugin rust-app-umgebung, Datei references/umgebung.rs
mod umgebung;

mod einstellungen;
mod fenster;
mod media;
mod symbol;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod tray;

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, ResizeDirection, Sense, Shape, Stroke,
    StrokeKind, TextFormat, TextureHandle, TextureOptions, ViewportCommand,
};
use media::{Befehl, Medien, Wiedergabe};
use std::time::Duration;
use umgebung::theme;

const APP_NAME: &str = "YouTube Music Overlay";
/// Breite der Ränder, an denen die Größe geändert wird
const RAND: f32 = 6.0;
/// Ecken fassen etwas großzügiger
const ECKE: f32 = 14.0;
/// Größe des Schließen-Knopfs
const KNOPF: f32 = 18.0;
/// Kleinste Fenstergröße in Punkten
const MIN_GROESSE: [f32; 2] = [200.0, 56.0];

struct Overlay {
    medien: Medien,
    akzent: Color32,
    cover: Option<(u64, TextureHandle)>,
    /// In der App-Umgebung als Tab: Fenster gehört der Umgebung, kein Ziehen, keine Größe, kein Schließen
    eingebettet: bool,
    /// Eigenes Verschieben und Größe ändern, ohne Andocken und Maximieren durch Windows
    #[cfg(windows)]
    fenster: Option<fenster::Fenster>,
    /// Symbol im Infobereich, ersetzt den Eintrag in der Taskleiste
    #[cfg(windows)]
    tray: Option<tray::Tray>,
    /// Unsichtbarer Start: eframe zeigt das Fenster nach dem ersten Bild, im zweiten wird es wieder versteckt
    #[cfg(windows)]
    verstecken_in: u8,
}

impl Overlay {
    fn new(cc: &eframe::CreationContext<'_>, #[cfg(windows)] start: tray::Start) -> Overlay {
        let eingebettet = umgebung::eingebettet();
        let akzent = theme::accent(None);
        #[cfg(windows)]
        let fenster = if eingebettet { None } else { hwnd(cc).map(fenster::Fenster::neu) };
        #[cfg(windows)]
        let versteckt = start.versteckt;
        // Das Fenster ist hier noch unsichtbar: jetzt als Werkzeugfenster markieren, dann erscheint es nie in der Taskleiste
        #[cfg(windows)]
        let tray = fenster.as_ref().and_then(|f| {
            fenster::werkzeugfenster(f.handle());
            tray::starten(f.handle(), &cc.egui_ctx, APP_NAME, akzent, start)
        });
        Overlay {
            medien: Medien::starten(cc.egui_ctx.clone()),
            akzent,
            cover: None,
            eingebettet,
            #[cfg(windows)]
            fenster,
            #[cfg(windows)]
            verstecken_in: if versteckt && tray.is_some() { 2 } else { 0 },
            #[cfg(windows)]
            tray,
        }
    }

    /// Ist das Overlay gerade zu sehen? Versteckt malt eframe weiter, wenn man es bittet.
    fn sichtbar(&self) -> bool {
        #[cfg(windows)]
        if let Some(f) = &self.fenster {
            return fenster::ist_sichtbar(f.handle());
        }
        true
    }

    /// Ziehen verschiebt das Fenster, an den Rändern ändert es die Größe
    fn fenster_bedienen(&mut self, ui: &mut egui::Ui, fenster: Rect) {
        let resp = ui.interact(fenster, ui.scope_id().with("fenster"), Sense::click_and_drag());
        let zeiger = ui.ctx().pointer_hover_pos();
        if resp.hovered() {
            if let Some(r) = zeiger.and_then(|p| richtung(fenster, p)) {
                ui.ctx().set_cursor_icon(zeiger_fuer(r));
            }
        }

        #[cfg(windows)]
        if let Some(f) = self.fenster.as_mut() {
            if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                let start = ui.input(|i| i.pointer.press_origin()).or(zeiger);
                f.beginnen(start.and_then(|p| richtung(fenster, p)).map_or(fenster::Art::Verschieben, fenster::Art::Groesse));
            }
            match f.art() {
                Some(art) if ui.input(|i| i.pointer.primary_down()) => {
                    if let fenster::Art::Groesse(r) = art {
                        ui.ctx().set_cursor_icon(zeiger_fuer(r));
                    }
                    let ppp = ui.ctx().pixels_per_point();
                    f.fortsetzen(((MIN_GROESSE[0] * ppp).round() as i32, (MIN_GROESSE[1] * ppp).round() as i32));
                    ui.ctx().request_repaint();
                }
                Some(_) => f.beenden(),
                None => f.einpassen(),
            }
            return;
        }

        // Ohne eigenes Fenster-Handle, etwa unter Linux: über die Fensterverwaltung
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let start = ui.input(|i| i.pointer.press_origin()).or(zeiger);
            let befehl = match start.and_then(|p| richtung(fenster, p)) {
                Some(r) => ViewportCommand::BeginResize(r),
                None => ViewportCommand::StartDrag,
            };
            ui.ctx().send_viewport_cmd(befehl);
        }
    }

    fn cover_aktualisieren(&mut self, ctx: &egui::Context, w: Option<&Wiedergabe>) {
        match w.and_then(|w| w.cover.as_ref()) {
            Some(c) if self.cover.as_ref().map(|(id, _)| *id) != Some(c.id) => {
                let t = ctx.load_texture("cover", (*c.bild).clone(), TextureOptions::LINEAR);
                self.cover = Some((c.id, t));
            }
            Some(_) => {}
            None => self.cover = None,
        }
    }

    fn zeichnen(&mut self, ui: &mut egui::Ui, fenster: Rect, w: Option<&Wiedergabe>) {
        let ueber = ui.rect_contains_pointer(fenster);
        let pad = (fenster.height() * 0.1).clamp(6.0, 14.0);
        let innen = fenster.shrink(pad);
        let s = innen.height().min(innen.width() * 0.45).max(0.0);
        let cover = Rect::from_min_size(pos2(innen.left(), innen.center().y - s / 2.0), vec2(s, s));
        let r = CornerRadius::same(theme::RADIUS);

        // Cover, mittig quadratisch zugeschnitten wie in YouTube Music
        match &self.cover {
            Some((_, t)) => {
                let [bw, bh] = t.resolution().map(|v| v as f32);
                let uv = if bw > bh {
                    let u = (1.0 - bh / bw) / 2.0;
                    Rect::from_min_max(pos2(u, 0.0), pos2(1.0 - u, 1.0))
                } else {
                    let v = (1.0 - bw / bh) / 2.0;
                    Rect::from_min_max(pos2(0.0, v), pos2(1.0, 1.0 - v))
                };
                egui::Image::new((t.id(), cover.size())).uv(uv).corner_radius(r).paint_at(ui, cover);
            }
            None => {
                ui.painter().rect(cover, r, theme::SURFACE, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
            }
        }

        // Text rechts neben dem Cover
        let abstand = (s * 0.14).clamp(8.0, 16.0);
        let x = cover.right() + abstand;
        let breite = (innen.right() - x).max(0.0);
        let groesse_titel = (s * 0.2).clamp(13.0, 34.0);
        let groesse_info = (groesse_titel * 0.8).max(11.0);
        let groesse_zeit = (groesse_titel * 0.62).clamp(10.0, 16.0);
        let balken = (s * 0.03).clamp(3.0, 5.0);
        let zeitzeile = if s >= 56.0 { groesse_zeit * 1.35 } else { 0.0 };

        let Some(w) = w else {
            let g = zeile(ui, "Keine Wiedergabe", groesse_titel, theme::TEXT_MUTED, breite, 1);
            ui.painter().galley(pos2(x, cover.center().y - g.size().y / 2.0), g, theme::TEXT_MUTED);
            self.schliessen_knopf(ui, fenster, ueber);
            return;
        };

        let info = [w.kuenstler.as_str(), w.album.as_str()].iter().filter(|t| !t.trim().is_empty()).copied().collect::<Vec<_>>().join(" · ");
        let info_g = zeile(ui, &info, groesse_info, theme::TEXT_SOFT, breite, 1);
        let unten = balken + zeitzeile + 4.0;
        let platz_titel = s - info_g.size().y - unten;
        let zeilen = if platz_titel >= groesse_titel * 2.6 { 2 } else { 1 };
        let mut titel_g = zeile(ui, &w.titel, groesse_titel, theme::TEXT_STRONG, breite, zeilen);
        if ueber && !self.eingebettet {
            // Platz für den Schließen-Knopf, bei gleicher Zeilenzahl, damit der Text nicht springt
            let knopf_links = fenster.right() - RAND - 2.0 - KNOPF - 6.0;
            let schmaler = breite - (innen.right() - knopf_links).max(0.0);
            titel_g = zeile(ui, &w.titel, groesse_titel, theme::TEXT_STRONG, schmaler, titel_g.rows.len().max(1));
        }
        let mut y = cover.top();
        let titel_h = titel_g.size().y;
        ui.painter().galley(pos2(x, y), titel_g, theme::TEXT_STRONG);
        y += titel_h;
        if !info.is_empty() {
            ui.painter().galley(pos2(x, y), info_g, theme::TEXT_SOFT);
        }

        // Unten: Zeit und Fortschritt
        let fortschritt = w.fortschritt();
        if zeitzeile > 0.0 {
            let links = match (w.spielt, fortschritt.is_some()) {
                (true, true) => zeit(w.position_jetzt()),
                (false, true) => format!("Pausiert · {}", zeit(w.position_jetzt())),
                (false, false) => "Pausiert".into(),
                (true, false) => String::new(),
            };
            let zy = cover.bottom() - balken - 4.0 - zeitzeile / 2.0;
            let font = FontId::proportional(groesse_zeit);
            ui.painter().text(pos2(x, zy), Align2::LEFT_CENTER, links, font.clone(), theme::TEXT_MUTED);
            if let Some(d) = w.dauer.filter(|_| fortschritt.is_some()) {
                ui.painter().text(pos2(innen.right(), zy), Align2::RIGHT_CENTER, zeit(d), font, theme::TEXT_MUTED);
            }
        }
        if let Some(f) = fortschritt {
            let spur = Rect::from_min_max(pos2(x, cover.bottom() - balken), pos2(innen.right(), cover.bottom()));
            ui.painter().rect_filled(spur, CornerRadius::same(2), theme::BORDER);
            let voll = Rect::from_min_max(spur.min, pos2(spur.left() + spur.width() * f, spur.bottom()));
            ui.painter().rect_filled(voll, CornerRadius::same(2), theme::PROGRESS);
        }

        if ueber {
            self.steuerung(ui, cover, w.spielt);
        }
        self.schliessen_knopf(ui, fenster, ueber);
    }

    /// Bei Hover über dem Cover: Zurück, Wiedergabe/Pause, Weiter
    fn steuerung(&self, ui: &mut egui::Ui, cover: Rect, spielt: bool) {
        let s = cover.width();
        if s < 24.0 {
            return;
        }
        ui.painter().rect_filled(cover, CornerRadius::same(theme::RADIUS), Color32::from_black_alpha(165));
        let i = (s * 0.16).clamp(8.0, 26.0);
        let mut knoepfe = vec![(0.0, if spielt { Symbol::Pause } else { Symbol::Abspielen }, Befehl::WiedergabePause)];
        if s >= 64.0 {
            knoepfe.push((-1.0, Symbol::Zurueck, Befehl::Zurueck));
            knoepfe.push((1.0, Symbol::Weiter, Befehl::Weiter));
        }
        for (k, symbol, befehl) in knoepfe {
            let mitte = cover.center() + vec2(k * i * 2.0, 0.0);
            let flaeche = Rect::from_center_size(mitte, vec2(i * 1.8, i * 1.8));
            let resp = ui.interact(flaeche, ui.scope_id().with(("steuerung", k as i32)), Sense::click());
            let farbe = if resp.is_pointer_button_down_on() {
                theme::TEXT
            } else if resp.hovered() {
                self.akzent
            } else {
                theme::TEXT_STRONG
            };
            symbol_malen(ui.painter(), symbol, mitte, i, farbe);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.medien.senden(befehl);
            }
        }
    }

    fn schliessen_knopf(&self, ui: &mut egui::Ui, fenster: Rect, ueber: bool) {
        if self.eingebettet || !ueber {
            return;
        }
        let g = KNOPF;
        let flaeche = Rect::from_min_size(pos2(fenster.right() - RAND - 2.0 - g, fenster.top() + RAND + 2.0), vec2(g, g));
        let resp = ui.interact(flaeche, ui.scope_id().with("schliessen"), Sense::click());
        let farbe = if resp.hovered() { self.akzent } else { theme::TEXT_SOFT };
        let fuellung = if resp.hovered() { theme::SURFACE } else { theme::BG };
        let rand = if resp.hovered() { self.akzent } else { theme::BORDER };
        let p = ui.painter();
        p.rect(flaeche, CornerRadius::same(theme::RADIUS), fuellung, Stroke::new(1.0, rand), StrokeKind::Inside);
        let d = g * 0.22;
        let c = flaeche.center();
        let strich = Stroke::new(1.4, farbe);
        p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], strich);
        p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], strich);
        if resp.clicked() {
            // Mit Tray-Symbol nur ausblenden, Beenden geht über das Menü am Symbol
            #[cfg(windows)]
            if let (Some(f), Some(_)) = (&self.fenster, &self.tray) {
                tray::sichtbar(f.handle(), false);
                return;
            }
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

impl eframe::App for Overlay {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.verstecken_in > 0 {
            self.verstecken_in -= 1;
            match (self.verstecken_in, &self.fenster) {
                (0, Some(f)) => tray::sichtbar(f.handle(), false),
                _ => ui.ctx().request_repaint(),
            }
        }

        let w = self.medien.jetzt();
        self.cover_aktualisieren(ui.ctx(), w.as_ref());

        let rahmen = egui::Frame::new().fill(theme::BG).stroke(Stroke::new(1.0, theme::BORDER));
        egui::CentralPanel::default().frame(rahmen).show(ui, |ui| {
            let fenster = ui.max_rect();
            if !self.eingebettet {
                self.fenster_bedienen(ui, fenster);
            }
            self.zeichnen(ui, fenster, w.as_ref());
        });

        // Beim Abspielen Zeit und Balken weiterlaufen lassen
        if w.as_ref().is_some_and(|w| w.spielt) && self.sichtbar() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }
}

#[derive(Clone, Copy)]
enum Symbol {
    Abspielen,
    Pause,
    Weiter,
    Zurueck,
}

fn symbol_malen(p: &egui::Painter, symbol: Symbol, c: Pos2, i: f32, farbe: Color32) {
    let dreieck = |punkte: [(f32, f32); 3]| {
        let punkte = punkte.iter().map(|(x, y)| c + vec2(x * i, y * i)).collect();
        Shape::convex_polygon(punkte, farbe, Stroke::NONE)
    };
    let balken = |x0: f32, x1: f32, h: f32| Rect::from_min_max(c + vec2(x0 * i, -h * i), c + vec2(x1 * i, h * i));
    match symbol {
        Symbol::Abspielen => {
            p.add(dreieck([(-0.35, -0.5), (0.5, 0.0), (-0.35, 0.5)]));
        }
        Symbol::Pause => {
            p.rect_filled(balken(-0.38, -0.1, 0.48), CornerRadius::same(1), farbe);
            p.rect_filled(balken(0.1, 0.38, 0.48), CornerRadius::same(1), farbe);
        }
        Symbol::Weiter => {
            p.add(dreieck([(-0.42, -0.4), (0.22, 0.0), (-0.42, 0.4)]));
            p.rect_filled(balken(0.24, 0.4, 0.4), CornerRadius::ZERO, farbe);
        }
        Symbol::Zurueck => {
            p.add(dreieck([(0.42, -0.4), (0.42, 0.4), (-0.22, 0.0)]));
            p.rect_filled(balken(-0.4, -0.24, 0.4), CornerRadius::ZERO, farbe);
        }
    }
}

/// Text auf `breite` gekürzt, höchstens `zeilen` Zeilen, mit "…" am Ende
fn zeile(ui: &egui::Ui, text: &str, groesse: f32, farbe: Color32, breite: f32, zeilen: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::proportional(groesse), color: farbe, ..Default::default() });
    job.wrap.max_width = breite.max(1.0);
    job.wrap.max_rows = zeilen;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// 3:07 oder 1:02:07
fn zeit(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Welcher Rand liegt unter dem Zeiger?
fn richtung(fenster: Rect, p: Pos2) -> Option<ResizeDirection> {
    let (l, r) = (p.x - fenster.left(), fenster.right() - p.x);
    let (o, u) = (p.y - fenster.top(), fenster.bottom() - p.y);
    let nah = |a: f32, b: f32| a < ECKE && b < ECKE && (a < RAND || b < RAND);
    Some(if nah(l, o) {
        ResizeDirection::NorthWest
    } else if nah(r, o) {
        ResizeDirection::NorthEast
    } else if nah(l, u) {
        ResizeDirection::SouthWest
    } else if nah(r, u) {
        ResizeDirection::SouthEast
    } else if l < RAND {
        ResizeDirection::West
    } else if r < RAND {
        ResizeDirection::East
    } else if o < RAND {
        ResizeDirection::North
    } else if u < RAND {
        ResizeDirection::South
    } else {
        return None;
    })
}

fn zeiger_fuer(r: ResizeDirection) -> CursorIcon {
    match r {
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
        ResizeDirection::West | ResizeDirection::East => CursorIcon::ResizeHorizontal,
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
    }
}

/// Fenster-Handle für das eigene Verschieben
#[cfg(windows)]
fn hwnd(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default().with_title(APP_NAME).with_inner_size([380.0, 110.0]).with_min_inner_size(MIN_GROESSE);
    if !umgebung::eingebettet() {
        // Allein gestartet: rahmenloses Overlay, immer im Vordergrund.
        // Unter Windows nicht "resizable" und ohne Maximieren: Größe und Position regelt das Overlay selbst,
        // so kann Windows es weder andocken noch auf Vollbild ziehen.
        viewport = viewport
            .with_decorations(false)
            .with_resizable(cfg!(not(windows)))
            .with_maximize_button(false)
            .with_minimize_button(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            // Unter Windows nur im Infobereich, nicht in der Taskleiste
            .with_taskbar(cfg!(not(windows)));
    }
    // Aus dem Autostart: unsichtbar starten, wenn das Overlay YouTube Music folgt
    #[cfg(windows)]
    let hintergrund = std::env::args().any(|a| a == system::HINTERGRUND);
    #[cfg(windows)]
    let start = {
        let einstellungen = einstellungen::Einstellungen::laden();
        let versteckt = hintergrund && einstellungen.mit_youtube_music;
        tray::Start { einstellungen, versteckt }
    };
    // Läuft es schon, dessen Fenster zeigen statt ein zweites Overlay zu öffnen
    #[cfg(windows)]
    if !umgebung::eingebettet() && !fenster::erste_instanz(APP_NAME, !hintergrund) {
        return Ok(());
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    // Statt eframe::run_native: allein gleich, in der Umgebung als Tab
    umgebung::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            Ok(Box::new(Overlay::new(
                cc,
                #[cfg(windows)]
                start,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeit_format() {
        assert_eq!(zeit(Duration::from_secs(7)), "0:07");
        assert_eq!(zeit(Duration::from_secs(187)), "3:07");
        assert_eq!(zeit(Duration::from_secs(3727)), "1:02:07");
    }

    #[test]
    fn raender() {
        let f = Rect::from_min_size(Pos2::ZERO, vec2(300.0, 100.0));
        assert!(richtung(f, pos2(150.0, 50.0)).is_none());
        assert!(matches!(richtung(f, pos2(2.0, 50.0)), Some(ResizeDirection::West)));
        assert!(matches!(richtung(f, pos2(298.0, 98.0)), Some(ResizeDirection::SouthEast)));
        assert!(matches!(richtung(f, pos2(10.0, 2.0)), Some(ResizeDirection::NorthWest)));
        assert!(matches!(richtung(f, pos2(150.0, 99.0)), Some(ResizeDirection::South)));
    }
}
