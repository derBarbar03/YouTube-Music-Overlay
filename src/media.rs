//! Aktuelles Lied über die Windows-Mediensteuerung (SMTC).
//!
//! Chrome und Edge melden jede Wiedergabe mit Media Session an Windows, auch die
//! installierte YouTube-Music-App. Ein Hintergrund-Thread fragt den Stand alle
//! 300 ms ab und nimmt Befehle wie Wiedergabe/Pause entgegen.

use eframe::egui::{self, ColorImage};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So oft wird der Stand abgefragt
const TAKT: Duration = Duration::from_millis(300);

#[derive(Clone)]
pub struct Wiedergabe {
    pub titel: String,
    pub kuenstler: String,
    pub album: String,
    pub spielt: bool,
    /// Position zum Zeitpunkt `stand`
    pub position: Duration,
    /// Länge des Lieds, `None` wenn die Quelle keine meldet
    pub dauer: Option<Duration>,
    pub stand: Instant,
    pub cover: Option<Cover>,
}

#[derive(Clone)]
pub struct Cover {
    /// Wechselt mit jedem neuen Bild
    pub id: u64,
    pub bild: Arc<ColorImage>,
}

impl Wiedergabe {
    /// Position jetzt, beim Abspielen fortgeschrieben seit der letzten Abfrage
    pub fn position_jetzt(&self) -> Duration {
        let p = if self.spielt { self.position + self.stand.elapsed() } else { self.position };
        match self.dauer {
            Some(d) => p.min(d),
            None => p,
        }
    }

    /// Anteil 0 bis 1, wenn die Länge bekannt ist
    pub fn fortschritt(&self) -> Option<f32> {
        let d = self.dauer?.as_secs_f32();
        (d > 0.0).then(|| (self.position_jetzt().as_secs_f32() / d).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Befehl {
    WiedergabePause,
    Weiter,
    Zurueck,
}

pub struct Medien {
    zustand: Arc<Mutex<Option<Wiedergabe>>>,
    befehle: Sender<Befehl>,
}

impl Medien {
    /// Startet den Hintergrund-Thread. `ctx` wird bei jeder Änderung neu gezeichnet.
    pub fn starten(ctx: egui::Context) -> Medien {
        let zustand = Arc::new(Mutex::new(None));
        let (befehle, empfang) = mpsc::channel();
        let z = zustand.clone();
        std::thread::Builder::new()
            .name("medien".into())
            .spawn(move || quelle::laufen(z, empfang, ctx))
            .expect("Thread für Medien");
        Medien { zustand, befehle }
    }

    pub fn jetzt(&self) -> Option<Wiedergabe> {
        self.zustand.lock().ok()?.clone()
    }

    pub fn senden(&self, b: Befehl) {
        let _ = self.befehle.send(b);
    }
}

/// Bilddaten aus der Quelle in ein egui-Bild
#[cfg_attr(not(windows), allow(dead_code))]
fn bild_lesen(daten: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(daten).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    (w > 0 && h > 0).then(|| ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()))
}

/// Gleicher Stand wie vorher? Dann muss nicht neu gezeichnet werden.
fn gleich(a: &Option<Wiedergabe>, b: &Option<Wiedergabe>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let pos = a.position_jetzt().abs_diff(b.position_jetzt()) < Duration::from_millis(1500);
            a.titel == b.titel
                && a.kuenstler == b.kuenstler
                && a.album == b.album
                && a.spielt == b.spielt
                && a.dauer == b.dauer
                && a.cover.as_ref().map(|c| c.id) == b.cover.as_ref().map(|c| c.id)
                && pos
        }
        _ => false,
    }
}

/// Neuen Stand ablegen und nur bei Änderung neu zeichnen
fn melden(zustand: &Mutex<Option<Wiedergabe>>, neu: Option<Wiedergabe>, ctx: &egui::Context) {
    let Ok(mut z) = zustand.lock() else { return };
    if !gleich(&z, &neu) {
        *z = neu;
        ctx.request_repaint();
    } else if let (Some(alt), Some(neu)) = (z.as_mut(), neu) {
        // Position still nachführen, ohne neu zu zeichnen
        alt.position = neu.position;
        alt.stand = neu.stand;
    }
}

#[cfg(windows)]
mod quelle {
    use super::*;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Sitzung, GlobalSystemMediaTransportControlsSessionManager as Verwaltung,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::DataReader;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    /// App-ID der YouTube-Music-PWA in Chrome und Edge, steckt in der AppUserModelId der Sitzung
    const YTM_APP_ID: &str = "cinhimbnkkaeohfgghhklpknlkffjgod";
    /// Abstand Windows-Zeit 1601 zu Unix-Zeit 1970 in 100-ns-Schritten
    const EPOCHE_1601: i64 = 116_444_736_000_000_000;

