//! Das Tray-Icon, im Code gezeichnet: ein abgerundetes Quadrat in der Farbe des Zustands mit einem
//! weißen Ordner darin. Der Ordner sagt, welches Programm es ist: Spielstand trägt dasselbe Quadrat
//! in denselben Farben, aber mit einem Gamepad. Als Pixmaps im Protokoll übertragen, so kommt das
//! Icon mit dem Programm, und ein Update, das nur das Programm ersetzt, hält es richtig.

use std::sync::OnceLock;

use super::view::Look;

/// Ein quadratisches Bild: Breite, Höhe und ARGB32-Pixel in Netzwerk-Byte-Reihenfolge, wie
/// `org.kde.StatusNotifierItem` es überträgt (`a(iiay)`).
pub type Pixmap = (i32, i32, Vec<u8>);

/// Die Größen, nach denen Panels am häufigsten fragen; jedes nimmt die nächstliegende.
const SIZES: [u32; 5] = [16, 22, 32, 48, 64];
/// Abtastpunkte je Pixel und Achse, für glatte Kanten.
const SAMPLES: u32 = 4;

const LOOKS: [Look; 5] = [
    Look::Problem,
    Look::Waiting,
    Look::Offline,
    Look::Syncing,
    Look::InSync,
];

type Point = (f32, f32);

/// Ein Rechteck von `(links, oben)` bis `(rechts, unten)` mit dem Eckradius `radius`.
struct Rounded {
    from: Point,
    to: Point,
    radius: f32,
}

impl Rounded {
    fn contains(&self, (x, y): Point) -> bool {
        let nearest = |v: f32, lo: f32, hi: f32| v.clamp(lo + self.radius, hi - self.radius);
        let (dx, dy) = (
            x - nearest(x, self.from.0, self.to.0),
            y - nearest(y, self.from.1, self.to.1),
        );
        (self.from.0..=self.to.0).contains(&x)
            && (self.from.1..=self.to.1).contains(&y)
            && dx * dx + dy * dy <= self.radius * self.radius
    }
}

/// Das Quadrat, 1,5 vom Rand des 32×32-Kastens eingerückt wie bei Spielstand, damit beide Icons in
/// der Leiste gleich groß sind.
const BADGE: Rounded = Rounded {
    from: (1.5, 1.5),
    to: (30.5, 30.5),
    radius: 7.0,
};

/// Der Ordner: `M6.5 10.5a2 2 0 0 1 2-2h4.6l2.2 2.4h8.2a2 2 0 0 1 2 2v9.6a2 2 0 0 1-2 2H8.5a2 2 0
/// 0 1-2-2z`, als Körper, Reiter und die Schräge vom Reiter zum Körper.
fn in_folder(point: Point) -> bool {
    const BODY: Rounded = Rounded {
        from: (6.5, 10.9),
        to: (25.5, 24.5),
        radius: 2.0,
    };
    // Reicht bis zum Boden des Körpers, damit die linke Kante wie im Pfad gerade durchläuft und
    // zwischen Reiter und Körper keine Kerbe bleibt.
    const TAB: Rounded = Rounded {
        from: (6.5, 8.5),
        to: (12.5, 24.5),
        radius: 2.0,
    };
    BODY.contains(point) || TAB.contains(point) || in_slope(point)
}

/// Die Schräge des Reiters: das Viereck (10,5|8,5), (13,1|8,5), (15,3|10,9), (10,5|10,9).
fn in_slope((x, y): Point) -> bool {
    let on_left_of_slant = (x - 13.1) * (10.9 - 8.5) - (y - 8.5) * (15.3 - 13.1) <= 0.0;
    (10.5..=15.3).contains(&x) && (8.5..=10.9).contains(&y) && on_left_of_slant
}

/// Die Füllung, in den 600er-Tönen von Tailwind wie in der Oberfläche: grün synchron, blau beim
/// Synchronisieren, grau offline, orange beim Warten auf die Freigabe, rot bei einem Fehler.
fn colour(look: Look) -> [u8; 3] {
    match look {
        Look::InSync => [0x16, 0xa3, 0x4a],
        Look::Syncing => [0x25, 0x63, 0xeb],
        Look::Offline => [0x71, 0x71, 0x7a],
        Look::Waiting => [0xea, 0x58, 0x0c],
        Look::Problem => [0xdc, 0x26, 0x26],
    }
}

