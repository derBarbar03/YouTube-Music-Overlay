//! Symbol für den Infobereich: Kreis im Akzent mit schwarzem Rand und weißem Wiedergabe-Dreieck, geglättet.
// Ohne Windows nur in den Tests genutzt
#![cfg_attr(not(windows), allow(dead_code))]

use eframe::egui::Color32;

/// Pixel des Symbols als RGBA. Außen 2 px schwarzer Rand, damit es auf hellen und dunklen Leisten sichtbar ist.
pub fn pixel(n: usize, akzent: Color32) -> Vec<u8> {
    const PROBEN: usize = 4;
    let s = n as f32 / 32.0;
    let (mitte, aussen, innen) = (16.0 * s, 15.5 * s, 13.5 * s);
    let im_dreieck = |x: f32, y: f32| {
        let (a, b, c) = ((12.5 * s, 10.0 * s), (12.5 * s, 22.0 * s), (22.5 * s, 16.0 * s));
        let seite = |p: (f32, f32), q: (f32, f32)| (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0);
        let (s1, s2, s3) = (seite(a, b), seite(b, c), seite(c, a));
        (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0)
    };
    let mut rgba = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let (mut summe, mut treffer) = ([0u32; 3], 0u32);
            for sy in 0..PROBEN {
                for sx in 0..PROBEN {
                    let px = x as f32 + (sx as f32 + 0.5) / PROBEN as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / PROBEN as f32;
                    let d = ((px - mitte).powi(2) + (py - mitte).powi(2)).sqrt();
                    let farbe = if d > aussen {
                        continue;
                    } else if d > innen {
                        Color32::BLACK
                    } else if im_dreieck(px, py) {
                        Color32::WHITE
                    } else {
                        akzent
                    };
                    summe[0] += farbe.r() as u32;
                    summe[1] += farbe.g() as u32;
                    summe[2] += farbe.b() as u32;
                    treffer += 1;
                }
            }
            if treffer == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let alpha = (treffer * 255 / (PROBEN * PROBEN) as u32) as u8;
                rgba.extend_from_slice(&[(summe[0] / treffer) as u8, (summe[1] / treffer) as u8, (summe[2] / treffer) as u8, alpha]);
            }
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(b: &[u8], n: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * n + x) * 4;
        [b[i], b[i + 1], b[i + 2], b[i + 3]]
    }

    #[test]
    fn rand_schwarz_mitte_weiss_ecke_leer() {
        let akzent = Color32::from_rgb(0xca, 0x50, 0x10);
        let b = pixel(32, akzent);
        assert_eq!(b.len(), 32 * 32 * 4);
        assert_eq!(px(&b, 32, 0, 0)[3], 0);
        assert_eq!(px(&b, 32, 16, 1), [0, 0, 0, 255]);
        assert_eq!(px(&b, 32, 16, 16), [255, 255, 255, 255]);
        assert_eq!(px(&b, 32, 7, 16), [0xca, 0x50, 0x10, 255]);
    }

    /// Vorschau als PNG: SYMBOL_VORSCHAU=/pfad.png cargo test vorschau -- --ignored
    #[test]
    #[ignore]
    fn vorschau() {
        let Some(ziel) = std::env::var_os("SYMBOL_VORSCHAU") else { return };
        let b = pixel(32, Color32::from_rgb(0xca, 0x50, 0x10));
        image::RgbaImage::from_raw(32, 32, b).unwrap().save(ziel).unwrap();
    }
}
