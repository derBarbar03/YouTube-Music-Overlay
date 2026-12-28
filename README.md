# YouTube Music Overlay

Kleines Fenster, immer im Vordergrund, das das aktuelle Lied der YouTube-Music-App zeigt: Cover, Titel, Künstler · Album, Zeit und Fortschritt.

- **Verschieben**: irgendwo ins Fenster klicken und ziehen. Kein Andocken, kein Vollbild, das Fenster bleibt ganz auf dem Bildschirm und springt an nahe Ränder
- **Größe**: an Rändern oder Ecken ziehen, der Inhalt skaliert mit
- **Steuerung**: Maus über das Cover, dann Zurück, Wiedergabe/Pause, Weiter
- **Tray**: kein Eintrag in der Taskleiste, nur ein Symbol im Infobereich. Linksklick blendet ein und aus, Rechtsklick öffnet das Menü mit Einstellungen und Beenden
- **Ausblenden**: × oben rechts, erscheint bei Hover
- Ein zweiter Start öffnet kein zweites Overlay, sondern zeigt das laufende
- Position und Größe bleiben beim nächsten Start erhalten

## Einstellungen

Rechtsklick auf das Symbol im Infobereich, dann *Einstellungen*:

- **Mit Windows starten**: startet das Overlay bei der Anmeldung
- **Mit YouTube Music öffnen und schließen**: Overlay und Symbol erscheinen, sobald das Fenster von YouTube Music aufgeht, und verschwinden, wenn es zugeht

Beides zusammen: Das Overlay wartet unsichtbar im Hintergrund und ist nur da, solange YouTube Music offen ist. Gespeichert in `%APPDATA%\YouTube Music Overlay`, der Autostart in der Registry unter `HKCU\…\Run`.

## Woher kommt das Lied?

Chrome und Edge melden die Wiedergabe der installierten YouTube-Music-App an die Windows-Mediensteuerung, dieselbe Quelle wie das Medien-Popup bei den Lautstärketasten. Das Overlay liest sie dort aus. Keine Erweiterung, kein Login.

Laufen mehrere Quellen, wird YouTube Music bevorzugt. Wird es nicht erkannt, zeigt das Overlay die Quelle, die Windows gerade als aktuell führt.

## Installieren

Die exe baut GitHub Actions bei jedem Push:

- Standard-Branch: Release `build-<Nummer>` unter *Releases*
- andere Branches: Artefakt `youtube-music-overlay-windows` im jeweiligen Lauf unter *Actions*

exe herunterladen und starten. Windows 10 oder 11.

## App-Umgebung

Läuft auch in der [App-Umgebung](https://github.com/derBarbar03/Rust-App-Umgebung). Als Tab gibt es kein „immer im Vordergrund", deshalb als eigenes Fenster starten lassen, mit `app.toml` im Unterordner der App:

```toml
exe = "youtube-music-overlay.exe"
einbetten = false
```

## Bauen

```bash
cargo build --release
```

Unter Linux zeigt das Programm Beispieldaten, damit sich die Oberfläche ohne Windows prüfen lässt.
