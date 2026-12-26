//! The service definitions per platform, as text.

use std::path::Path;

use super::Service;

pub const SYSTEMD_UNIT: &str = "stellwerk-agent.service";
pub const LAUNCHD_LABEL: &str = "io.github.firsttris.stellwerk.agent";
pub const TASK_NAME: &str = "Stellwerk\\Agent";
/// The windowless agent on Windows; a console program started at logon would open a window.
pub const BACKGROUND_EXE: &str = "stellwerk-agent-background.exe";

/// A systemd user unit (systemd.service(5)); `%` is systemd's specifier character.
pub fn systemd_unit(service: &Service) -> String {
    let quote = |path: &Path| format!("\"{}\"", path.display().to_string().replace('%', "%%"));
    format!(
        "[Unit]\n\
         Description=Stellwerk agent: keeps Syncthing at the state the Zentrale sets\n\
         Wants=network-online.target\n\
         After=network-online.target\n\
         \n\
         [Service]\n\
         ExecStart={} --data-dir {} run\n\
         Restart=on-failure\n\
         RestartSec=10\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        quote(&service.exe),
        quote(&service.data_dir),
    )
}

/// A launchd agent (launchd.plist(5)), logging into the data directory.
pub fn launchd_plist(service: &Service) -> String {
    let path = |path: &Path| xml_escape(&path.display().to_string());
    let log = service.data_dir.join("agent.log");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LAUNCHD_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--data-dir</string>
    <string>{}</string>
    <string>run</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>StandardOutPath</key>
  <string>{}</string>
  <key>StandardErrorPath</key>
  <string>{}</string>
</dict>
</plist>
"#,
        path(&service.exe),
        path(&service.data_dir),
        path(&log),
        path(&log),
    )
}

