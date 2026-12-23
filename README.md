# Image Share

Sharing Images made easy

**0.6.0 · Testversion für Debian 13 und KDE Plasma 6**

Image Share speichert Bildschirmfotos lokal, lässt dich direkt darauf zeichnen und kann die fertigen Bilder per SFTP teilen. Du kannst direkt starten, auch ohne Server. Die Rust-App verwendet GTK 4, Cairo, KDE Spectacle und OpenSSH.

## Installation

Öffne das Terminal im Ordner mit dem Debian-Paket und führe den folgenden Befehl aus. APT installiert auch die benötigten Systemkomponenten.

```sh
sudo apt install ./image-share_0.6.0_amd64.deb
```

Starte **Image Share** im Anwendungsmenü. Die Installation aktualisiert auch die Versionen 0.1.0 bis 0.5.0. Beende das laufende Programm vor dem Update. Ab 0.6.0 geht das über das Symbol im Infobereich mit **Rechtsklick → Beenden**. Beim Laden der alten Einstellungen bleiben Server und Sofort-Upload erhalten. Überprüfe diese Option vor der ersten Aufnahme.

## Aufnehmen und bearbeiten

1. Wähle in der Seitenleiste **Bereich** oder **Vollbild**. Die Auswahl erfolgt über KDE Spectacle.
2. Image Share sichert jede neue Aufnahme sofort unter `Screenshots` im persönlichen Bilderordner, meist `~/Bilder/Screenshots`. Über **Screenshot-Ordner** öffnest du das Verzeichnis. Im **Verlauf** findest du die von Image Share angelegten PNG-Dateien mit Vorschau.
3. Im Editor kannst du mit gedrückter linker Maustaste zeichnen oder Rechtecke aufziehen. Mit **1∶1** prüfst du Details in Originalgröße.
4. **Speichern** übernimmt die Änderungen in die lokale Datei. **Hochladen** speichert sie ebenfalls und überträgt anschließend das fertige Bild an den aktiven Dienst. Ohne aktives Profil öffnen sich die Einstellungen. Klicke nach dem Einrichten erneut auf **Hochladen**.

| Werkzeug | Funktion |
| --- | --- |
| Stift | Mit sechs Farben und einer Breite von 1 bis 60 Pixeln zeichnen |
| Pfeil | Vom Anfang zur Spitze ziehen. Farbe und Strichbreite sind einstellbar. |
| Text | Text eingeben, Größe und Farbe wählen und die obere linke Ecke im Bild anklicken |
| Zuschneiden | Rahmen aufziehen und loslassen. Bis zum Speichern kannst du den Zuschnitt rückgängig machen. |
| Schwärzen | Den markierten Bereich vollständig schwarz ausfüllen |
| Weiß abdecken | Den markierten Bereich vollständig weiß ausfüllen |
| Strg+Z / Strg+Y | Bearbeitungsschritte bis zum Speichern zurücknehmen oder wiederholen |
| Strg+S | Änderungen lokal speichern |

Beim Schwärzen, weißen Abdecken und Zuschneiden kannst du auf dem grauen Rand der Zeichenfläche beginnen. Der Rahmen wird an den Bildkanten begrenzt.

**Vor dem Teilen vertraulicher Inhalte** solltest du den Sofort-Upload ausschalten und die Abdeckung kontrollieren. Beim Speichern werden die markierten Pixel ersetzt. Die hochgeladene PNG-Datei enthält keine rückgängig zu machenden Ebenen. Die ursprüngliche Aufnahme liegt bis zum Speichern unzensiert im lokalen Ordner. Sicherungen, Synchronisierung und bereits hochgeladene Dateien können frühere Fassungen enthalten. Eine nachträgliche Bearbeitung verändert keinen früheren Upload.

## Bilder ablegen und Links erneut kopieren

Ziehe eine lokale Bilddatei aus Dolphin ins Hauptfenster. Image Share legt eine eigene PNG-Kopie im Screenshot-Ordner an. Die Quelldatei bleibt unverändert. Bei einem aktiven Dienst kannst du **Erst bearbeiten** oder **Hochladen** wählen. Das gilt auch bei eingeschaltetem Sofort-Upload. Ohne Dienst öffnet sich die Kopie im Editor.

