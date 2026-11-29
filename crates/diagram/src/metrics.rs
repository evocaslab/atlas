//! Conservative text widths, so no label overflows its box. `DejaVu Sans` is the widest of the font stack
//! (`DejaVu Sans, Arial, Helvetica`); the widths below are its advances in 1/1000 em, rounded up per class.
//! The result is an upper bound for Arial and Helvetica too. Integer maths only: the layout stays byte-stable.

/// Advance of one character in 1/1000 em (`DejaVu Sans`, regular, rounded up).
const fn advance(c: char) -> u32 {
    match c {
        ' ' => 320,
        'i' | 'l' | 'і' | 'ї' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '’' => 290,
        'f' | 't' | 'r' | 'I' | '(' | ')' | '[' | ']' | '-' | '/' | '«' | '»' | '"' => 400,
        'm' | 'w' | 'ш' | 'щ' | 'ж' | 'ю' | 'ф' | 'ы' | 'М' | 'Ш' | 'Щ' | 'Ж' | 'Ю' | '@' | '%' => {
            960
        }
        'M' | 'W' | 'Ф' | '—' => 1000,
        'A'..='Z' | 'А'..='Я' | 'І' | 'Ї' | 'Є' | 'Ґ' => 760,
        _ => 640,
    }
}

/// Width in pixels of `text` at `size` px; bold adds 12 %. Rounded up.
#[must_use]
pub fn width(text: &str, size: i32, bold: bool) -> i32 {
    let units: u32 = text.chars().map(advance).sum();
    let size = u32::try_from(size).unwrap_or(0);
    let mut px = units * size;
    if bold {
        px = px * 112 / 100;
    }
    i32::try_from(px.div_ceil(1000)).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::width;

    #[test]
    fn wider_than_the_old_estimate_for_capitals() {
        assert!(width("Продажі", 13, false) > 5 * 7);
    }

    #[test]
    fn bold_is_wider() {
        assert!(width("Регіон", 13, true) > width("Регіон", 13, false));
    }

    #[test]
    fn empty_is_zero() {
        assert_eq!(width("", 13, false), 0);
    }
}