/// A Task Scheduler task (schema 1.2) that starts the windowless agent at the user's logon,
/// as that user, without stored password or elevation. `exe` is the background binary, `user` is
/// `DOMAIN\name`.
///
/// Was den Agenten nach einem Update oder einem Absturz wieder startet, ist der Auslöser, der sich
/// jede Minute wiederholt; `IgnoreNew` lässt ihn nichts tun, solange der Agent läuft. Auf
/// `RestartOnFailure` allein ist kein Verlass: Die Aufgabenplanung soll einen Lauf, der mit einem
/// Fehlercode endet, als abgeschlossen werten.
pub fn task_xml(exe: &Path, data_dir: &Path, user: &str) -> String {
    let exe = xml_escape(&exe.display().to_string());
    let data_dir = xml_escape(&data_dir.display().to_string());
    let user = xml_escape(user);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Stellwerk agent: keeps Syncthing at the state the Zentrale sets</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
    <TimeTrigger>
      <Repetition>
        <Interval>PT1M</Interval>
        <StopAtDurationEnd>false</StopAtDurationEnd>
      </Repetition>
      <StartBoundary>2020-01-01T00:00:00</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>999</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--data-dir "{data_dir}"</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Ob die eingerichtete Aufgabe, wie `schtasks /Query /XML` sie ausgibt, noch den Auslöser nicht
/// hat, der sich wiederholt. Eine, die jemand deaktiviert hat, bleibt, wie sie ist.
pub fn task_is_outdated(xml: &str) -> bool {
    let xml = xml.replace('\0', "");
    !xml.contains("<TimeTrigger>") && !xml.contains("<Enabled>false</Enabled>")
}

/// Ob jemand die Aufgabe als Ganzes deaktiviert hat, nicht nur einen ihrer Auslöser.
pub fn task_is_disabled(xml: &str) -> bool {
    let xml = xml.replace('\0', "");
    xml.split_once("<Settings>")
        .is_some_and(|(_, settings)| settings.contains("<Enabled>false</Enabled>"))
}

/// Ob die Aufgabe einen Agenten für dieses Datenverzeichnis startet. In welcher Kodierung
/// `schtasks` schreibt, hängt vom System ab, und was die Codepage nicht kennt, wird zu `?`; in
/// Codepage 932 ist `\` auch das zweite Byte mancher Zeichen. Verglichen werden deshalb die Stücke
/// aus ASCII, und dazwischen darf nur stehen, was aus den übrigen Zeichen geworden sein kann.
pub fn task_is_for(xml: &str, data_dir: &Path) -> bool {
    let xml = xml.replace('\0', "").replace("&quot;", "\"");
    let Some(found) = xml
        .split_once("--data-dir \"")
        .and_then(|(_, rest)| rest.split_once("\"</Arguments>"))
        .map(|(found, _)| found)
    else {
        return false;
    };
    let wanted = xml_escape(&data_dir.display().to_string());
    let (Some(start), Some(end)) = (
        wanted.find(|c: char| !c.is_ascii()),
        wanted.rfind(|c: char| !c.is_ascii()),
    ) else {
        return found == wanted;
    };
    let (head, rest) = wanted.split_at(start);
    let (middle, tail) = rest.split_at(end - start);
    let tail = tail.trim_start_matches(|c: char| !c.is_ascii());
    let Some(between) = found
        .strip_prefix(head)
        .and_then(|rest| rest.strip_suffix(tail))
    else {
        return false;
    };
    // Höchstens vier Bytes je Zeichen; `middle` ist ohne das letzte.
    let fits = (1..=4 * (middle.chars().count() + 1)).contains(&between.chars().count());
    fits && in_order(between, middle)
}

/// Ein Zeichen allein kann in einem fremden aufgegangen sein, ein längeres Stück nicht.
const PIECE: usize = 3;

/// Ob die längeren Stücke aus ASCII von `wanted` in dieser Reihenfolge in `text` stehen.
fn in_order(text: &str, wanted: &str) -> bool {
    wanted
        .split(|c: char| !c.is_ascii())
        .filter(|piece| piece.len() >= PIECE)
        .try_fold(text, |rest, piece| {
            rest.split_once(piece).map(|(_, after)| after)
        })
        .is_some()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> Service {
        Service {
            exe: "/home/ann/.local/bin/stellwerk-agent".into(),
            data_dir: "/home/ann/.local/share/stellwerk agent 100%".into(),
        }
    }

    #[test]
    fn the_unit_runs_the_agent_with_its_data_dir() {
        let unit = systemd_unit(&service());
        assert!(unit.contains(
            "ExecStart=\"/home/ann/.local/bin/stellwerk-agent\" --data-dir \"/home/ann/.local/share/stellwerk agent 100%%\" run\n"
        ));
        assert!(unit.contains("WantedBy=default.target"));
    }

    #[test]
    fn the_plist_lists_every_argument() {
        let plist = launchd_plist(&service());
        assert!(plist.contains(
            "<string>/home/ann/.local/bin/stellwerk-agent</string>\n    <string>--data-dir</string>\n    <string>/home/ann/.local/share/stellwerk agent 100%</string>\n    <string>run</string>"
        ));
        let log = service().data_dir.join("agent.log");
        assert!(plist.contains(&format!("<string>{}</string>", log.display())));
    }

    const DATA: &str = r"C:\Users\Jörg & Bob\AppData\Local\stellwerk-agent";

    /// Die Aufgabe, wie Agenten bis v0.5.0 sie einrichteten.
    fn old_task() -> String {
        let xml = task_xml(Path::new(r"C:\agent.exe"), Path::new(DATA), "PC\\Jörg");
        let start = xml.find("    <TimeTrigger>").unwrap();
        let end = xml.find("  </Triggers>").unwrap();
        format!("{}{}", &xml[..start], &xml[end..])
    }

    #[test]
    fn the_task_tries_every_minute_and_starts_no_second_agent() {
        let xml = task_xml(Path::new(r"C:\agent.exe"), Path::new(DATA), "PC\\Ann");
        let trigger = &xml[xml.find("<TimeTrigger>").unwrap()..xml.find("</TimeTrigger>").unwrap()];
        assert!(trigger.contains("<Interval>PT1M</Interval>"));
        assert!(!trigger.contains("<Duration>"), "it would stop repeating");
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
    }

    #[test]
    fn only_the_task_of_an_older_agent_is_replaced() {
        let data = Path::new(DATA);
        let current = task_xml(Path::new(r"C:\agent.exe"), data, "PC\\Jörg");
        assert!(task_is_for(&current, data) && !task_is_outdated(&current));
        assert!(task_is_for(&old_task(), data) && task_is_outdated(&old_task()));
        assert!(!task_is_for(&old_task(), Path::new(r"D:\other")));
        let disabled = old_task().replace("<Settings>", "<Settings><Enabled>false</Enabled>");
        assert!(!task_is_outdated(&disabled));
        assert!(task_is_disabled(&disabled) && !task_is_disabled(&current));
        let trigger = current.replace("<Enabled>true</Enabled>", "<Enabled>false</Enabled>");
        assert!(trigger != current && !task_is_disabled(&trigger));
    }

    /// Die alte Aufgabe für `data`, von `encode` so geschrieben, wie `schtasks` es täte.
    fn recognized(data: &str, wanted: &str, encode: impl Fn(char) -> Vec<u8>) -> bool {
        let bytes: Vec<u8> = old_task()
            .replace(&xml_escape(DATA), &xml_escape(data))
            .chars()
            .flat_map(encode)
            .collect();
        let read = String::from_utf8_lossy(&bytes);
        task_is_outdated(&read) && task_is_for(&read, Path::new(wanted))
    }

    fn utf16(c: char) -> Vec<u8> {
        let units = c.encode_utf16(&mut [0; 2]).to_vec();
        units.into_iter().flat_map(u16::to_le_bytes).collect()
    }

    /// Latin-1; was es nicht kennt, wird zu `?`.
    fn latin1(c: char) -> Vec<u8> {
        vec![u8::try_from(c).unwrap_or(b'?')]
    }

    /// Codepage 932, so weit die Tests sie brauchen: U+8868 ist 0x95 0x5C, und 0x5C ist `\`.
    fn shift_jis(c: char) -> Vec<u8> {
        match c {
            '\u{8868}' => vec![0x95, 0x5C],
            c => latin1(c),
        }
    }

    /// Umgeleitet schreibt `schtasks` je nach System in der Codepage der Konsole oder in UTF-16.
    #[test]
    fn the_task_is_recognized_in_any_encoding() {
        let of = |name: &str| format!("C:\\Users\\{name}\\AppData\\Local\\stellwerk-agent");
        for name in [
            "Jörg & Bob",
            "Łukasz",
            "\u{8868}",
            "Zoë \u{8868} Łukasz",
            "Ann",
        ] {
            for encode in [utf16, latin1, shift_jis] {
                assert!(recognized(&of(name), &of(name), encode), "{name}");
            }
        }
    }

    #[test]
    fn another_data_directory_is_not_mistaken_for_this_one() {
        let of = |name: &str| format!("C:\\Users\\{name}\\AppData\\Local\\stellwerk-agent");
        for (task, mine) in [
            (of("Łukasz"), of("Łucja")),
            (of("Łukasz"), of("Ann")),
            (of("Ann"), of("Łukasz")),
            (of("Ł\\with\\more\\directories"), of("Ł")),
            (format!("{}2", of("Łukasz")), of("Łukasz")),
        ] {
            assert!(!recognized(&task, &mine, latin1), "{task} for {mine}");
        }
    }

    #[test]
    fn the_task_starts_at_logon_as_the_user() {
        let xml = task_xml(
            Path::new(
                r"C:\Users\Ann & Bob\AppData\Local\Programs\Stellwerk\stellwerk-agent-background.exe",
            ),
            Path::new(r"C:\Users\Ann & Bob\AppData\Local\stellwerk-agent"),
            r"PC\Ann & Bob",
        );
        assert!(xml.contains(r"<UserId>PC\Ann &amp; Bob</UserId>"));
        assert!(xml.contains(r#"<Arguments>--data-dir "C:\Users\Ann &amp; Bob\AppData\Local\stellwerk-agent"</Arguments>"#));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
    }
}
