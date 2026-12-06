//! Reads the names bloaty leaves half-demangled for Rust's legacy mangling.

use std::borrow::Cow;

/// Returns the name before a trailing `::h<16 hex digits>` hash, if it has one.
///
/// Every legacy Rust name ends in this hash, and instances of one generic function differ only by it.
fn without_hash(name: &str) -> Option<&str> {
    name.rsplit_once("::h")
        .filter(|(_, hash)| {
            hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
        .map(|(path, _)| path)
}

/// Reads a legacy Rust name: drops its hash, decodes its `$..$` escapes and turns `..` back into `::`.
///
/// A name without the hash comes back as it is.
pub(crate) fn clean(name: &str) -> Cow<'_, str> {
    let Some(name) = without_hash(name) else {
        return Cow::Borrowed(name);
    };
    if !name.contains('$') {
        return Cow::Borrowed(name);
    }
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        let starts_segment = out.is_empty() || out.ends_with("::");
        if c == '_' && starts_segment && rest[1..].starts_with('$') {
            rest = &rest[1..];
        } else if let Some(after) = rest.strip_prefix('$')
            && let Some((code, after)) = after.split_once('$')
            && let Some(decoded) = escape(code)
        {
            out.push(decoded);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("..") {
            out.push_str("::");
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    Cow::Owned(out)
}

fn escape(code: &str) -> Option<char> {
    Some(match code {
        "SP" => '@',
        "BP" => '*',
        "RF" => '&',
        "LT" => '<',
        "GT" => '>',
        "LP" => '(',
        "RP" => ')',
        "C" => ',',
        _ => {
            let hex = code.strip_prefix('u')?;
            if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::clean;

    fn legacy(path: &str) -> String {
        clean(&format!("{path}::h0123456789abcdef")).into_owned()
    }

    #[test]
    fn plain_names_are_untouched() {
        for name in [
            "core::fmt::write",
            "[section .text]",
            "a..b",
            "std::vec::Vec<u8>",
            "a$LT$b",
            "f$x(char const*, ...)",
        ] {
            assert_eq!(clean(name), name);
        }
    }

    #[test]
    fn drops_the_hash() {
        assert_eq!(
            clean("legacydemo::show::h3cf32929b81a176f"),
            "legacydemo::show"
        );
        assert_eq!(
            clean("_$LT$m..W$GT$::fmt::h52b198d0fce570e4"),
            "<m::W>::fmt"
        );
    }

    #[test]
    fn keeps_names_that_only_look_like_a_hash() {
        for name in [
            "a::hello",
            "a::h3cf32929b81a176",
            "a::h3cf32929b81a176f0",
            "a::h3CF32929B81A176F",
            "a::h3cf32929b81a176g",
            "h3cf32929b81a176f",
            "a$LT$b::hello",
        ] {
            assert_eq!(clean(name), name);
        }
    }

    #[test]
    fn decodes_each_named_escape() {
        assert_eq!(
            legacy("a$SP$b$BP$c$RF$d$LT$e$GT$f$LP$g$RP$h$C$i"),
            "a@b*c&d<e>f(g)h,i"
        );
    }

    #[test]
    fn decodes_hex_escapes() {
        assert_eq!(legacy("a$u20$b$u5b$c$u5d$d$u7b$e$u7d$"), "a b[c]d{e}");
    }

    #[test]
    fn keeps_unknown_escapes() {
        assert_eq!(legacy("a$ZZ$b$u$c$uxyz$d"), "a$ZZ$b$u$c$uxyz$d");
    }

    #[test]
    fn dots_become_a_path_separator() {
        assert_eq!(legacy("a..b$LT$c..d$GT$"), "a::b<c::d>");
    }

    #[test]
    fn trait_impl_reads_whole() {
        assert_eq!(
            legacy("_$LT$m..Wrap$LT$T$GT$$u20$as$u20$core..fmt..Display$GT$::fmt"),
            "<m::Wrap<T> as core::fmt::Display>::fmt"
        );
    }

    #[test]
    fn impl_block_reads_whole() {
        assert_eq!(
            legacy("core::ptr::const_ptr::_$LT$impl$u20$$BP$const$u20$T$GT$::is_aligned_to"),
            "core::ptr::const_ptr::<impl *const T>::is_aligned_to"
        );
        assert_eq!(
            legacy(
                "_$LT$T$u20$as$u20$alloc..slice..$LT$impl$u20$$u5b$T$u5d$$GT$..to_vec_in..ConvertVec$GT$::to_vec"
            ),
            "<T as alloc::slice::<impl [T]>::to_vec_in::ConvertVec>::to_vec"
        );
    }

    #[test]
    fn closures_read_with_braces() {
        assert_eq!(
            legacy("main::$u7b$$u7b$closure$u7d$$u7d$"),
            "main::{{closure}}"
        );
    }
}
