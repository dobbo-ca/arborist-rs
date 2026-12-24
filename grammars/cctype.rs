//! The C library's `isw*` functions as the external scanners see them: in the "C" locale, which is
//! what the C build runs in (nothing calls setlocale). Only ASCII is classified, so U+0085, U+00A0
//! and U+2028 are not spaces, and -1 (invalid UTF-8, WEOF) is false everywhere. Measured on
//! darwin/arm64 over -2..0x110000.

#[inline]
pub(crate) fn iswspace(c: i32) -> bool {
    // ' ', then \t \n \v \f \r.
    c == 32 || (9..=13).contains(&c)
}

#[inline]
pub(crate) fn iswupper(c: i32) -> bool {
    (65..=90).contains(&c) // A-Z
}

#[inline]
pub(crate) fn iswlower(c: i32) -> bool {
    (97..=122).contains(&c) // a-z
}

#[inline]
pub(crate) fn iswalpha(c: i32) -> bool {
    iswupper(c) || iswlower(c)
}

#[inline]
pub(crate) fn iswdigit(c: i32) -> bool {
    (48..=57).contains(&c) // 0-9
}

#[inline]
pub(crate) fn iswalnum(c: i32) -> bool {
    iswalpha(c) || iswdigit(c)
}

#[inline]
pub(crate) fn iswxdigit(c: i32) -> bool {
    iswdigit(c) || (65..=70).contains(&c) || (97..=102).contains(&c) // 0-9, A-F, a-f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_locale_classes() {
        for c in -2i32..=0x110000 {
            let space = matches!(c, 9..=13 | 32);
            let upper = matches!(c, 65..=90);
            let lower = matches!(c, 97..=122);
            let digit = matches!(c, 48..=57);
            let hex = matches!(c, 48..=57 | 65..=70 | 97..=102);
            assert_eq!(
                [
                    iswspace(c),
                    iswupper(c),
                    iswlower(c),
                    iswalpha(c),
                    iswdigit(c),
                    iswalnum(c),
                    iswxdigit(c)
                ],
                [
                    space,
                    upper,
                    lower,
                    upper || lower,
                    digit,
                    upper || lower || digit,
                    hex
                ],
                "isw*({c})"
            );
        }
    }
}
