//! Das Admin-Passwort für `stellwerk set-password` lesen: am Terminal zweimal und ohne Echo,
//! damit es nicht im Fenster und in seinem Verlauf steht; aus einer Pipe (`docker exec -i`,
//! Skripte) eine Zeile wie bisher.

use std::io::{self, BufRead, IsTerminal, Write};

/// Liest das Passwort von der Standardeingabe.
pub fn read_password() -> anyhow::Result<String> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        let first = ask("New admin password: ", &stdin)?;
        let second = ask("Repeat it: ", &stdin)?;
        confirmed(first, &second)
    } else {
        eprintln!("New admin password (one line):");
        Ok(read_line(&mut stdin.lock())?)
    }
}

/// Eine Zeile ohne den Zeilenumbruch am Ende (`\n` oder `\r\n`).
pub fn read_line(input: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

/// Das Passwort, wenn beide Eingaben gleich sind; die Mindestlänge prüft `hash_password`.
pub fn confirmed(first: String, second: &str) -> anyhow::Result<String> {
    anyhow::ensure!(first == second, "the two passwords differ, nothing changed");
    Ok(first)
}

fn ask(prompt: &str, stdin: &io::Stdin) -> anyhow::Result<String> {
    eprint!("{prompt}");
    io::stderr().flush()?;
    let _quiet = echo::EchoOff::new(stdin)?;
    Ok(read_line(&mut stdin.lock())?)
}

#[cfg(unix)]
mod echo {
    use std::io;
    use std::os::fd::{AsFd, BorrowedFd};

    use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};

    /// Schaltet das Echo des Terminals ab, solange der Wert lebt. `ECHONL` lässt den
    /// Zeilenumbruch nach Enter stehen, damit die nächste Ausgabe in einer neuen Zeile beginnt.
    pub struct EchoOff<'a> {
        terminal: BorrowedFd<'a>,
        before: Termios,
    }

    impl<'a> EchoOff<'a> {
        pub fn new(terminal: &'a impl AsFd) -> io::Result<Self> {
            let terminal = terminal.as_fd();
            let before = tcgetattr(terminal)?;
            let mut quiet = before.clone();
            quiet.local_modes.remove(LocalModes::ECHO);
            quiet.local_modes.insert(LocalModes::ECHONL);
            tcsetattr(terminal, OptionalActions::Now, &quiet)?;
            Ok(Self { terminal, before })
        }
    }

    impl Drop for EchoOff<'_> {
        fn drop(&mut self) {
            let _ = tcsetattr(self.terminal, OptionalActions::Now, &self.before);
        }
    }
}

#[cfg(not(unix))]
mod echo {
    /// Die Zentrale läuft unter Linux (Image, Quadlet, Programm); ohne `unsafe` gibt es unter
    /// Windows keinen Weg, das Echo abzuschalten, die Eingabe bleibt dort sichtbar.
    pub struct EchoOff;

    impl EchoOff {
        pub fn new<T>(_terminal: &T) -> std::io::Result<Self> {
            Ok(Self)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_loses_its_line_break_only() {
        let read = |text: &str| read_line(&mut text.as_bytes()).unwrap();
        assert_eq!(read("secret\n"), "secret");
        assert_eq!(read("secret\r\n"), "secret");
        assert_eq!(read(" with spaces \n"), " with spaces ");
        assert_eq!(read("no break"), "no break");
        assert_eq!(read("first\nsecond\n"), "first");
    }

    #[test]
    fn two_different_entries_are_rejected() {
        assert_eq!(confirmed("same".into(), "same").unwrap(), "same");
        assert!(confirmed("one".into(), "two").is_err());
        assert!(confirmed("one".into(), "one ").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_echo_is_off_while_asking_and_back_on_afterwards() {
        use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
        use rustix::termios::{LocalModes, tcgetattr};

        let controller = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&controller).unwrap();
        unlockpt(&controller).unwrap();
        let name = ptsname(&controller, Vec::new()).unwrap();
        let terminal = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name.to_str().unwrap())
            .unwrap();
        let echoes = || {
            tcgetattr(&terminal)
                .unwrap()
                .local_modes
                .contains(LocalModes::ECHO)
        };

        assert!(echoes());
        {
            let _quiet = echo::EchoOff::new(&terminal).unwrap();
            assert!(!echoes());
            assert!(
                tcgetattr(&terminal)
                    .unwrap()
                    .local_modes
                    .contains(LocalModes::ECHONL)
            );
        }
        assert!(echoes());
    }
}
