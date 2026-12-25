//! Syncthing's time tags `YYYYMMDD-HHMMSS`, in conflict copies and version names. Syncthing
//! writes and reads them in the local time of its machine (lib/model/folder_sendrecv.go,
//! `conflictName`: `time.Now().Format`; lib/versioner/util.go: `ParseInLocation(…,
//! time.Local)`), so every function here takes that machine's [`Offset`].

use super::split_path;

/// The offset of local time from UTC in seconds (east positive) at an instant given in seconds
/// since the epoch; passed in, so the functions stay pure and the zone comes from the caller.
pub type Offset = dyn Fn(i64) -> i64;

/// The [`Offset`] of a machine on UTC.
pub fn utc(_: i64) -> i64 {
    0
}

/// `YYYYMMDD-HHMMSS` in local time as seconds since the epoch.
pub fn parse_tag(tag: &str, offset: &Offset) -> Option<i64> {
    civil_seconds(tag).map(|local| utc_from_local(local, offset))
}

/// Local clock reading → UTC: the offset is looked up at a first guess and once more at the
/// result, which settles it on both sides of a change to or from daylight saving time. A time
/// that does not exist (skipped hour) or exists twice (repeated hour) gets one of the two
/// candidates; Syncthing has the same ambiguity.
fn utc_from_local(local: i64, offset: &Offset) -> i64 {
    let guess = local - offset(local);
    local - offset(guess)
}

