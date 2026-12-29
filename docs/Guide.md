# Musicus Stem Separator · User guide / Handbuch

[Installation and model setup](../README.md) · [English guide](#english-guide) · [Lizenzen](../CREDITS.md)

DeFormer-M ist optional und nur für nichtkommerzielle Nutzung vorgesehen. Klicke auf das Musicus-Logo und dann auf **Modell verwalten**. Die anderen Modi funktionieren sofort offline.

## Schnellstart

1. **Song laden** oder eine Datei auf das Fenster ziehen. Mehrere gleich lange Dateien werden direkt als Spuren geladen. Dann entfällt die Trennung.
2. Für einen ersten Versuch **Schnell** wählen. Zieh über die Wellenform, um nur eine Passage zu trennen. Die Zeitangabe öffnet Felder für Start und Ende, etwa `0:54` und `1:19`. **Stems trennen** übernimmt den Abschnitt. Das Original bleibt unangetastet.
3. Mit dem **Dreieck** eine einzelne Spur hören. **S** kombiniert Soli, **M** schaltet stumm. Ein Klick auf den Namen öffnet die Vorschläge und ein freies Textfeld. **Original** und **Stems** wechseln an derselben Abspielposition.
4. **MIDI erstellen** oder **N** drücken. Für jede Spur **Noten**, **Bass**, **Drums** oder **Aus** wählen. Zuerst die tragenden Stimmen probieren. Die goldenen Punkte markieren sehr leise Spuren, auf denen das Modell auch Übersprechen erkennen kann.
5. Tempo und Tonart prüfen. **½** und **×2** wechseln etwa zwischen 85 und 170 BPM. Die Note bleibt an derselben Stelle der Aufnahme. Nach der Berechnung kannst du im Reiter **MIDI** die Noten hören und mit der Maus Tonhöhe, Startzeit, Länge und Anschlagstärke ablesen.
6. **Exportieren** öffnet die Formatauswahl. Unter **Einzelformate** die gewünschten Häkchen setzen oder **Universal Studio Bundle** wählen, **Zielordner wählen**. Jeder Export landet in einem neuen Ordner. Wenn du nur MIDI brauchst, schalte die Audioformate ab.

**Ein einzelnes Instrument** lässt sich mit **Audio → MIDI** direkt transkribieren. Bei einem kompletten Song erhältst du auf diesem Weg nur eine Spur. Für getrennte Instrumente zuerst die Stems erstellen.

### Rechenzeit und Bedienung

Unter Windows wählst du unten links **GPU** oder **CPU** für die Trennung. **Eco** nutzt einen CPU-Thread, **Boost** bis zu vier. Für die höchste gemessene Geschwindigkeit wähle **GPU** und **Boost**. Bei einem GPU-Fehler auf CPU umschalten und erneut starten.

Auf Apple Silicon ab macOS 15 wähle **Beste Qualität** (DeFormer-M). Klicke unten links neben **Eco** auf **CPU**, um auf **GPU** (Metal) umzuschalten. Der Knopf zeigt die gewählte Einstellung. **Eco** und **Boost** regeln unabhängig davon die CPU-Threads. In den anderen Trennmodi ist der GPU-Knopf ausgegraut. Beim Zurückwechseln bleibt die Auswahl erhalten. MIDI bleibt auf der CPU. Die Auswahl gilt für die nächste Berechnung. **Pause** hält nach dem laufenden Rechenblock an. Warte auf **Pausiert**, bevor du von einer unterbrochenen Berechnung ausgehst. **Fortsetzen** macht an dieser Stelle weiter. **Abbrechen** beendet den Worker und lässt die vorherige fertige Fassung bestehen. Der Zwischenstand liegt im Arbeitsspeicher. Vor dem Schließen exportieren.

| Modus | Ergebnis | Wofür er sich anbietet |
| --- | --- | --- |
| Schnell, HT-Demucs | Drums, Bass, Vocals, Other | Erster Durchgang und längere Songs |
| Gitarre & Piano, HT-Demucs 6s | Vier Gruppen plus Gitarre und Piano | Bands, Klavierbegleitung |
| Beste Qualität, DeFormer-M | Drums, Bass, Vocals, Piano, Acoustic Guitar, Electric Guitar, Winds, Pitched Percussion, Keys, Sitar, FX, Strings | Kurze, gezielt gewählte Passagen mit mehreren Klangschichten |

**DeFormer-M** verarbeitet vier Sekunden pro Fenster mit zwei Sekunden Schrittweite. Schon ein einzelnes Fenster kann auf der CPU viele Minuten dauern. Ein 25-Sekunden-Ausschnitt benötigt zwölf Fenster. Zwölf mögliche Gruppen bedeuten weder zwölf tatsächlich gespielte Instrumente noch in jedem Mix ein besseres Ergebnis. Sehr leise Gruppen können fast nur Reste enthalten.

![Spuren anhören, benennen und mischen](Mixer.png)

| Taste | Aktion |
| --- | --- |
| Leertaste, Pos1 | Wiedergabe oder Pause, Anfang der Auswahl |
| L, Z | Auswahl wiederholen, Ausschnitt vergrößern oder zurück |
| Pfeil links oder rechts | Fünf Sekunden springen |
| Pfeil hoch oder runter, M, S | Spur auswählen, stummschalten, solo hören |
| A, N | Original vergleichen, MIDI erstellen oder zu MIDI wechseln |
| F2 | Ausgewählte Spur umbenennen |
| ⌘O, ⌘E auf dem Mac oder Strg+O, Strg+E unter Windows | Öffnen, exportieren |

Die Auswahl **vor** der Trennung bestimmt die Länge des Ergebnisses. Die Auswahl **im Mixer** steuert Loop und Zoom. Exportiert wird die ganze getrennte Passage. Mute, Solo und Lautstärke gelten nur beim Vorhören.

## Was MIDI übernimmt

![Modellzuordnung, halbes und doppeltes Tempo, Tonart und Taktart](MIDI-Setup.png)

| Schalter | Bedeutung |
| --- | --- |
| Noten | Mehrstimmige Dettato-Transkription, auch für Gesang, Akkorde und Synths |
| Bass | Wählt aus den erkannten Tönen eine tiefe, einstimmige Linie. Vergleicht Grundton und vier Obertöne. Für Doppelgriffe oder hohe Bassläufe **Noten** probieren. |
| Drums | Dettato Drums mit Schlagzeug und Orchesterperkussion auf MIDI-Kanal 10. Die Quelldatei der jeweiligen Spur braucht mindestens 40 kHz. |
| Aus | Lässt die Spur in MIDI aus. Die Audiospur bleibt erhalten. |
| Leise überspringen | Schaltet leise Spuren unter etwa −42 dBFS RMS für diesen MIDI-Durchgang ab. Ein leises, wichtiges Instrument lässt sich wieder einschalten. |

**Schnell** nutzt weniger überlappende Zeitfenster für die Tonhöhen. **Detailliert** lässt Dettato Evidence die erkannten Noten prüfen. Schlagzeug hat ein eigenes Modell. Die App übernimmt die Zuordnung aus den Spuren und deren Namen. Zwischen Bass und Noten kannst du bei gleicher Detailstufe ohne erneute Modellauswertung wechseln. Das gilt für die letzte abgeschlossene Analyse im geöffneten Projekt.

**Tempo und Tonart** schätzt Musicus einmal aus dem geladenen Mix. Bei mehreren Dateien nimmt es ihre Summe. Die [Dettato-Ausgabe](https://github.com/kobimusic/dettato/blob/097b0bd3061ff367e36d4f9a1b9970aa0a62ae1a/src/dettato/pipeline.py#L46-L61) verwendet normalerweise 120 BPM für ihre Zeitangaben. Musicus nutzt eine eigene Rhythmus- und Tonhöhenanalyse. Es braucht dafür kein weiteres KI-Modell.

Ein **?** weist auf eine unsichere Tonart oder das Ersatztempo von 120 BPM hin. Bei fehlender Tonart kannst du **Keine** wählen. Die Tonart ist ein Hinweis in der MIDI-Datei. Sie verschiebt oder korrigiert keine gespielten Töne. Die Taktart ist manuell und beginnt mit 4/4. Es gibt ein festes Tempo für die ganze Datei. Taktanfang, Auftakt, Tempowechsel und Tonartwechsel werden nicht automatisch erkannt. Bei einer frei gespielten Aufnahme stimmen die Sekunden, das Taktraster kann abweichen.

## Dateien für die DAW

### Universal Studio Bundle

Mit **Exportieren → Universal Studio Bundle → Zielordner wählen** erhältst du einen neuen Ordner. Öffne darin `Import Instructions.html` für die Spurliste und die englische Importanleitung. `Session.json` enthält Tempo, Taktart, Tonart, Dauer, Startposition im Original und Dateipfade.

![Universal Studio Bundle](Bundle-DE.png)

* **Ableton Live, FL Studio und Pro Tools** – stelle das Tempo ein und lege alle WAV-Dateien aus `Audio/` am Anfang auf getrennte Spuren. Deaktiviere automatische Zeitdehnung.
* **Bitwig Studio, Studio One, Cubase, Cubasis, VST Live und n-Track Studio** – öffne in einer kompatiblen Version die DAWproject-Datei. Sie enthält die Audiospuren bereits.
* **GarageBand und Logic Pro für Mac** – verwende die WAVs oder wähle unter **Einzelformate** das experimentelle GarageBand-Projekt.
* **MIDI** – erstelle vor dem Export mit **N** die gewünschten Noten. Lade danach entweder `MIDI/Complete.mid` oder einzelne MIDI-Dateien. Ohne Transkription entfällt der MIDI-Ordner. Übersprungene Spuren bleiben als Audio erhalten.

### Einzelformate

![Einzelformate](Formats-DE.png)

* **WAV** speichert nummerierte Stereospuren mit 44,1 kHz ab demselben Startpunkt. 24-Bit-PCM wird bei Bedarf für alle Spuren gemeinsam abgesenkt, damit kein Einzelkanal übersteuert. 32-Bit-Float erhält die originalen Modellpegel einschließlich Spitzen über 0 dBFS.
* **GarageBand** erzeugt ein eigenständiges macOS-Projekt mit benannten Audioregionen. In `Media/Audio Files/Stem.wav` liegen die Spuren hintereinander. Die Regionen lesen ihre eigenen Abschnitte und starten alle bei null. Das Projekt übernimmt das Tempo. Die Vorlage verwendet 4/4 und C-Dur. Der Klang bleibt unverändert. Das proprietäre Format ist experimentell.
* **Logic Pro für Mac** kann [GarageBand-Projekte direkt öffnen](https://support.apple.com/de-de/guide/logicpro/lgcpa8854ca7/mac). Wähle **Ablage → Öffnen** (⌘O) und dann das exportierte `.band`-Projekt. Der experimentelle Musicus-Export wurde in Logic Pro noch nicht getestet. Exportiere zur Sicherheit auch die einzelnen WAV-Dateien.
* **DAWproject** speichert ein eigenständiges Projekt mit benannten Audiokanälen, Audio, Tempo und Taktart. Die Medien sind in der Datei enthalten.
* **MIDI** ist eine separate `.mid`-Datei neben den Audioprojekten. Sie enthält eine Tempospur und je eine benannte Spur pro ausgewähltem Stem. Das Format ist Standard MIDI File Typ 1 mit 960 Ticks pro Viertel. Importiere sie bei Bedarf am Anfang des Audioprojekts mit demselben Tempo. Einige DAWs blenden leere Spuren aus.

Die Vorschau verwendet die Musicus-Klangbank. Die MIDI-Datei enthält Noten, geschätzte Anschlagstärken und Instrumenthinweise. Klänge, Gesangstext, Effekte und die Originalstimme sind kein Bestandteil der MIDI-Datei. Kleine Verzögerungen bleiben im Rahmen der Erkennungsauflösung erhalten. Es gibt keine automatische Rasterkorrektur. Trennung und Transkription können Töne auslassen, falsch zuordnen oder zusätzliche Noten erzeugen.

**Eingabe** unterstützt viele ungeschützte Mono- und Stereoaufnahmen als WAV, AIFF, FLAC, MP3, AAC/M4A, Ogg, Opus und WebM/MKV. Der enthaltene Codec entscheidet. Höchstens 30 Minuten pro Datei und zwölf gleich lange Spuren. Für eine Trennung gilt eine Obergrenze von 150 Spurminuten. Speicherbedarf und Laufzeit können schon vorher erheblich sein.

## English guide

DeFormer-M is optional and restricted to noncommercial use. Select **Musicus → Manage model** to install it.

Choose **EN** at the top. Drop a song, select a passage and click **Separate stems**. Choose **Fast** for drums, bass, vocals and the remaining mix. **Guitar & piano** adds two outputs. **Best quality** runs DeFormer-M with twelve possible sources. Start with a short passage. You can also open up to twelve aligned files and go straight to the mixer.

On Windows, choose **GPU** or **CPU** at the lower left before starting separation. **Eco** uses one CPU worker and **Boost** allows up to four. For the fastest measured DeFormer-M setting choose **GPU** and **Boost**. If a GPU job fails, select CPU and retry.

On Apple Silicon with macOS 15 or later, choose **Best quality** (DeFormer-M). Click **CPU** next to **Eco** at the lower left to switch to **GPU** (Metal). The button shows the selected device. **Eco** and **Boost** control CPU threads independently. The GPU button dims in the other separation modes. Your selection returns when you switch back. MIDI stays on the CPU. **Pause** waits for the current processing block. **Resume** keeps the work in memory. **Cancel** stops the job. Save before closing the app.

Click names to rename tracks. Click the triangle to audition one, **M** to mute, **S** to combine solos, **A** to compare with the input and **N** to transcribe or audition MIDI. Drag a range, **L** loops it, **Z** zooms. A new selection in the mixer affects listening only.

Use **Notes** for chords, **Bass** to isolate a low monophonic line, **Drums** for percussion, or **Skip**. **Quick** uses less overlap. **Detailed** adds a second pass with Dettato Evidence. The drum model needs source audio at 40 kHz or higher. **Skip quiet** can help with leakage. Review the suggested tempo and key. Use **½** or **×2** to change the beat interpretation. The time signature is manual. There is one constant tempo and no automatic downbeat detection. Note timing is preserved and notes are never forced into the selected key.

**Export → Universal Studio Bundle** creates a portable folder. See the [DAW compatibility table](../README.md#which-format-should-i-use) for import choices. Use the embedded DAWproject or the individual WAVs. For editable notes, transcribe first and import either the complete MIDI file or individual parts.

![Universal Studio Bundle](Bundle.png)

**Export → Individual formats** creates a new folder. You can choose aligned WAVs, a GarageBand Mac audio project, a self-contained DAWproject and one separate multitrack MIDI file. Each selected stem keeps its name. MIDI uses 960 PPQ and drum channel 10. Preview levels, mute and solo leave exports untouched. The GarageBand template uses 4/4 and C major with the selected tempo. MIDI instruments are suggestions. Choose your actual sounds in the DAW.


**Logic Pro for Mac** can [open GarageBand projects directly](https://support.apple.com/guide/logicpro/lgcpa8854ca7/mac). Choose **File → Open** (⌘O) and select the exported `.band` project. Musicus’s GarageBand export is experimental and has not been tested in Logic Pro. Export aligned WAVs alongside it as a backup.

## Command line

Use the executable in `Musicus Stem Separator.app/Contents/MacOS/MusicusStemSeparator`, the Windows executable, or the built Cargo binary. The examples use the Cargo name. Create the destination folder first. Each export gets its own new subfolder.

```sh
musicus-stems --analyze song.wav
musicus-stems --collect Results Drums.wav Bass.wav Keys.wav --bundle --midi-fast
musicus-stems --split fast song.wav Results --bundle
musicus-stems --split fast song.wav Results 54 79 --midi-fast --bpm 170 --key Dm
musicus-stems --split six song.wav Results --midi --skip-quiet
musicus-stems --split quality song.wav Results 62 66
musicus-stems --collect Results Drums.wav Bass.wav Keys.wav --midi
musicus-stems --midi Results Drums.wav Bass.wav Keys.wav --meter 4/4 --bpm 85 --key none
```

`--analyze` reports one JSON object per song. `--split` and `--collect` write all three audio formats by default. Add `--bundle` to either command for a Universal Studio Bundle instead. Combine it with `--midi` or `--midi-fast` to include combined and individual MIDI. The MIDI-only command does not accept `--bundle`. Add `--midi` or `--midi-fast` for the multitrack MIDI file. Leading `--midi` exports MIDI alone and allows a single file. `--quick` chooses the faster transcription. `--skip-quiet` leaves quiet parts out of MIDI. `--raw-notes` disables the monophonic bass filter. Track names guide automatic assignment. Use the graphical dialog for manual routing. `--title` sets the session name. `--bpm` accepts 30–300 in quarter notes per minute, `--meter` accepts 4/4, 3/4, 6/8 or 12/8, and `--key` accepts names like C, Eb, F#m or none. `--boost` is optional. The default is one inference thread.

[Validation, reproducibility and limitations](QA.md)
