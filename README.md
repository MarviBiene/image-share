# Image Share

Sharing Images made easy

**0.3.0 · Testversion für Debian 13 und KDE Plasma 6**

Image Share speichert Bildschirmfotos lokal, lässt dich direkt darauf zeichnen und kann die fertigen Bilder per SFTP teilen. Du kannst direkt starten, auch ohne Server. Die Rust-App verwendet GTK 4, Cairo, KDE Spectacle und OpenSSH.

## Installation

Öffne das Terminal im Ordner mit dem Debian-Paket und führe den folgenden Befehl aus. APT installiert auch die benötigten Systemkomponenten.

```sh
sudo apt install ./image-share_0.3.0_amd64.deb
```

Starte **Image Share** im Anwendungsmenü. Die Installation aktualisiert auch die Versionen 0.1.0 und 0.2.0. Wenn das Programm noch offen ist, schließe es vor dem Update. Beim Laden der alten Einstellungen bleiben Server und Sofort-Upload erhalten. Überprüfe diese Option vor der ersten Aufnahme.

## Aufnehmen und bearbeiten

1. Wähle in der Seitenleiste **Bereich** oder **Vollbild**. Die Auswahl erfolgt über KDE Spectacle.
2. Image Share sichert jede neue Aufnahme sofort unter `Screenshots` im persönlichen Bilderordner, meist `~/Bilder/Screenshots`. Über **Screenshot-Ordner** öffnest du das Verzeichnis. Im **Verlauf** findest du die von Image Share angelegten PNG-Dateien mit Vorschau.
3. Im Editor kannst du mit gedrückter linker Maustaste zeichnen oder Rechtecke aufziehen. Mit **1∶1** prüfst du Details in Originalgröße.
4. **Speichern** übernimmt die Änderungen in die lokale Datei. **Hochladen** speichert sie ebenfalls und überträgt anschließend das fertige Bild an den aktiven Dienst. Ohne aktives Profil öffnen sich die Einstellungen. Klicke nach dem Einrichten erneut auf **Hochladen**.

| Werkzeug | Funktion |
| --- | --- |
| Stift | Mit sechs Farben und einer Breite von 1 bis 60 Pixeln zeichnen |
| Schwärzen | Den markierten Bereich vollständig schwarz ausfüllen |
| Weiß abdecken | Den markierten Bereich vollständig weiß ausfüllen |
| Strg+Z / Strg+Y | Bearbeitungsschritte bis zum Speichern zurücknehmen oder wiederholen |
| Strg+S | Änderungen lokal speichern |

**Vor dem Teilen vertraulicher Inhalte** solltest du den Sofort-Upload ausschalten und die Abdeckung kontrollieren. Beim Speichern werden die markierten Pixel ersetzt. Die hochgeladene PNG-Datei enthält keine rückgängig zu machenden Ebenen. Die ursprüngliche Aufnahme liegt bis zum Speichern unzensiert im lokalen Ordner. Sicherungen, Synchronisierung und bereits hochgeladene Dateien können frühere Fassungen enthalten. Eine nachträgliche Bearbeitung verändert keinen früheren Upload.

## Optional einen Upload-Dienst hinzufügen

Image Share unterstützt mehrere SFTP-Profile. Der Server muss einen beschreibbaren Ordner per HTTPS bereitstellen. Empfehlenswert sind ein eigenes Upload-Konto und ein Webverzeichnis ohne Verzeichnisauflistung oder Skriptausführung.

1. Prüfe bei einem neuen Server den Hostschlüssel einmalig mit `sftp bilder@server.example.org`, bei abweichendem Port beispielsweise mit `sftp -P 2222 bilder@server.example.org`. Vergleiche den Fingerabdruck über einen unabhängigen Weg, bevor du ihn bestätigst. Unbekannte oder geänderte Schlüssel lehnt die App ab.
2. Öffne **Einstellungen** und wähle in der Auswahlliste **SFTP-Dienst hinzufügen**. Die Werte unten sind Beispiele.
3. Klicke auf **Schreibtest starten**. Der Test verwendet die aktuellen Eingaben im Formular, auch vor dem Speichern.
4. Wähle **Speichern und aktivieren**. Für einen Wechsel wähle das gewünschte Profil und aktiviere es. **Nur lokal speichern** deaktiviert den Upload und behält die gespeicherten Profile. **Dienst entfernen** entfernt das ausgewählte Profil aus der App. Die Bilder auf dem Server bleiben erhalten.

| Feld | Beispiel oder Auswahl |
| --- | --- |
| Benutzer und Server | `bilder@server.example.org` oder ein Alias aus `~/.ssh/config` |
| Port | Leer für die OpenSSH-Vorgabe oder z. B. `2222` |
| Anmeldung | **Passwort im KDE-Dialog** oder **SSH-Schlüssel / Agent** |
| Privater SSH-Schlüssel | Optional über **Durchsuchen …** wählen oder einen Pfad wie `~/.ssh/bilder` eingeben |
| SFTP-Ordner | `/uploads` aus Sicht der SFTP-Sitzung |
| Öffentliche HTTPS-Adresse | `https://img.example.org/i/` für denselben Ordner |

Im Passwortmodus öffnet OpenSSH beim Test oder Upload den KDE-Passwortdialog über KSSHAskPass. Der Server muss die SSH-Anmeldemethode `password` erlauben. Im Passwortmodus wird kein Schlüsselpfad übergeben.

