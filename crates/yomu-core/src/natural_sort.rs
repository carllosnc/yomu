//! Natural (numeric-aware) string comparison for filenames and page names.

use std::cmp::Ordering;

/// Compares two strings naturally so numeric runs are ordered numerically
/// (e.g., `"Ch 2"` before `"Ch 10"`).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.as_bytes();
    let mut ib = b.as_bytes();

    while !ia.is_empty() && !ib.is_empty() {
        if ia[0].is_ascii_digit() && ib[0].is_ascii_digit() {
            let na = digit_run_len(ia);
            let nb = digit_run_len(ib);
            let ord = compare_numeric_runs(&ia[..na], &ib[..nb]);
            if ord != Ordering::Equal {
                return ord;
            }
            ia = &ia[na..];
            ib = &ib[nb..];
        } else {
            let ca = ia[0].to_ascii_lowercase();
            let cb = ib[0].to_ascii_lowercase();
            if ca != cb {
                return ca.cmp(&cb);
            }
            ia = &ia[1..];
            ib = &ib[1..];
        }
    }

    ia.len().cmp(&ib.len())
}

fn digit_run_len(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}

fn compare_numeric_runs(a: &[u8], b: &[u8]) -> Ordering {
    let ta = trim_leading_zeros(a);
    let tb = trim_leading_zeros(b);
    ta.len()
        .cmp(&tb.len())
        .then_with(|| ta.cmp(tb))
        .then_with(|| a.len().cmp(&b.len()))
}

fn trim_leading_zeros(bytes: &[u8]) -> &[u8] {
    let idx = bytes.iter().position(|&b| b != b'0').unwrap_or(bytes.len());
    &bytes[idx..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_numeric_runs_numerically() {
        let mut names = vec![
            "Ch 10.cbz",
            "Ch 2.cbz",
            "Ch 1.cbz",
            "page_10.png",
            "page_9.png",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            vec![
                "Ch 1.cbz",
                "Ch 2.cbz",
                "Ch 10.cbz",
                "page_9.png",
                "page_10.png"
            ]
        );
    }
}
