//! Syncthing device IDs: checked and brought into the normal form, without asking a Syncthing.
//!
//! Follows lib/protocol/deviceid.go (`UnmarshalText`, `String`) and lib/protocol/luhn.go: 52
//! characters of base32 for the 32 bytes, with a check digit after every 13. Syncthing also takes
//! an ID without check digits, in lower case, with other dashes, and with 0, 1 and 8 for the
//! letters they look like.

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// Characters per group that share a check digit.
const GROUP: usize = 13;
/// Characters without check digits.
const PLAIN: usize = 4 * GROUP;
/// Characters with check digits.
const CHECKED: usize = PLAIN + 4;

/// The normal form (`XXXXXXX-XXXXXXX-…`, eight blocks) of `text`, `None` when Syncthing would not
/// take it as a device ID. The empty ID, which Syncthing reads as 32 zero bytes, is none either.
pub fn canonical(text: &str) -> Option<String> {
    let values: Vec<u8> = text
        .trim_matches('=')
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(value)
        .collect::<Option<_>>()?;
    let mut plain = match values.len() {
        PLAIN => values,
        CHECKED => without_check_digits(&values)?,
        _ => return None,
    };
    // 52 × 5 bits are four more than 32 bytes; Go drops them when decoding.
    if let Some(last) = plain.last_mut() {
        *last &= 0b1_0000;
    }
    if plain.iter().all(|value| *value == 0) {
        return None;
    }
    let checked: Vec<u8> = plain
        .chunks(GROUP)
        .flat_map(|group| group.iter().copied().chain([check_digit(group)]))
        .map(|value| ALPHABET[usize::from(value)])
        .collect();
    let blocks: Vec<_> = checked.chunks(7).map(String::from_utf8_lossy).collect();
    Some(blocks.join("-"))
}

/// What a character stands for, 0 to 31.
fn value(c: char) -> Option<u8> {
    let c = match c.to_ascii_uppercase() {
        '0' => 'O',
        '1' => 'I',
        '8' => 'B',
        other => other,
    };
    let at = ALPHABET
        .iter()
        .position(|letter| char::from(*letter) == c)?;
    u8::try_from(at).ok()
}

fn without_check_digits(values: &[u8]) -> Option<Vec<u8>> {
    let groups = values.chunks(GROUP + 1).map(|group| {
        let (digit, group) = group.split_last()?;
        (check_digit(group) == *digit).then_some(group)
    });
    Some(groups.collect::<Option<Vec<_>>>()?.concat())
}

