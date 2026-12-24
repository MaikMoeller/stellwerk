# Checkliste für sicherheit-pruefen

Muster, nach denen Schritt 2 sucht. Jede Zeile ist eine Frage an den Code, kein Befund: Ein Befund braucht den
Angriffstest aus Schritt 3. Nur die Abschnitte lesen, die das Ziel berührt.

## Rechte und Sitzungen

- Prüft jeder Endpunkt und jede Server-Funktion selbst, wer fragt? Eine ausgeblendete Schaltfläche schützt nichts.
- Wird bei Zugriff über eine ID (`/rechnung/42`) geprüft, dass sie dem Fragenden oder seinem Mandanten gehört?
- Kann ein Nutzer Felder mitschicken, die er nicht setzen darf (`rolle`, `besitzer`, `preis`), weil das ganze Objekt
  übernommen wird?
- Läuft nach Abmeldung, Passwortwechsel oder Entzug der Rolle eine alte Sitzung oder ein altes Token weiter?
- Werden Tokens, Einladungs- und Rücksetzlinks zufällig genug erzeugt, laufen ab und gelten nur einmal?
- Wird ein Vergleich von Geheimnissen in konstanter Zeit gemacht, wo das Framework es anbietet?

## Daten von außen

- **SQL:** Werte nur als Parameter, nie in den Text der Abfrage gesetzt; auch Spaltennamen und Sortierung aus der
  Eingabe nur aus einer festen Liste.
- **Shell:** kein Aufruf über eine Shell mit Eingabe im Befehlstext; Argumente als Liste, Optionen mit `--` trennen.
- **Pfade:** Dateiname aus der Eingabe normalisieren und prüfen, dass er im erlaubten Ordner bleibt (`../`, absolute
  Pfade, symbolische Links, Nullbyte); Archive beim Entpacken genauso.
- **HTML und Templates:** Ausgabe escapt; Stellen ohne Escaping (`innerHTML`, `dangerouslySetInnerHTML`, `v-html`,
  `| safe`) nur mit bereinigtem Inhalt; Links aus der Eingabe nur mit `http:` oder `https:`.
- **Weiterleitungen:** Ziel aus der Eingabe nur, wenn es auf die eigene Seite zeigt.
- **Abrufe auf Wunsch des Nutzers (SSRF):** Kann eine URL aus der Eingabe interne Adressen erreichen (`localhost`,
  private Netze, Metadaten-Dienste der Cloud), auch über Weiterleitung oder DNS?
