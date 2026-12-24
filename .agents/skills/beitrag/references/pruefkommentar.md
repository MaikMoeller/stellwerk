# Prüfkommentar

Teil von Skill `beitrag`. Alle Prüfungen eines Pull Requests stehen in **einem** Kommentar, damit auf einen Blick klar ist, was bis zu welchem Commit reicht.

```
## Prüfungen

| Prüfung | Stand | Geprüft von | Ergebnis |
| --- | --- | --- | --- |
| `beitrag-pruefen` | abc1234 | frischer Agent | erfüllt, 1 offene Frage |
| `tdd-review` | abc1234 | frischer Agent | 1 Befund, behoben in def5678 |
| `sicherheit-pruefen` | – | – | nicht nötig, weil <Grund> |

### Selbstprüfung        <Vorlage aus `beitrag-pruefen`, references/selbstpruefung.md>
### TDD-Review           <Befunde und verworfene Verdachte, wie der Skill es verlangt>
### <weitere Prüfung>

### Nachtrag bis <Commit>   <was sich seit der Prüfung geändert hat, wer es geprüft hat>

<KI-Kennzeichnung, wenn ein Agent beteiligt war>
```

- **Zeilen:** alles, was nach docs/mitwirken.md des Projekts nötig ist oder „PR-Regeln“ nennt. Trifft es nicht zu, steht der Grund in der Zeile, die Prüfung entfällt.
- **Stand** ist der zuletzt geprüfte Commit. Der Nachtrag kommt in denselben Kommentar und setzt den Stand der betroffenen Zeilen neu.
- **Schreiben** soll ihn, wer die Prüfungen startet; parallele Prüfer geben ihren Abschnitt zurück und posten nicht selbst.
- **Fremder Pull Request:** Den Kommentar des Autors nicht ändern, sondern einen eigenen nach derselben Vorlage schreiben.
- Lange Abschnitte in `<details>` einklappen, die Tabelle bleibt offen.
- Lücken, die schon auf `main` liegen, nie hier beschreiben (`sicherheit-pruefen`, Schritt 5).