/// `luhn32`: every second value counts twice, in base 32.
fn check_digit(group: &[u8]) -> u8 {
    let sum: u32 = group
        .iter()
        .zip([1, 2].into_iter().cycle())
        .map(|(value, factor)| u32::from(*value) * factor)
        .map(|product| product / 32 + product % 32)
        .sum();
    u8::try_from((32 - sum % 32) % 32).expect("below 32")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORMAL: &str = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";

    /// `formatCases` in lib/protocol/deviceid_test.go.
    #[test]
    fn every_spelling_syncthing_takes_has_one_normal_form() {
        for text in [
            NORMAL,
            "P56IOI-7MZJNU-2IQGDR-EYDM2M-GTMGL3-BXNPQ6-W5BTBB-Z4TJXZ-WICQ",
            "P56IOI-7MZJNU2Y-IQGDR-EYDM2M-GTI-MGL3-BXNPQ6-W5BM-TBB-Z4TJXZ-WICQ2",
            "P56IOI7 MZJNU2I QGDREYD M2MGTMGL 3BXNPQ6W 5BTB BZ4T JXZWICQ",
            "P56IOI7MZJNU2IQGDREYDM2MGTMGL3BXNPQ6W5BTBBZ4TJXZWICQ",
            "P561017MZJNU2YIQGDREYDM2MGTIMGL3BXNPQ6W5BMT88Z4TJXZWICQ2",
            "p561017mzjnu2yiqgdreydm2mgtimgl3bxnpq6w5bmt88z4tjxzwicq2",
        ] {
            assert_eq!(canonical(text).as_deref(), Some(NORMAL), "{text}");
        }
    }

    /// `validateCases` ebendort; die leere ID gilt hier nicht.
    #[test]
    fn what_syncthing_refuses_is_none() {
        for text in [
            "",
            "a",
            "not-a-device-id",
            "P56IOI7MZJNU2IQGDREYDM2MGTMGL3BXNPQ6W5BTBBZ4TJXZWICQCCCC",
            "p56ioi7mzjnu2iqgdreydm2mgtmgl3bxnpq6w5btbbz4tjxzwicqCCCC",
            "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ3",
            "ä56IOI7MZJNU2IQGDREYDM2MGTMGL3BXNPQ6W5BTBBZ4TJXZWICQ",
            &"A".repeat(52),
        ] {
            assert_eq!(canonical(text), None, "{text}");
        }
    }

    /// Zufällige IDs und verfälschte, mit dem Ergebnis von `DeviceIDFromString` und `String` aus
    /// Syncthing v2.2.0.
    #[test]
    fn random_ids_come_out_as_from_syncthing() {
        for (text, expected) in [
            (
                "M3WL27G-DXIXS6L-RUR7LRI-2AHXJ3Z-FPETFED-QGVO5DE-XYSZGCW-T3A7MA2",
                Some("M3WL27G-DXIXS6L-RUR7LRI-2AHXJ3Z-FPETFED-QGVO5DE-XYSZGCW-T3A7MA2"),
            ),
            (
                "itef75l-bzuaebr-2cwmiet-qxdgahg-o3h7auo-k4idwmc-4qqubqp-b7vzyqt",
                Some("ITEF75L-BZUAEBR-2CWMIET-QXDGAHG-O3H7AUO-K4IDWMC-4QQUBQP-B7VZYQT"),
            ),
            (
                "YIR2Y3WVBZHFUJCTMFGL5YEOLKDTBTT7AEJFOBSVUW32PSSEZ52W",
                Some("YIR2Y3W-VBZHFUJ-JCTMFGL-5YEOLKD-DTBTT7A-EJFOBS7-VUW32PS-SEZ52QN"),
            ),
            (
                "6P7U2R1 61KP8Q5 1QVVLXA N1WWJNZ WRVL0J4 U8R4S4W ZX4124C TZN26AG==",
                Some("6P7U2RI-6IKPBQ5-IQVVLXA-NIWWJNZ-WRVLOJ4-UBR4S4W-ZX4I24C-TZN26AG"),
            ),
            (
                "8VXJ58M JGWUY10 15ZJCCN QRD8SA8 A7E673C APQ0N5T WW6J2K6 EQ2UCQM==",
                Some("BVXJ5BM-JGWUYIO-I5ZJCCN-QRDBSAB-A7E673C-APQON5T-WW6J2K6-EQ2UCQM"),
            ),
            (
                "RC7FG3A GJN5VU2 UMXEM3V 53TE315 0CF82E2 1HNLFX0 5FJHC8U VCRF6AY==",
                Some("RC7FG3A-GJN5VU2-UMXEM3V-53TE3I5-OCFB2E2-IHNLFXO-5FJHCBU-VCRF6AY"),
            ),
            (
                "N7DK53Y-JHDNOCH-FYJ5DE4-52ORXE7-ZDBFZL7-TZYXPD7-4WRLFID-ZEFN7AL",
                None,
            ),
            (
                "BGUQFU3VTBXVCAFT7Z3XXQG4BGODK35UVS5FZTSBKA3G7K6JA7HDD",
                None,
            ),
            (
                "SNZWQ4ZJNXMJZV5SU3BCTTYJDSYIL2SZXMDZ3542OQP3JBYBPKN4NW3W",
                None,
            ),
            ("3VYBKSOHDMD7AOQLP6IKZTO76AOQBFQMBCKETBFA4MP3HXEKCDA", None),
        ] {
            assert_eq!(canonical(text).as_deref(), expected, "{text}");
        }
    }

    /// Die vier überzähligen Bits am Ende fallen weg, wie in Go.
    #[test]
    fn surplus_bits_at_the_end_do_not_make_another_id() {
        let surplus = "P56IOI7MZJNU2IQGDREYDM2MGTMGL3BXNPQ6W5BTBBZ4TJXZWICR";
        assert_eq!(canonical(surplus).as_deref(), Some(NORMAL));
    }
}