    struct CoverStand {
        /// Prüfsumme der Bilddaten des angezeigten Covers
        pruefsumme: u64,
        /// Abfragen in Folge ohne Bild
        fehler: u32,
        cover: Option<Cover>,
    }

    pub fn laufen(zustand: Arc<Mutex<Option<Wiedergabe>>>, befehle: Receiver<Befehl>, ctx: egui::Context) {
        // WinRT im Hintergrund-Thread: Multithreaded Apartment, damit .join() blockieren darf
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let mut verwaltung: Option<Verwaltung> = None;
        let mut cover = CoverStand { pruefsumme: 0, fehler: 0, cover: None };
        let mut naechste_id = 1u64;
        let mut befehl: Option<Befehl> = None;
        loop {
            if verwaltung.is_none() {
                verwaltung = Verwaltung::RequestAsync().and_then(|op| op.join()).ok();
            }
            let sitzung = verwaltung.as_ref().and_then(waehlen);
            if let (Some(b), Some(s)) = (befehl.take(), sitzung.as_ref()) {
                ausfuehren(s, b);
            }
            let neu = sitzung.as_ref().and_then(|s| lesen(s, &mut cover, &mut naechste_id));
            melden(&zustand, neu, &ctx);
            match befehle.recv_timeout(TAKT) {
                Ok(b) => befehl = Some(b),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// YouTube Music bevorzugen, sonst die Sitzung, die Windows gerade als aktuell führt
    fn waehlen(v: &Verwaltung) -> Option<Sitzung> {
        let mut beste: Option<(u8, Sitzung)> = None;
        if let Ok(alle) = v.GetSessions() {
            for s in alle {
                let id = s.SourceAppUserModelId().map(|h| h.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !(id.contains(YTM_APP_ID) || id.contains("youtube")) {
                    continue;
                }
                let spielt = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false);
                let punkte = if spielt { 2 } else { 1 };
                if beste.as_ref().is_none_or(|(p, _)| punkte > *p) {
                    beste = Some((punkte, s));
                }
            }
        }
        beste.map(|(_, s)| s).or_else(|| v.GetCurrentSession().ok())
    }

    fn ausfuehren(s: &Sitzung, b: Befehl) {
        let op = match b {
            Befehl::WiedergabePause => s.TryTogglePlayPauseAsync(),
            Befehl::Weiter => s.TrySkipNextAsync(),
            Befehl::Zurueck => s.TrySkipPreviousAsync(),
        };
        let _ = op.and_then(|op| op.join());
    }

    fn lesen(s: &Sitzung, cover: &mut CoverStand, naechste_id: &mut u64) -> Option<Wiedergabe> {
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let titel = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
        if titel.trim().is_empty() {
            return None;
        }
        let kuenstler = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
        let album = props.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default();
        let spielt = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false);

        // Cover bei jeder Abfrage lesen, neu dekodiert wird nur bei anderen Daten.
        // Chrome meldet oft zuerst den neuen Titel und tauscht das Bild erst danach.
        match cover_daten(&props) {
            Some(daten) => {
                cover.fehler = 0;
                let summe = pruefsumme(&daten);
                if summe != cover.pruefsumme {
                    if let Some(bild) = bild_lesen(&daten) {
                        cover.pruefsumme = summe;
                        cover.cover = Some(Cover { id: *naechste_id, bild: Arc::new(bild) });
                        *naechste_id += 1;
                    }
                }
            }
            None => {
                // Lied ohne Cover: altes Bild nach etwa einer Sekunde entfernen
                cover.fehler += 1;
                if cover.fehler >= 4 {
                    cover.pruefsumme = 0;
                    cover.cover = None;
                }
            }
        }

        let (position, dauer) = zeitleiste(s, spielt);
        Some(Wiedergabe { titel, kuenstler, album, spielt, position, dauer, stand: Instant::now(), cover: cover.cover.clone() })
    }

    fn cover_daten(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
        let strom = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        let groesse = u32::try_from(strom.Size().ok()?).ok().filter(|g| *g > 0)?;
        let leser = DataReader::CreateDataReader(&strom).ok()?;
        let geladen = leser.LoadAsync(groesse).ok()?.join().ok()?;
        let mut daten = vec![0u8; geladen as usize];
        leser.ReadBytes(&mut daten).ok()?;
        Some(daten)
    }

    fn pruefsumme(daten: &[u8]) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        daten.hash(&mut h);
        h.finish()
    }

    /// Position und Länge. Windows meldet die Position zum Zeitpunkt der letzten Aktualisierung,
    /// beim Abspielen wird bis jetzt fortgeschrieben.
    fn zeitleiste(s: &Sitzung, spielt: bool) -> (Duration, Option<Duration>) {
        let Ok(t) = s.GetTimelineProperties() else { return (Duration::ZERO, None) };
        let ticks = |d: i64| Duration::from_nanos(d.max(0) as u64 * 100);
        let ende = t.EndTime().map(|e| e.duration).unwrap_or(0) - t.StartTime().map(|s| s.duration).unwrap_or(0);
        let dauer = (ende > 0).then(|| ticks(ende));
        let mut pos = ticks(t.Position().map(|p| p.duration).unwrap_or(0));
        if spielt {
            if let Ok(zuletzt) = t.LastUpdatedTime() {
                let jetzt = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as i64 / 100 + EPOCHE_1601)
                    .unwrap_or(0);
                let alter = jetzt - zuletzt.universal_time;
                // Unplausible Zeitstempel ignorieren
                if zuletzt.universal_time > 0 && alter > 0 && alter < 24 * 3600 * 10_000_000 {
                    pos += ticks(alter);
                }
            }
        }
        if let Some(d) = dauer {
            pos = pos.min(d);
        }
        (pos, dauer)
    }
}