- **URL- und Host-Prüfungen:** Wird der Host an der geparsten Adresse geprüft (WHATWG-`URL`), nicht am Text davor?
  - Angriffstests mit Schreibweisen, die der Parser anders deutet als eine Textprüfung: Leer- und Steuerzeichen am
    Rand, Tabs und Zeilenumbrüche auch mittendrin, `\` statt `/` am Ende des Host-Teils, `＠` in voller Breite, leere
    Angaben vor dem `@`.
  - Platzhalter mit mehreren Probewerten prüfen, darunter einem mit `/`; Platzhalter aus fremden Daten nie im Host.
  - Nach einer Weiterleitung das neue Ziel erneut prüfen.
- **Deserialisieren und Parsen:** kein `eval`, kein unsicheres Laden von YAML, Pickle oder Objekten mit Typangabe;
  XML ohne externe Entitäten; Größe und Tiefe begrenzt, wo eine riesige Eingabe den Dienst lahmlegt.
- **Uploads:** Typ am Inhalt prüfen, nicht an Endung oder Header; nicht unter einem Pfad ablegen, den der Server
  als Code ausführt oder als HTML der eigenen Domain ausliefert.
- **Prototyp und Objekte (JavaScript):** Zusammenführen von Objekten aus der Eingabe ohne Schutz gegen
  `__proto__` und `constructor`.

## Geheimnisse und Kryptografie

- Steht ein Schlüssel, Token oder Passwort im Code, in einer Testdatei, im Beispiel der Konfiguration oder in der
  Git-Historie des Pull Requests?
- Landen Geheimnisse oder personenbezogene Daten in Logs, Fehlermeldungen, Antworten an den Client oder im Bundle
  für den Browser?
- Passwörter nur mit einem Verfahren für Passwörter (Argon2, bcrypt, scrypt), nie mit einem schnellen Hash.
- Eigene Kryptografie, feste Schlüssel oder IVs, `Math.random()` für Geheimnisse: immer verdächtig.

## Unsichere Standardwerte

- Was passiert, wenn eine Einstellung fehlt: offen oder geschlossen? Ein fehlendes Geheimnis darf nicht zu einem
  bekannten Ersatzwert oder abgeschalteter Prüfung führen.
- Debug-Modus, ausführliche Fehlerseiten, CORS mit `*` und Zugangsdaten, abgeschaltete Prüfung von Zertifikaten:
  nur in der Entwicklung und dort ausdrücklich.
- Neue Endpunkte, Ports oder Dateien sind standardmäßig nicht öffentlich.

## GitHub Actions und andere Workflows

- **Einschleusen:** `${{ github.event.* }}` mit Text, den ein Fremder bestimmt (Titel, Beschreibung, Branchname,
  Kommentar, Commit-Nachricht), steht nie direkt in `run:` oder in einem Skript, sondern kommt über `env:` und wird
  als Variable in Anführungszeichen gelesen.
- **Fremder Code mit Geheimnissen:** `pull_request_target` und `workflow_run` laufen mit Geheimnissen und
  Schreibrechten; sie checken nie den Code des Pull Requests aus und führen ihn nicht aus (Installieren, Bauen,
  Testen zählt dazu).
- **Rechte:** `permissions:` so knapp wie möglich auf Ebene des Workflows oder Jobs; kein `write-all`.
- **Fremde Actions:** an einen Commit-SHA gepinnt oder aus einer vertrauenswürdigen Quelle; `@main` einer fremden
  Action führt jeden künftigen Stand aus.
- **Geheimnisse:** nicht an Schritte weitergeben, die sie nicht brauchen; nicht in Artefakte, Caches oder Ausgaben.
- **Selbst gehostete Runner** nie für Pull Requests aus Forks.
- **KI-Agenten im Workflow:** Liest ein Agent Issues, Kommentare oder Pull Requests von Fremden, ist deren Text eine
  Eingabe wie jede andere. Darf er dann schreiben, pushen, Befehle ausführen oder Geheimnisse sehen, kann ein
  Fremder ihn über diesen Text steuern; seine Werkzeuge und Rechte so knapp halten, dass auch ein gesteuerter Agent
  keinen Schaden anrichten kann.

## Abhängigkeiten und Bau

- Neue Pakete mit Lockfile; kein Installieren ohne Lockfile in der CI.
- Skripte beim Installieren (`postinstall`) neuer Pakete ansehen.
- Ähnlich klingende Namen bekannter Pakete und frisch angelegte Pakete mit wenigen Nutzern sind verdächtig.
- Dockerfile: kein Geheimnis im Image oder in Build-Argumenten, Basis-Image mit fester Version, Prozess nicht als
  root, wo es ohne geht.

## Fachlogik

Oft die folgenreichste Art, weil kein Framework davor schützt. Die Regeln des Fachs aus docs/ und den Quellen des
Projekts nehmen, nicht aus dem Code.

- Was passiert mit negativen Beträgen, null, sehr großen Zahlen, Rundung und Nachkommastellen, fremder Währung?
- Lässt sich ein Schritt eines Ablaufs überspringen oder wiederholen (Status direkt auf „bezahlt“ setzen, einen
  festgeschriebenen oder exportierten Datensatz nachträglich ändern, ein Storno stornieren)?
- Gelten Grenzen (Kontingent, Rabatt, Rolle, Frist) auch über eine zweite Schnittstelle, den Import oder die API?
- Was der Server berechnet, wird nicht vom Client übernommen (Preis, Summe, Steuersatz, Datum).

## Gleichzeitigkeit

- Kann dieselbe Aktion zweimal gleichzeitig laufen und doppelt wirken (zwei Zahlungen, zwei Nummern, doppelte
  Gutschrift)? Prüfen und Schreiben gehören in eine Transaktion, eine Sperre oder eine Bedingung in der Datenbank
  (eindeutiger Index, `WHERE status = …`).
- Wird geprüft und später erst genutzt, kann sich der Zustand dazwischen ändern (Datei, Recht, Kontostand).
- Angriffstest: dieselbe Anfrage mehrfach parallel senden (`Promise.all`) und das Ergebnis einmal erwarten.

## Browser und Sitzung

- **CSRF:** Ändernde Anfragen nur mit Schutz (Token, `SameSite`-Cookie und Prüfung von `Origin`); kein Ändern über
  `GET`.
- **Cookies** der Sitzung mit `HttpOnly`, `Secure`, `SameSite`; Sitzungs-ID nach der Anmeldung neu.
- **Einbetten und Skripte:** Darf eine fremde Seite die App im Frame laden, wo Klicks etwas ändern? Erlaubt die
  Content Security Policy eingeschleuste Skripte?

## Verfügbarkeit

- Reguläre Ausdrücke auf Eingaben ohne verschachtelte Wiederholungen (`(a+)+`), die bei langen Eingaben
  exponentiell rechnen; Länge vorher begrenzen.
- Teure Vorgänge (Export, PDF, Suche, Hashen von Passwörtern, Abruf fremder URLs) mit Grenzen für Größe, Anzahl und
  Zeit, wo ein Fremder sie auslösen kann.
- Nur melden, wenn ein einzelner Fremder mit wenig Aufwand den Dienst für andere lahmlegt.

## KI-Funktionen der App

- Text, den ein Fremder bestimmt (Beleg, E-Mail, Upload, Webseite), ist für ein Sprachmodell eine Anweisung wie jede
  andere. Darf das Modell danach Werkzeuge nutzen, Daten anderer lesen, Mails senden oder buchen, kann der Fremde es
  steuern.
- Rechte des Modells so knapp wie die des Nutzers, für den es läuft; folgenreiche Aktionen nur nach Bestätigung.
- Antworten des Modells wie Eingaben von außen behandeln: escapen, nicht als Code, SQL oder Pfad nutzen.
- Angriffstest: eine präparierte Eingabe mit eingebetteter Anweisung durch die Funktion schicken (Modell im Test
  durch eines ersetzen, das der Anweisung folgt) und prüfen, dass der Schaden ausbleibt.