Die App übernimmt jeweils ein Bild mit bis zu 80 Megapixeln und höchstens 32 767 Pixeln pro Seite. Sie verwendet die installierten GdkPixbuf-Formate. Das Debian-Paket installiert auch den WebP-Loader. Bei animierten Bildern entsteht ein einzelnes Standbild.

Über das Kopiersymbol im **Verlauf** kopierst du den gespeicherten Freigabelink erneut. Bei mehreren Uploads wählst du die gewünschte Fassung anhand von Zeitpunkt und Link aus. Das funktioniert auch nach dem Entfernen der lokalen Datei. Vor dem Kopieren prüft die App die Erreichbarkeit des Links nicht.

## Bilder löschen

Öffne **Verlauf** und klicke neben dem Bild auf das Papierkorb-Symbol. Im Dialog **Welche Kopien löschen?** wählst du die gewünschte Kombination und bestätigst mit **Auswahl löschen**.

- **Nur auf dem Server** – Wähle die Serverkopie. Dein lokales Bild bleibt erhalten. Bei mehreren Uploads derselben Aufnahme kannst du die Kopien anhand von Datum, Ziel und Link einzeln auswählen.
- **Nur lokal** – Wähle ausschließlich die lokale Datei. Sie kommt in den Papierkorb. Die gespeicherten Uploads bleiben im Verlauf, auch wenn du die lokale Datei außerhalb der App entfernt hast.
- **Beide** – Markiere die lokale Datei und alle gewünschten Serverkopien. Image Share löscht die Serverkopien per SFTP zuerst. Erst nach allen Bestätigungen verschiebt es das lokale Bild in den Papierkorb. Wenn ein Schritt fehlschlägt, bleiben bereits gelöschte Serverkopien gelöscht. Die App meldet den Fehler. Bei fehlendem Papierkorb bleibt die Datei vor Ort.

**Ältere Uploads bis 0.4.0** lassen sich mit **Verlauf → Per Link löschen …** entfernen. Aktiviere den ursprünglichen SFTP-Dienst und füge den vollständigen Freigabelink ein. Prüfe vor dem Bestätigen Server, Ordner und Link. Der Link muss zur HTTPS-Basis des aktiven Dienstes passen und einen von Image Share erzeugten PNG-Namen mit 32 kleinen Hexadezimalzeichen enthalten. Die App ruft den Link nicht auf. Ältere Versionen haben keine Zuordnung gespeichert. Die lokale Datei entfernst du in diesem Fall separat.

Serverkopien werden **endgültig** gelöscht. Das SFTP-Konto benötigt Löschrechte. Die App entfernt die Datei unter dem angezeigten Namen im angegebenen Ordner. Ein zwischenzeitlich ausgetauschter Dateiinhalt wird nicht geprüft. Bereits gespeicherte Bilder, Backups, Caches und Einträge in der Zwischenablage können erhalten bleiben.

Für neue Uploads speichert die App pro Kopie einen Eintrag unter `$XDG_DATA_HOME/image-share/uploads/`, normalerweise `~/.local/share/image-share/uploads/`. Er enthält lokalen Pfad, Uploadzeit, SFTP-Ziel, öffentliche Basisadresse und zufälligen Dateinamen. Daraus lässt sich der Freigabelink ablesen. Einträge enthalten weder Passwörter noch Schlüsselmaterial. Die Liste zeigt bekannte Uploads und fragt den Server beim Öffnen nicht ab. Fehlt das ursprüngliche Profil, richte es mit demselben Benutzer und Server, Port, Ordner und derselben HTTPS-Adresse erneut ein. Bei SSH-Aliasen prüfe, ob sie weiterhin zum ursprünglichen Ziel führen.

### Automatisch nur Serverkopien löschen

In **Einstellungen → Hintergrund** kannst du **Nur neue Serverkopien löschen** aktivieren. Wähle eine Frist in Minuten, Stunden oder Tagen und klicke **Übernehmen**. Die Funktion ist anfangs ausgeschaltet. Lokale Dateien werden von dieser Regel nie angefasst.