/// `YYYYMMDD-HHMMSS` as seconds since the epoch of that clock reading, without a zone.
fn civil_seconds(tag: &str) -> Option<i64> {
    let digits = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<i64>().ok())?
    };
    // Ohne ASCII träfen die Schnitte unten mitten in ein Zeichen.
    if !tag.is_ascii() || tag.len() != 15 || tag.as_bytes()[8] != b'-' {
        return None;
    }
    let (year, month, day) = (
        digits(&tag[0..4])?,
        digits(&tag[4..6])?,
        digits(&tag[6..8])?,
    );
    let (hour, minute, second) = (
        digits(&tag[9..11])?,
        digits(&tag[11..13])?,
        digits(&tag[13..15])?,
    );
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Seconds since the epoch as `YYYYMMDD-HHMMSS` in local time, Syncthing's version tag.
pub fn format_tag(seconds: i64, offset: &Offset) -> String {
    let local = seconds + offset(seconds);
    let (days, rest) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// `name.ext` → (`name`, `.ext`) nach Gos `filepath.Ext`: Auch ein führender Punkt beginnt die
/// Endung, `.env` ist nur Endung.
pub(super) fn go_ext(file: &str) -> (&str, &str) {
    file.split_at(file.rfind('.').unwrap_or(file.len()))
}

/// `dir/name.ext` → `dir/name~tag.ext`, as Syncthing tags versions (lib/versioner/util.go,
/// `TagFilename`); it finds a version to restore only under this name.
pub fn tag_filename(path: &str, tag: &str) -> String {
    let (dir, file) = split_path(path);
    let (stem, ext) = go_ext(file);
    format!("{dir}{stem}~{tag}{ext}")
}

/// The tag of a version from the time Syncthing lists it with. That time is the tag read in the
/// hub's local time and printed in it (lib/versioner/util.go, `ParseInLocation(…, time.Local)`),
/// so its clock reading is the tag. `None` for a time that is not such a reading.
pub(super) fn version_tag(version_time: &str) -> Option<String> {
    let clock = version_time.get(..19)?;
    let bytes = clock.as_bytes();
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if !clock.is_ascii() || !separators.iter().all(|&(at, sep)| bytes[at] == sep) {
        return None;
    }
    let tag = format!(
        "{}{}{}-{}{}{}",
        &clock[0..4],
        &clock[5..7],
        &clock[8..10],
        &clock[11..13],
        &clock[14..16],
        &clock[17..19]
    );
    civil_seconds(&tag).map(|_| tag)
}

/// The file of a version in `.stversions`, relative to it, from the path and the time Syncthing
/// lists the version with.
pub fn version_file(path: &str, version_time: &str) -> Option<String> {
    version_tag(version_time).map(|tag| tag_filename(path, &tag))
}

// Howard Hinnant's algorithms for the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_round_trip_and_match_known_dates() {
        assert_eq!(parse_tag("19700101-000000", &utc), Some(0));
        assert_eq!(parse_tag("20000301-000000", &utc), Some(951_868_800));
        for seconds in [0, 951_868_800, 1_791_798_071] {
            assert_eq!(parse_tag(&format_tag(seconds, &utc), &utc), Some(seconds));
        }
        assert_eq!(parse_tag("20261312-000000", &utc), None);
        assert_eq!(
            tag_filename("a/b/config.ts", "20261012-103112"),
            "a/b/config~20261012-103112.ts"
        );
        assert_eq!(
            tag_filename(".bashrc", "20261012-103112"),
            "~20261012-103112.bashrc",
            "Go's filepath.Ext: a leading dot starts the extension"
        );
    }

    /// Ein Gerät kann jeden Dateinamen synchronisieren; hier läge ein Schnitt mitten im Zeichen.
    #[test]
    fn a_tag_with_other_characters_than_ascii_is_no_time() {
        for tag in ["123é567-103112", "2026122é-10311", "20261221-1é311"] {
            assert_eq!(parse_tag(tag, &utc), None, "{tag}");
        }
        assert_eq!(version_file("a.txt", "202é-12-13T21:40:05"), None);
    }

    #[test]
    fn version_files_are_named_like_syncthing_finds_them() {
        let at = "2026-12-13T21:40:05+01:00";
        assert_eq!(
            version_file("a/b/config.ts", at).as_deref(),
            Some("a/b/config~20261213-214005.ts")
        );
        assert_eq!(
            version_file("Makefile", "2026-12-13T21:40:05Z").as_deref(),
            Some("Makefile~20261213-214005")
        );
        assert_eq!(
            version_file("archive.tar.gz", at).as_deref(),
            Some("archive.tar~20261213-214005.gz")
        );
        // Go's filepath.Ext: a leading dot starts the extension.
        assert_eq!(
            version_file(".bashrc", at).as_deref(),
            Some("~20261213-214005.bashrc")
        );
        for bad in [
            "",
            "2026-12-13",
            "2026-13-13T21:40:05Z",
            "2026/12/13T21:40:05Z",
            "../../x/y/zzzzzzzz",
        ] {
            assert_eq!(version_file("a.txt", bad), None, "{bad}");
        }
    }

    /// Central European Time: UTC+1, from the last Sunday of March 01:00 UTC to the last Sunday
    /// of October 01:00 UTC UTC+2 (in 2026: 29 March, 25 October).
    fn berlin(seconds: i64) -> i64 {
        let summer = 1_774_746_000..1_792_890_000;
        if summer.contains(&seconds) {
            7_200
        } else {
            3_600
        }
    }

    #[test]
    fn tags_are_local_time_of_the_server() {
        // 10:30 in Berlin: in December 09:30 UTC, in July 08:30 UTC.
        assert_eq!(parse_tag("20261221-103000", &berlin), Some(1_797_845_400));
        assert_eq!(parse_tag("20260701-103000", &berlin), Some(1_782_894_600));
        assert_eq!(format_tag(1_797_845_400, &berlin), "20261221-103000");
        assert_eq!(format_tag(1_782_894_600, &berlin), "20260701-103000");
        // Around the changes: the last minute of winter time and the first of summer time; the
        // last second before the repeated hour 02:00–02:59 in October and the first after it.
        for seconds in [
            1_774_745_940,
            1_774_746_000,
            1_792_890_000 - 3_601,
            1_792_890_000 + 3_600,
        ] {
            assert_eq!(
                parse_tag(&format_tag(seconds, &berlin), &berlin),
                Some(seconds)
            );
        }
        // 02:30 exists twice that night: either is right.
        let repeated = parse_tag("20261025-023000", &berlin).unwrap();
        assert!(
            [1_792_888_200, 1_792_891_800].contains(&repeated),
            "{repeated}"
        );
    }
}
