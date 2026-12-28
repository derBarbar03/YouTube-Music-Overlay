//! Einstellungen als kleine Textdatei im Benutzerordner, unter Windows
//! `%APPDATA%\YouTube Music Overlay\einstellungen.txt`.
//! Der Autostart steht nicht hier, sondern direkt in der Registry.
// Ohne Windows nur in den Tests genutzt
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Einstellungen {
    /// Overlay einblenden, sobald das Fenster von YouTube Music aufgeht, und ausblenden, wenn es zugeht
    pub mit_youtube_music: bool,
}

const MIT_YOUTUBE_MUSIC: &str = "mit_youtube_music";

impl Einstellungen {
    pub fn laden() -> Einstellungen {
        pfad().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Einstellungen::lesen(&t)).unwrap_or_default()
    }

    pub fn speichern(&self) {
        let Some(p) = pfad() else { return };
        if let Some(ordner) = p.parent() {
            let _ = std::fs::create_dir_all(ordner);
        }
        let _ = std::fs::write(p, self.text());
    }

    fn lesen(text: &str) -> Einstellungen {
        let mut e = Einstellungen::default();
        for zeile in text.lines() {
            let Some((schluessel, wert)) = zeile.split_once('=') else { continue };
            if schluessel.trim() == MIT_YOUTUBE_MUSIC {
                e.mit_youtube_music = wert.trim() == "ja";
            }
        }
        e
    }

    fn text(&self) -> String {
        format!("{MIT_YOUTUBE_MUSIC} = {}\n", if self.mit_youtube_music { "ja" } else { "nein" })
    }
}

fn pfad() -> Option<PathBuf> {
    let basis = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?
    };
    Some(basis.join(crate::APP_NAME).join("einstellungen.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        for mit in [true, false] {
            let e = Einstellungen { mit_youtube_music: mit };
            assert_eq!(Einstellungen::lesen(&e.text()), e);
        }
    }

    #[test]
    fn unbekanntes_wird_ignoriert() {
        let e = Einstellungen::lesen("quatsch\nanderes = ja\n mit_youtube_music = ja \n");
        assert!(e.mit_youtube_music);
        assert_eq!(Einstellungen::lesen(""), Einstellungen::default());
    }
}
