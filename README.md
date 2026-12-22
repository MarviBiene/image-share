# Image Share

Sharing Images made easy

Mit **Image Share** wählst du auf KDE Plasma einen Bildschirmbereich aus und teilst ihn über deinen eigenen Server. Die Rust-App lädt das PNG per SFTP hoch und kopiert den HTTPS-Link in die Zwischenablage.

**0.1.0 · Testversion für Debian 13 mit KDE Plasma 6.** Die App nutzt GTK 4 für die Oberfläche, KDE Spectacle für die Auswahl, OpenSSH für SFTP und Klipper für die Zwischenablage. Ein Editor und ein eigener Webserver sind nicht enthalten.

## Installation

Wenn du das Debian-Paket bereits hast, öffne das Terminal im Downloadordner und installiere es mit APT. APT löst die benötigten Laufzeitabhängigkeiten auf.

```sh
sudo apt install ./image-share_0.1.0_amd64.deb
```

## Einrichten

1. Richte auf deinem Server ein Verzeichnis ein, das per SFTP beschreibbar ist und das dein Webserver über HTTPS ausliefert. Verwende möglichst einen eigenen Benutzer mit Zugriff nur auf das Uploadverzeichnis. Deaktiviere Verzeichnisauflistung und Skriptausführung für diesen Ordner.
2. Prüfe den Zugang einmal mit `sftp bilder@server.example.org`. Vergleiche den Fingerabdruck des Servers vor dem Bestätigen über einen unabhängigen Weg. Für den automatischen Upload muss die Anmeldung ohne Passwortdialog funktionieren, etwa mit einem Schlüssel im SSH-Agent. Für abweichende Ports oder Schlüssel nutze einen Host-Alias in `~/.ssh/config`.
3. Öffne **Image Share** im Anwendungsmenü. Die folgenden Werte sind Beispiele.

| Feld | Beispiel | Bedeutung |
| --- | --- | --- |
| SFTP-Ziel | `bilder@server.example.org` | Benutzer und Host oder SSH-Alias |
| Ordner auf dem Server | `/uploads` | Pfad innerhalb der SFTP-Sitzung, auch relativ möglich |
| Öffentliche HTTPS-Adresse | `https://img.example.org/i/` | Webadresse desselben Ordners ohne Dateinamen |

4. Wähle **Verbindung testen** und **Speichern**. Der Test wechselt nur in den SFTP-Ordner. Er prüft weder Schreibrechte noch Webserver.
5. Wähle **Bereich aufnehmen**, markiere einen unkritischen Ausschnitt und bestätige die Vorschau. Füge den Link im Browser ein und prüfe das Ergebnis. Falls der Browser 403 oder 404 meldet, prüfe die Zuordnung zwischen SFTP-Ordner, HTTPS-Adresse und Leserechten.

## Tastenkürzel

Lege in den KDE-Systemeinstellungen unter **Kurzbefehle** einen Befehl für `image-share --capture` an. Wähle eine freie Tastenkombination, zum Beispiel **Strg + Umschalt + Druck**. Der Kurzbefehl verwendet die zuletzt gespeicherten Einstellungen.

Mit **Sofort hochladen** entfällt nach der Bereichsauswahl die zusätzliche Vorschau. Die Option ist anfangs ausgeschaltet. Ist Klipper nicht erreichbar, zeigt die App den Link zum Kopieren an. Ein Klick auf das Kopiersymbol übernimmt ihn erneut.

## Datenschutz und Grenzen

- Die App legt Einstellungen unter `$XDG_CONFIG_HOME/image-share/settings.ini` ab, standardmäßig in `~/.config/image-share/`. Sie speichert keine SSH-Passwörter oder Schlüssel. OpenSSH lehnt unbekannte oder geänderte Hostschlüssel ab.
- Die Aufnahme liegt während des Vorgangs in einem eigenen temporären Verzeichnis mit Modus 0700 und wird bei regulärer Rückkehr auch im Fehlerfall entfernt. Ein harter Prozessabbruch kann Dateien zurücklassen. KDE kann abhängig von deinen Einstellungen einen Verlauf führen.
- Der Name enthält 128 zufällige Bits. Wer den öffentlichen Link kennt, kann das Bild öffnen. Auch Zwischenablageverlauf und Serverprotokolle können die URL enthalten. Für vertrauliche Aufnahmen brauchst du Zugriffsschutz auf dem Server.
- Der SFTP-Server muss Dateien anlegen und umbenennen können. Die App lädt zuerst unter einem temporären Namen hoch. Bei einem Abbruch können dort versteckte `.part`-Dateien liegen bleiben. Eine automatische Löschung auf dem Server gibt es nicht.
- Version 0.1 unterstützt einfache ASCII-Pfade und DNS-Namen oder IPv4. Für IPv6 nutze einen SSH-Alias und für die Webadresse einen DNS-Namen.

## Selbst bauen und prüfen

Auf Debian 13 mit den Paketquellen von Debian im Projektordner ausführen. Python wird ausschließlich zum Paketbau benötigt.

```sh
sudo apt install build-essential pkg-config libgtk-4-dev rustc cargo rustfmt rust-clippy openssh-client openssh-sftp-server python3 dpkg
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release -- --include-ignored
python3 packaging/deb.py
```

Das Paket liegt danach unter `dist/`. Der lokale Integrationstest startet den OpenSSH-SFTP-Server mit direkter Ein-/Ausgabe, ohne Netzwerk oder Benutzerkonto. Der Test deckt die Dateiübertragung, den Link und einen fehlenden Zielordner ab. Für einen Desktop-Test unter Plasma zusätzlich Auswahl, Abbruch, Vorschau, Sofort-Upload und Einfügen nach Ende der App ausprobieren.

## Lizenz

GNU GPL Version 3. Siehe [LICENSE](LICENSE). Die Lizenzen der eingebundenen Rust-Bibliotheken liegen im Paket unter `/usr/share/doc/image-share/THIRD-PARTY`.