- Jeder erfolgreiche neue Upload bekommt seine eigene Frist. Bereits vorhandene Uploads bleiben unberührt. Eine geänderte Dauer gilt nur für spätere Uploads. Im Verlauf steht der nächste Termin, im Löschdialog der Termin je Kopie.
- Zum Aufheben aller noch offenen Fristen schalte die Option aus und klicke **Übernehmen**. Erneutes Aktivieren startet nur für neue Uploads Fristen. Bereits begonnene SFTP-Vorgänge können noch abgeschlossen werden.
- Image Share prüft im laufenden Betrieb ungefähr einmal pro Minute und kurz nach dem Start. Während einer Aufnahme oder im Einstellungsfenster wartet es. Fällige Kopien entfernt die App nacheinander. Die Uhrzeit ist keine garantierte Ablaufzeit des Links. Bei ausgeschaltetem Rechner, beendeter App oder fehlendem Zugang kann die Datei länger erreichbar bleiben.
- Für die Löschung müssen das ursprüngliche Profil und der Upload-Verlauf noch vorhanden sein. KDE kann nach einem Passwort oder einer Passphrase fragen. Bei Fehlern wartet die App für das betroffene Ziel ungefähr eine Stunde bis zum nächsten Versuch. Kontrolliere dann die Berechtigungen und die Zuordnung des SFTP-Ordners.

## Optional einen Upload-Dienst hinzufügen

Image Share unterstützt mehrere SFTP-Profile. Der Server muss einen beschreibbaren Ordner per HTTPS bereitstellen. Empfehlenswert sind ein eigenes Upload-Konto und ein Webverzeichnis ohne Verzeichnisauflistung oder Skriptausführung.

1. Prüfe bei einem neuen Server den Hostschlüssel einmalig mit `sftp bilder@server.example.org`, bei abweichendem Port beispielsweise mit `sftp -P 2222 bilder@server.example.org`. Vergleiche den Fingerabdruck über einen unabhängigen Weg, bevor du ihn bestätigst. Unbekannte oder geänderte Schlüssel lehnt die App ab.
2. Öffne **Einstellungen → Upload-Dienste** und wähle in der Auswahlliste **SFTP-Dienst hinzufügen**. Die Werte unten sind Beispiele.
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

## Autostart und Tastenkürzel

Die Einstellungen haben links vier Seiten mit Symbolen. **Hintergrund** enthält die Optionen für den Infobereich und die Löschfrist. **Allgemein** enthält den Autostart und den Pfad zum Screenshot-Ordner. Unter **Tastenkürzel** legst du globale Kombinationen für Plasma fest. **Upload-Dienste** enthält deine SFTP-Profile und den Schreibtest.

### Symbol im Infobereich

Ein Klick auf das Symbol in Plasma öffnet Image Share. Ein Rechtsklick bietet Bereichsaufnahme, Vollbildaufnahme, Verlauf, Einstellungen und **Beenden**. Wenn das Symbol bei Plasma registriert ist, blendet das Schließen des Hauptfensters die App standardmäßig aus. Ungespeicherte Änderungen bleiben dann im Arbeitsspeicher. Wenn das Schließen das Programm beenden soll, deaktiviere **Beim Schließen im Infobereich bleiben** unter **Hintergrund** und klicke **Übernehmen**.

### Beim Anmelden starten

Der Autostart ist zunächst aus. Unter **Allgemein** kannst du **Beim Anmelden starten** einschalten. **Im Hintergrund starten** lässt das Fenster verborgen. Wenn du lieber sofort die Übersicht siehst, schalte den zweiten Schalter aus. Beim Anmelden wird kein Bildschirmfoto aufgenommen. Die Schalter speichern Änderungen sofort für die nächste Anmeldung.

Image Share verwaltet seinen eigenen Eintrag unter `$XDG_CONFIG_HOME/autostart/io.github.marvibiene.ImageShare.desktop`, normalerweise in `~/.config/autostart/`. Manuelle Einträge mit demselben Namen bleiben erhalten.

### Globale Kurzbefehle in Plasma 6

