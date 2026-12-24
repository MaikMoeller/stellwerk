---
name: "sicherheit-pruefen"
description: "Unabhängige Sicherheitsprüfung in einem Projekt der Speicherstadt: Befund nur mit Angriffstest, der fehlschlägt. Parallel zu tdd-review, wenn ein Pull Request Eingänge von außen, Rechte, Geheimnisse, neue Abhängigkeiten, Workflows oder sicherheit-Pfade berührt; sonst auf Abruf als Audit."
---

# Sicherheit prüfen

Ein unabhängiger Prüfer sucht Lücken, die ein Angreifer ausnutzen kann, und meldet **nur, was ein Angriffstest beweist**: ein Test, der den Angriff ausführt und auf dem geprüften Stand fehlschlägt, weil der Angriff gelingt. Ein Verdacht ohne solchen Test zählt nicht. Für Ablauf, Runden, Fixes und Merge gilt Skill `tdd-review`; dieser Skill ergänzt nur, wo und wie nach Lücken gesucht wird. Liegt `projekt.md` daneben, zusätzlich lesen.

## 0. Wann und wer?

- **Pull Request:** Läuft parallel zu `tdd-review`, wenn der Diff eines davon berührt: Pfade aus `sicherheit` in .github/werkbank.json; Anmeldung, Sitzungen, Rollen oder Rechte; Daten von außen (HTTP-Endpunkte, Formulare, Uploads, Webhooks, Importe, Kommandozeile); Dateipfade, SQL, Shell, Templates oder HTML aus solchen Daten; Geheimnisse, Tokens, Kryptografie; neue Abhängigkeiten (eine Versionserhöhung allein nicht, außer einer neuen Hauptversion eines Pakets für Anmeldung, Krypto oder Parsen); `.github/workflows/`, Dockerfiles, Deployment. Für Workflows, Container, diese Pfade und neue Pakete weist die Prüfung „PR-Regeln“ selbst darauf hin; den Rest entscheidet der Prüfer aus dem Diff. Berührt er nichts davon, entfällt dieser Skill; im Prüfkommentar steht dann „nicht nötig, weil …“.
- **Audit:** Auf ausdrücklichen Wunsch für das ganze Projekt oder einen Bereich. Ablauf, Aufteilung und Bericht stehen in [references/audit.md](references/audit.md); die Schritte 1 bis 4 gelten je Teil. Issues und Fixes nur nach Freigabe der Person.
- **Unabhängig:** wie `tdd-review`, Schritt 0. Hat diese Session am Code mitgeschrieben, einen frischen Agenten oder Subagenten mit diesem Skill, Repo, PR-Nummer und Branch starten, ohne eigene Einschätzung. Er arbeitet in eigenem Worktree und eigener Testumgebung.

## 1. Angriffsfläche verstehen

Vor der Suche kurz festhalten, nur für das Ziel:

- **Eingänge:** Wo kommen Daten herein, die ein Fremder bestimmt? Dazu zählen auch Dateinamen, Header, Inhalte von Issues und Pull Requests, Antworten fremder Dienste und Texte, die ein KI-Agent liest.
- **Vertrauensgrenzen:** Wo geht es von anonym zu angemeldet, von Nutzer zu Admin, von einem Mandanten zum anderen, vom Fork zum Repo mit Geheimnissen?
- **Werte:** Was wäre der Schaden? Geheimnisse, personenbezogene Daten, Geld, Schreibrechte auf Repo oder Server.
- **Schutz, der schon da ist:** Middleware für Rechte, Validierung, Escaping des Frameworks, Prepared Statements. Eine Lücke ist dort, wo der Weg daran vorbeiführt.

## 2. Gezielt suchen

- Den Diff (`git diff origin/main...<branch>`) oder den Bereich entlang der Eingänge lesen: jeden Weg von einem Eingang zu einer gefährlichen Stelle verfolgen, auch in Funktionen außerhalb des Diffs.
- Die Muster je Art stehen in [references/checkliste.md](references/checkliste.md); für Workflows gilt der eigene Abschnitt dort.
- Auch prüfen, was der Diff **entfernt oder lockert**: eine gelöschte Prüfung, eine breitere Regel, ein neuer Standardwert, ein Test, der einen Schutz nicht mehr abdeckt.
- Neue Abhängigkeiten: Ist das Paket gepflegt und das, was es zu sein vorgibt (Name, Herausgeber)? Läuft beim Installieren ein Skript? Brauchte es das Paket überhaupt?
- Keine Funde aus Gewohnheit: Fehlende Header, Ratenbegrenzung oder Härtung ohne konkreten Weg zum Schaden sind keine Lücke, höchstens ein Vorschlag unter „Nicht belegt“.

