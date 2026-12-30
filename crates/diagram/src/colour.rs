//! How alike two line colours look: the distance in `OKLab`, for normal vision and for the three colour-vision
//! deficiencies simulated with the severity 1.0 matrices of Machado, Oliveira and Fernandes (2009).

/// The threshold under which two colours look alike (Euclidean distance in `OKLab`, lightness 0 to 1). It stands for
/// the role palette's rule of CIE76 delta E 10 ("clearly different at a glance"): one CSS `OKLab` just-noticeable
/// difference is 0.02 against about 2.3 in CIE76, a ratio near 100.
pub const ALIKE: f64 = 0.10;

/// Rows of a 3x3 matrix applied to linear RGB.
type Matrix = [[f64; 3]; 3];

const PROTANOPIA: Matrix = [
    [0.152_286, 1.052_583, -0.204_868],
    [0.114_503, 0.786_281, 0.099_216],
    [-0.003_882, -0.048_116, 1.051_998],
];
const DEUTERANOPIA: Matrix = [
    [0.367_322, 0.860_646, -0.227_968],
    [0.280_085, 0.672_501, 0.047_413],
    [-0.011_820, 0.042_940, 0.968_881],
];
const TRITANOPIA: Matrix = [
    [1.255_528, -0.076_749, -0.178_779],
    [-0.078_411, 0.930_809, 0.147_602],
    [0.004_733, 0.691_367, 0.303_900],
];

/// Who is looking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vision {
    /// Trichromatic sight.
    Normal,
    /// No long-wave (red) cones.
    Protanopia,
    /// No medium-wave (green) cones.
    Deuteranopia,
    /// No short-wave (blue) cones.
    Tritanopia,
}

impl Vision {
    /// Every vision a colour pair is checked for, normal sight first.
    pub const ALL: [Self; 4] = [
        Self::Normal,
        Self::Protanopia,
        Self::Deuteranopia,
        Self::Tritanopia,
    ];

    /// The name used in messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal vision",
            Self::Protanopia => "protanopia",
            Self::Deuteranopia => "deuteranopia",
            Self::Tritanopia => "tritanopia",
        }
    }

    const fn matrix(self) -> Option<&'static Matrix> {
        match self {
            Self::Normal => None,
            Self::Protanopia => Some(&PROTANOPIA),
            Self::Deuteranopia => Some(&DEUTERANOPIA),
            Self::Tritanopia => Some(&TRITANOPIA),
        }
    }
}

fn dot(row: [f64; 3], v: [f64; 3]) -> f64 {
    row.iter().zip(v).map(|(a, b)| a * b).sum()
}

/// `#RRGGBB` as linear RGB, or `None` for any other text.
fn linear(colour: &str) -> Option<[f64; 3]> {
    let hex = colour.strip_prefix('#').filter(|h| h.len() == 6)?;
    let channel = |at: usize| {
        let byte = u8::from_str_radix(hex.get(at..at + 2)?, 16).ok()?;
        let c = f64::from(byte) / 255.0;
        Some(if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        })
    };
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Linear RGB to `OKLab` (Ottosson 2020).
fn oklab(rgb: [f64; 3]) -> [f64; 3] {
    let lms = [
        [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
        [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
        [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
    ]
    .map(|row| dot(row, rgb).cbrt());
    [
        [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
        [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
        [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
    ]
    .map(|row| dot(row, lms))
}

fn seen(rgb: [f64; 3], vision: Vision) -> [f64; 3] {
    oklab(
        vision
            .matrix()
            .map_or(rgb, |m| m.map(|row| dot(row, rgb).clamp(0.0, 1.0))),
    )
}

/// The `OKLab` distance between two `#RRGGBB` colours as `vision` sees them; `None` when either is not one.
#[must_use]
pub fn distance(a: &str, b: &str, vision: Vision) -> Option<f64> {
    let (a, b) = (seen(linear(a)?, vision), seen(linear(b)?, vision));
    Some(
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>()
            .sqrt(),
    )
}

/// The smallest distance between two `#RRGGBB` colours over [`Vision::ALL`] and the vision with it; `None` when either
/// is not one.
#[must_use]
pub fn closest(a: &str, b: &str) -> Option<(f64, Vision)> {
    let mut worst: Option<(f64, Vision)> = None;
    for vision in Vision::ALL {
        let d = distance(a, b, vision)?;
        if worst.is_none_or(|w| d < w.0) {
            worst = Some((d, vision));
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(a: &str, b: &str, vision: Vision) -> f64 {
        distance(a, b, vision).expect("two colours")
    }

    #[test]
    fn oklab_spans_black_to_white_by_one() {
        assert!((at("#000000", "#FFFFFF", Vision::Normal) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn red_and_green_close_up_for_a_deuteranope() {
        let normal = at("#C0392B", "#4E7D1E", Vision::Normal);
        let deutan = at("#C0392B", "#4E7D1E", Vision::Deuteranopia);
        assert!(deutan < normal / 2.0, "{deutan} {normal}");
    }

    #[test]
    fn okabe_ito_blue_and_orange_stay_apart_for_every_vision() {
        for vision in Vision::ALL {
            assert!(
                at("#0072B2", "#E69F00", vision) > ALIKE,
                "{}",
                vision.name()
            );
        }
    }

    #[test]
    fn what_is_not_a_colour_has_no_distance() {
        assert_eq!(distance("red", "#000000", Vision::Normal), None);
    }
}