1. Installiere das Debian-Paket und öffne **Einstellungen → Tastenkürzel**. Die App fragt die vorhandenen Zuordnungen in KDE ab. Sie belegt keine Taste automatisch.
2. Klicke neben einer Aktion auf **Festlegen …** oder die aktuelle Kombination. Wähle **Tastenkombination aufnehmen** und drücke die gewünschten Tasten. Mit **Esc** kannst du die Aufnahme abbrechen. Alternativ wählst du die Zusatztasten und die Haupttaste in der Liste.
3. Klicke auf **Übernehmen**. Bei einem Konflikt wähle eine andere Kombination oder ändere die bisherige Belegung in den KDE-Systemeinstellungen unter **Kurzbefehle**. Das kann etwa bei **Druck** für Spectacle nötig sein. Über **Neu laden** liest du die Zuordnungen erneut ein.
4. Über das Löschsymbol neben der Aktion entfernst du ihre Zuordnung. Mehrere Kombinationen für dieselbe Aktion oder mehrteilige Kürzel verwaltest du in KDE.

| Aktion | Befehl für die manuelle Einrichtung in KDE |
| --- | --- |
| Bereich aufnehmen | `image-share --capture` |
| Vollbild aufnehmen | `image-share --fullscreen` |
| Image Share öffnen | `image-share` |

Plasma kann die Aktionen auch bei geschlossener App ausführen. Dafür kann der Autostart ausgeschaltet bleiben. Falls KDE nach einem Update noch alte Menüaktionen anzeigt, melde dich erneut an. Wenn du bereits einen eigenen Kurzbefehl für denselben Befehl angelegt hast, bleibt dieser separat bestehen.

## Links und Zwischenablage

Nach erfolgreichem Upload übergibt die App die HTTPS-Adresse an Klipper. Ist der Dienst nicht erreichbar, zeigt die App den Link zum Kopieren an. Die Adresse entsteht aus der eingestellten Basis und einem zufälligen PNG-Namen mit 128 Bit Zufall. Jeder mit dem öffentlichen Link kann das Bild öffnen. Auch Zwischenablageverlauf und Serverprotokolle können die URL enthalten.

## Technische Hinweise

- Profile liegen in `$XDG_CONFIG_HOME/image-share/settings.ini`, standardmäßig in `~/.config/image-share/`. Die App schreibt keine SSH-Passwörter oder privaten Schlüssel in diese Datei.
- Die lokalen PNG-Dateien erhalten beim Erstellen die Rechte 0600. Temporäre Upload-Kopien liegen in privaten Verzeichnissen. Ein harter Prozessabbruch kann temporäre Dateien hinterlassen.
- SFTP muss Dateien anlegen und umbenennen können. Bei Abbrüchen können versteckte `.part`-Dateien zurückbleiben. Für die optionale automatische Löschung benötigt das Konto zusätzlich Löschrechte. Die Regel läuft im Client.
- Unterstützt werden einfache ASCII-Pfade, DNS-Namen und IPv4. Für IPv6 nutze einen SSH-Alias und für die Webadresse einen DNS-Namen.

## Selbst bauen und prüfen

Auf Debian 13 im Projektordner ausführen. Python wird ausschließlich zum Paketbau benötigt.

```sh
sudo apt install build-essential pkg-config libgtk-4-dev webp-pixbuf-loader rustc cargo rustfmt rust-clippy openssh-client openssh-sftp-server python3 dpkg
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release -- --include-ignored
python3 packaging/deb.py
```

Das Paket liegt danach unter `dist/`. Der lokale Integrationstest überträgt ein bearbeitetes PNG direkt an den OpenSSH-SFTP-Server und prüft das Ergebnis. Weitere Tests simulieren verweigerten Zugriff beim Schreiben, Umbenennen, Lesen und Entfernen. Dabei findet keine SSH-Anmeldung über das Netzwerk statt. Die Tests für globale Tastenkürzel simulieren die D-Bus-Antworten von KDE. Für den Desktop-Test unter KDE Plasma zusätzlich das Infobereichsmenü, Schließen und Beenden, die Dateiablage aus Dolphin, Linkauswahl und Kopieren, die Löschfrist mit Testdateien, die Anmeldung mit und ohne Fenster, das Setzen und Entfernen von Kürzeln, die Auslösung bei geschlossener App, Bereich, Vollbild, Abbruch, Stift und Rechtecke, Passwortabfrage, Tastenkürzel sowie Einfügen des Links nach dem Schließen prüfen.

## Lizenz

GNU GPL Version 3. Siehe [LICENSE](LICENSE). Die Lizenzen der eingebundenen Rust-Bibliotheken liegen im Paket unter `/usr/share/doc/image-share/THIRD-PARTY`.