### SSH-Schlüssel auswählen

Wähle **SSH-Schlüssel / Agent** und klicke auf **Durchsuchen …**. Der Dialog öffnet nach Möglichkeit `~/.ssh` oder die zuletzt ausgewählte Datei. Wähle die private Schlüsseldatei ohne die Endung `.pub`. Im Profil steht nur der Pfad. Die App kopiert das Schlüsselmaterial nicht. Bei einer verschlüsselten Schlüsseldatei kann OpenSSH die Passphrase über KSSHAskPass erfragen.

Image Share übergibt den gewählten Pfad mit `-i` und setzt `IdentitiesOnly=yes`. Weitere explizite `IdentityFile`-Einträge in deiner SSH-Konfiguration können ebenfalls berücksichtigt werden. Ein erfolgreicher Test bestätigt den Zugriff auf das Ziel. Er identifiziert nicht den vom Server akzeptierten Schlüssel. Mit dem Löschsymbol im Eingabefeld kehrst du zur automatischen Auswahl über OpenSSH und den SSH-Agent zurück. In diesem Modus muss der Zugang ohne Rückfrage funktionieren.

### Was prüft der Schreibtest?

Die App erzeugt ein zufällig gefärbtes PNG mit 2 × 2 Pixeln. Sie legt es wie beim normalen Upload zunächst als versteckte `.part`-Datei im Zielordner ab und benennt es um. Anschließend lädt sie das PNG zurück und entfernt es auf dem Server. Der Test ist nur erfolgreich, wenn das zurückgelesene Bild bytegenau mit dem ursprünglichen Testbild übereinstimmt und der Server die Löschung bestätigt. Die Zwischenablage bleibt unverändert.

Der Test benötigt zusätzlich zum normalen Upload Lese- und Löschrechte. Bei einem Verbindungsabbruch oder fehlenden Rechten können Reste im Zielordner bleiben. Die Fehlermeldung nennt gegebenenfalls die zu prüfenden Dateinamen. Die Erreichbarkeit über HTTPS ist ein separater Schritt. Öffne dafür den Link eines unkritischen Probe-Uploads im Browser.

Bei neuen Profilen ist **Nach der Aufnahme sofort hochladen** ausgeschaltet. Schaltest du die Option ein, geht jede neue Aufnahme nach dem lokalen Speichern unbearbeitet an den Server. Bilder aus dem Verlauf werden nur auf ausdrücklichen Klick hochgeladen.

## Tastenkürzel und Links

Lege in KDE unter **Kurzbefehle** einen Befehl für `image-share --capture` an. Dafür kannst du eine freie Kombination wie **Strg + Umschalt + Druck** nutzen.

Nach erfolgreichem Upload übergibt die App die HTTPS-Adresse an Klipper. Ist der Dienst nicht erreichbar, zeigt die App den Link zum Kopieren an. Die Adresse entsteht aus der eingestellten Basis und einem zufälligen PNG-Namen mit 128 Bit Zufall. Jeder mit dem öffentlichen Link kann das Bild öffnen. Auch Zwischenablageverlauf und Serverprotokolle können die URL enthalten.

## Technische Hinweise

- Profile liegen in `$XDG_CONFIG_HOME/image-share/settings.ini`, standardmäßig in `~/.config/image-share/`. Die App schreibt keine SSH-Passwörter oder privaten Schlüssel in diese Datei.
- Die lokalen PNG-Dateien erhalten beim Erstellen die Rechte 0600. Temporäre Upload-Kopien liegen in privaten Verzeichnissen. Ein harter Prozessabbruch kann temporäre Dateien hinterlassen.
- SFTP muss Dateien anlegen und umbenennen können. Bei Abbrüchen können versteckte `.part`-Dateien zurückbleiben. Es gibt keine automatische Löschung auf dem Server.
- Unterstützt werden einfache ASCII-Pfade, DNS-Namen und IPv4. Für IPv6 nutze einen SSH-Alias und für die Webadresse einen DNS-Namen.

## Selbst bauen und prüfen

Auf Debian 13 im Projektordner ausführen. Python wird ausschließlich zum Paketbau benötigt.

```sh
sudo apt install build-essential pkg-config libgtk-4-dev rustc cargo rustfmt rust-clippy openssh-client openssh-sftp-server python3 dpkg
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release -- --include-ignored
python3 packaging/deb.py
```

Das Paket liegt danach unter `dist/`. Der lokale Integrationstest überträgt ein bearbeitetes PNG direkt an den OpenSSH-SFTP-Server und prüft das Ergebnis. Weitere Tests simulieren verweigerten Zugriff beim Schreiben, Umbenennen, Lesen und Entfernen. Dabei findet keine SSH-Anmeldung über das Netzwerk statt. Für den Desktop-Test unter KDE Plasma zusätzlich Bereich, Vollbild, Abbruch, Stift und Rechtecke, Passwortabfrage, Tastenkürzel sowie Einfügen des Links nach dem Schließen prüfen.

## Lizenz

GNU GPL Version 3. Siehe [LICENSE](LICENSE). Die Lizenzen der eingebundenen Rust-Bibliotheken liegen im Paket unter `/usr/share/doc/image-share/THIRD-PARTY`.