/// Ein Pixel: wie viele seiner Abtastpunkte im Quadrat und wie viele davon im Ordner liegen.
fn coverage((px, py): (u32, u32), scale: f32) -> (u32, u32) {
    let offset =
        |pixel: u32, sample: u32| (pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32) * scale;
    (0..SAMPLES * SAMPLES)
        .map(|i| (offset(px, i % SAMPLES), offset(py, i / SAMPLES)))
        .filter(|&point| BADGE.contains(point))
        .fold((0, 0), |(fill, white), point| {
            (fill + 1, white + u32::from(in_folder(point)))
        })
}

/// Zeichnet einen Zustand in einer Größe.
pub fn render(look: Look, size: u32) -> Pixmap {
    let [r, g, b] = colour(look);
    let scale = 32.0 / size as f32;
    let data = (0..size * size)
        .flat_map(|i| {
            let (fill, white) = coverage((i % size, i / size), scale);
            // Gerades (nicht vormultipliziertes) Alpha; der Ordner mischt von der Füllung zu Weiß.
            let mix = |c: u8| ((c as u32 * (fill - white) + 255 * white) / fill.max(1)) as u8;
            let alpha = (fill * 255 / (SAMPLES * SAMPLES)) as u8;
            [alpha, mix(r), mix(g), mix(b)]
        })
        .collect();
    (size as i32, size as i32, data)
}

/// Jede Größe eines Zustands, einmal je Prozess gezeichnet.
pub fn pixmaps(look: Look) -> Vec<Pixmap> {
    static DRAWN: OnceLock<Vec<(Look, Vec<Pixmap>)>> = OnceLock::new();
    DRAWN
        .get_or_init(|| {
            LOOKS
                .into_iter()
                .map(|l| (l, SIZES.iter().map(|&s| render(l, s)).collect()))
                .collect()
        })
        .iter()
        .find(|(l, _)| *l == look)
        .map(|(_, p)| p.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixmap: &Pixmap, x: i32, y: i32) -> [u8; 4] {
        let at = ((y * pixmap.0 + x) * 4) as usize;
        pixmap.2[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn every_size_is_square_argb() {
        let drawn = pixmaps(Look::InSync);
        assert_eq!(drawn.len(), SIZES.len());
        for (width, height, data) in &drawn {
            assert_eq!(width, height);
            assert_eq!(data.len(), (width * height * 4) as usize);
        }
    }

    #[test]
    fn a_square_in_the_state_colour_with_room_to_the_edge() {
        let drawn = render(Look::Problem, 32);
        // Die Ecken sind rund, und am Rand des Kastens bleibt Luft.
        assert_eq!(pixel(&drawn, 0, 0)[0], 0);
        assert_eq!(pixel(&drawn, 31, 31)[0], 0);
        assert_eq!(pixel(&drawn, 0, 16)[0], 0);
        // Gleich daneben, links vom Ordner, ist das Quadrat gefüllt.
        assert_eq!(pixel(&drawn, 3, 16), [255, 0xdc, 0x26, 0x26]);
    }

    #[test]
    fn every_state_shows_the_folder() {
        for look in LOOKS {
            let drawn = render(look, 32);
            let [r, g, b] = colour(look);
            // Im Körper des Ordners, im Reiter und rechts über dem Reiter, wo der Körper erst beginnt.
            assert_eq!(pixel(&drawn, 15, 17), [255, 255, 255, 255], "{look:?}");
            assert_eq!(pixel(&drawn, 8, 9), [255, 255, 255, 255], "{look:?}");
            assert_eq!(pixel(&drawn, 20, 8), [255, r, g, b], "{look:?}");
        }
    }

    /// Der Pfad hat links eine gerade Kante von y=10,5 bis 22,5 (nur oben und unten gerundet);
    /// zwischen Reiter und Körper darf keine Kerbe sein.
    #[test]
    fn the_left_edge_of_the_folder_is_straight() {
        for y in [11.2_f32, 11.7, 12.2] {
            assert!(in_folder((6.7, y)), "Kerbe bei (6,7|{y})");
        }
        // Bei 64 px deckt Pixel 13 den Streifen x 6,5..7 ab, im Pfad zur Hälfte weiß.
        let drawn = render(Look::Problem, 64);
        assert_eq!(pixel(&drawn, 13, 23), pixel(&drawn, 13, 30));
    }

    #[test]
    fn each_state_looks_different() {
        let drawn: Vec<Pixmap> = LOOKS.iter().map(|&l| render(l, 22)).collect();
        for (i, a) in drawn.iter().enumerate() {
            for b in drawn.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }
}