## 3. Jeden Verdacht mit einem Angriffstest beweisen

- Je Verdacht ein Test, der den Angriff so ausführt, wie ein Angreifer es könnte, und das sichere Verhalten erwartet: Anfrage ohne oder mit fremder Sitzung wird abgelehnt, `../` bleibt im erlaubten Ordner, die Eingabe landet als Text und nicht als Code, das Geheimnis taucht in keiner Antwort und keinem Log auf.
- Ebene wie in `tdd-review`, Schritt 2: am liebsten Integrationstest gegen die echte Schnittstelle, Unit-Test nur, wenn die Lücke in reiner Logik liegt.
- Der Test beschreibt den Angriff und das sichere Ergebnis, nicht die Umsetzung des Schutzes. Etwa so (Hilfsfunktionen nach den Tests des Projekts):

  ```ts
  it("liefert die Rechnung eines anderen Mandanten nicht aus", async () => {
    const opfer = await mandantMitRechnung();
    const angreifer = await anmelden(await neuerMandant());
    const antwort = await angreifer.get(`/api/rechnungen/${opfer.rechnungId}`);
    expect(antwort.status).toBe(404);
    expect(await antwort.text()).not.toContain(opfer.kundenname);
  });
  ```
- **Nur ein Test, der auf dem geprüften Stand rot ist, ist ein Befund.** Bleibt er grün, ist der Verdacht widerlegt.
- Lässt sich ein Verdacht nicht automatisch testen (Workflow-Datei, Konfiguration der Infrastruktur), braucht er stattdessen den konkreten Angriffsweg Schritt für Schritt mit Datei und Zeile und, wo möglich, ein Beleg aus der Doku des Werkzeugs. Solche Befunde werden als **ohne Test belegt** gekennzeichnet.
- Nie gegen fremde oder produktive Systeme testen, nur gegen die eigene Testumgebung.

## 4. Varianten suchen

Für jeden Befund das Muster benennen (etwa „Handler liest `id` aus der URL und prüft den Besitzer nicht“) und im ganzen Repo nach derselben Stelle suchen, mit `git grep` oder dem Aufruf der betroffenen Funktion. Jede weitere Stelle bekommt ihren eigenen Test oder kommt in den Bericht, wenn sie außerhalb des Pull Requests liegt.

## 5. Melden und beheben

- Im Prüfkommentar (Vorlage in Skill `beitrag`, Schritt 6): je Befund Titel, Schwere (**kritisch**: ohne Anmeldung ausnutzbar oder Geheimnisse und fremde Daten offen; **hoch**: braucht ein Konto oder eine Rolle; **mittel**: braucht ungewöhnliche Umstände), Datei/Zeile, Angriffsweg in zwei Sätzen, Testname und rote Ausgabe; dann die verworfenen Verdachte in je einem Satz.
- Eine Lücke in einem **öffentlichen** Repo, die schon auf `main` liegt, weder im Pull Request beschreiben noch Angriffstest oder Fix auf einen öffentlichen Branch pushen: Beides verrät sie genauso. Nur dem Maintainer melden; er legt ein Security Advisory auf GitHub an und behebt sie in dessen privatem Fork nach Schritt 3 und 5. Test und Fix werden erst öffentlich, wenn das Advisory veröffentlicht ist. Eine Lücke, die erst der Pull Request einführt, wird dort normal behoben.
- Beheben nach `tdd-review`, Schritt 4 und 5: Test committen, kleinster Fix an der Ursache, nicht nur am getesteten Fall. Eine Lücke wird behoben, auch wenn sie nur mit konstruierten Eingaben ausnutzbar ist.
- Ein Befund **kritisch** oder **hoch** blockiert den Merge, bis er behoben ist; ein Befund **mittel** wird im Pull Request mitbehoben oder nach Absprache mit dem Maintainer als eigenes Issue festgehalten.

## Abschlussbericht

PR-Link oder Bereich, was als Angriffsfläche geprüft wurde, Befunde mit Schwere und Stand (behoben mit Commit, offen, ohne Test belegt), Varianten außerhalb des Pull Requests, was bewusst nicht geprüft wurde.
