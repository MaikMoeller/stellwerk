use super::*;

const NEW: &str = "0.6.0";

/// Der Agent `NEW` nach dem Update von 0.5.0, mit der vorigen Version daneben.
struct Device {
    dir: tempfile::TempDir,
    exe: PathBuf,
}

impl Device {
    fn updated() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("bin").join("stellwerk-agent");
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        let device = Self { dir, exe };
        expect(device.data(), &device.me("0.5.0", "v2.2.0"), NEW).unwrap();
        for (exe, previous) in device.programs() {
            std::fs::write(exe, "new").unwrap();
            std::fs::write(previous, "old").unwrap();
        }
        device
    }

    /// Jedes Programm und seine vorige Version.
    fn programs(&self) -> Vec<(PathBuf, PathBuf)> {
        let names: &[(&str, &str)] = if cfg!(windows) {
            &[
                ("stellwerk-agent.exe", "stellwerk-agent.old.exe"),
                (
                    "stellwerk-agent-background.exe",
                    "stellwerk-agent-background.old.exe",
                ),
            ]
        } else {
            &[("stellwerk-agent", "stellwerk-agent.previous")]
        };
        let bin = self.exe.parent().unwrap();
        names
            .iter()
            .map(|(exe, previous)| (bin.join(exe), bin.join(previous)))
            .collect()
    }

    fn data(&self) -> &Path {
        self.dir.path()
    }

    fn me(&self, version: &str, syncthing: &str) -> Me {
        Me {
            exe: self.exe.clone(),
            version: version.into(),
            syncthing: syncthing.into(),
        }
    }

    fn start(&self) -> anyhow::Result<Option<Trial>> {
        begin(self.data(), self.me(NEW, "v2.2.0"), TIMES)
    }

    fn installed(&self) -> String {
        std::fs::read_to_string(&self.programs()[0].0).unwrap()
    }

    fn keeps_previous(&self) -> bool {
        self.programs()
            .iter()
            .all(|(_, previous)| previous.exists())
    }
}

/// Lässt die Probezeit `time` lang laufen.
async fn watch_for(trial: Trial, link: Link, time: Duration) {
    let (_feed, status) = watch::channel(Status {
        link,
        ..Status::default()
    });
    let _ = tokio::time::timeout(time, trial.watch(status)).await;
}

#[test]
fn a_version_that_keeps_failing_gives_way_to_the_previous_one() {
    let device = Device::updated();
    for _ in 0..FAILED_STARTS {
        assert!(device.start().unwrap().is_some());
        assert_eq!(device.installed(), "new");
    }
    let error = device.start().unwrap_err();
    assert!(error.to_string().contains("back to 0.5.0"), "{error:#}");
    assert_eq!(device.installed(), "old");

    // Der alte Agent räumt auf und zählt nichts mehr: keine Schleife.
    assert!(
        begin(device.data(), device.me("0.5.0", "v2.2.0"), TIMES)
            .unwrap()
            .is_none()
    );
    assert_eq!(load(device.data()), None);
    assert_eq!(device.installed(), "old");
}

#[test]
fn a_stopped_agent_did_not_fail() {
    let device = Device::updated();
    for _ in 0..FAILED_STARTS * 3 {
        device.start().unwrap().unwrap().stopped();
    }
    assert_eq!(device.installed(), "new");
}

/// Er läuft, kommt aber nicht zum Server, und wird immer wieder hart beendet.
#[tokio::test(start_paused = true)]
async fn an_unreachable_server_brings_nothing_back() {
    let device = Device::updated();
    for _ in 0..FAILED_STARTS * 3 {
        let trial = device.start().unwrap().unwrap();
        watch_for(trial, Link::Offline, TIMES.standing * 2).await;
    }
    assert_eq!(device.installed(), "new");
    assert!(device.keeps_previous(), "not proven yet");
}

#[tokio::test(start_paused = true)]
async fn a_welcome_ends_the_trial() {
    let device = Device::updated();
    let trial = device.start().unwrap().unwrap();
    watch_for(trial.clone(), Link::Connected, TIMES.after_welcome / 2).await;
    assert!(device.keeps_previous(), "it may still fail on the state");
    watch_for(trial, Link::Connected, TIMES.after_welcome * 2).await;
    assert!(!device.keeps_previous());
    assert!(device.start().unwrap().is_none());
}

/// Das ältere Syncthing läse die Daten nicht mehr, die das neuere angefasst hat.
#[test]
fn a_newer_syncthing_leaves_no_way_back() {
    let device = Device::updated();
    for _ in 0..FAILED_STARTS * 2 {
        let trial = begin(device.data(), device.me(NEW, "v2.3.0"), TIMES).unwrap();
        assert!(trial.is_some());
    }
    assert_eq!(device.installed(), "new");
    assert!(device.keeps_previous(), "kept for a repair by hand");
}

#[test]
fn a_missing_previous_version_does_not_keep_the_new_one_from_starting() {
    let device = Device::updated();
    for (_, previous) in device.programs() {
        std::fs::remove_file(previous).unwrap();
    }
    for _ in 0..FAILED_STARTS * 2 {
        assert!(device.start().unwrap().is_some());
    }
    assert_eq!(device.installed(), "new");
}

/// Eine noch neuere Version, von Hand installiert.
#[test]
fn another_version_is_not_on_trial() {
    let device = Device::updated();
    let trial = begin(device.data(), device.me("0.7.0", "v2.2.0"), TIMES).unwrap();
    assert!(trial.is_none());
    assert_eq!(load(device.data()), None);
    assert!(!device.keeps_previous());
}

/// Ein Update aus der Probezeit heraus gehört der nächsten Version.
#[tokio::test(start_paused = true)]
async fn the_end_of_a_trial_leaves_the_next_update_alone() {
    let device = Device::updated();
    let trial = device.start().unwrap().unwrap();
    expect(device.data(), &device.me(NEW, "v2.2.0"), "0.7.0").unwrap();
    watch_for(trial, Link::Connected, TIMES.after_welcome * 2).await;
    assert_eq!(load(device.data()).unwrap().to, "0.7.0");
    assert!(device.keeps_previous());
}

#[test]
fn a_failed_update_during_the_trial_keeps_the_way_back() {
    let device = Device::updated();
    device.start().unwrap().unwrap();
    expect(device.data(), &device.me(NEW, "v2.2.0"), "0.7.0").unwrap();
    withdraw(device.data());
    let went_back = (0..FAILED_STARTS * 2).any(|_| device.start().is_err());
    assert!(went_back, "{:?}", load(device.data()));
    assert_eq!(device.installed(), "old");
}

/// Der Agent endet hart, während das nächste Update noch lädt.
#[test]
fn an_update_cut_short_during_the_trial_keeps_the_way_back() {
    let device = Device::updated();
    device.start().unwrap().unwrap();
    expect(device.data(), &device.me(NEW, "v2.2.0"), "0.7.0").unwrap();
    assert!(device.start().unwrap().is_some());
    assert_eq!(load(device.data()).unwrap().starts, 2);
    assert!(device.keeps_previous());
}