/// Ohne Windows: Beispieldaten, damit sich die Oberfläche entwickeln und prüfen lässt.
#[cfg(not(windows))]
mod quelle {
    use super::*;

    const LIEDER: [(&str, &str, &str, u64); 3] = [
        ("Nachtfahrt über die Autobahn", "Die Beispielband", "Lange Wege", 225),
        ("Kurz", "Solo", "Single", 140),
        ("Ein sehr langer Liedtitel, der garantiert nicht in eine Zeile passt", "Feat. viele Künstler", "Album", 312),
    ];

    fn beispielcover(n: usize) -> ColorImage {
        let farben = [[202u8, 80, 16], [38, 153, 255], [6, 227, 157]];
        let [r, g, b] = farben[n % farben.len()];
        let s = 256;
        let mut px = Vec::with_capacity(s * s * 4);
        for y in 0..s {
            for x in 0..s {
                let t = (x + y) as f32 / (2 * s) as f32;
                let f = |c: u8| (c as f32 * (1.0 - t) + 18.0 * t) as u8;
                px.extend_from_slice(&[f(r), f(g), f(b), 255]);
            }
        }
        ColorImage::from_rgba_unmultiplied([s, s], &px)
    }

    pub fn laufen(zustand: Arc<Mutex<Option<Wiedergabe>>>, befehle: Receiver<Befehl>, ctx: egui::Context) {
        let mut n = 0usize;
        let mut spielt = true;
        let mut position = Duration::from_secs(83);
        let mut stand = Instant::now();
        let mut cover = Cover { id: 1, bild: Arc::new(beispielcover(0)) };
        loop {
            let (titel, kuenstler, album, laenge) = LIEDER[n % LIEDER.len()];
            let w = Wiedergabe {
                titel: titel.into(),
                kuenstler: kuenstler.into(),
                album: album.into(),
                spielt,
                position,
                dauer: Some(Duration::from_secs(laenge)),
                stand,
                cover: Some(cover.clone()),
            };
            melden(&zustand, Some(w.clone()), &ctx);
            let wechsel = |n: usize| (Duration::ZERO, Instant::now(), Cover { id: n as u64 + 1, bild: Arc::new(beispielcover(n)) });
            match befehle.recv_timeout(TAKT) {
                Ok(Befehl::WiedergabePause) => {
                    position = w.position_jetzt();
                    stand = Instant::now();
                    spielt = !spielt;
                }
                Ok(Befehl::Weiter) => {
                    n += 1;
                    (position, stand, cover) = wechsel(n);
                }
                Ok(Befehl::Zurueck) => {
                    n = n.checked_sub(1).unwrap_or(LIEDER.len() - 1);
                    (position, stand, cover) = wechsel(n);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(spielt: bool, pos: u64, dauer: Option<u64>) -> Wiedergabe {
        Wiedergabe {
            titel: "T".into(),
            kuenstler: "K".into(),
            album: String::new(),
            spielt,
            position: Duration::from_secs(pos),
            dauer: dauer.map(Duration::from_secs),
            stand: Instant::now(),
            cover: None,
        }
    }

    #[test]
    fn fortschritt_begrenzt() {
        assert_eq!(probe(false, 50, Some(100)).fortschritt(), Some(0.5));
        assert_eq!(probe(false, 150, Some(100)).fortschritt(), Some(1.0));
        assert_eq!(probe(false, 10, None).fortschritt(), None);
        assert_eq!(probe(false, 10, Some(0)).fortschritt(), None);
    }

    #[test]
    fn gleich_erkennt_wechsel() {
        let a = Some(probe(true, 10, Some(100)));
        assert!(gleich(&a, &a.clone()));
        let mut b = a.clone();
        b.as_mut().unwrap().titel = "Anders".into();
        assert!(!gleich(&a, &b));
        assert!(!gleich(&a, &None));
    }

    #[test]
    fn png_wird_gelesen() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let bild = bild_lesen(&png).unwrap();
        assert_eq!(bild.resolution(), [3, 2]);
    }
}
