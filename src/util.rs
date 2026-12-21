use rand::RngCore;
use sha2::{Digest, Sha256};

pub fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buffer);
    hex_encode(&buffer)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    hex_encode(&digest)
}

pub fn normalize_email(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

pub fn email_looks_valid(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !local.contains(char::is_whitespace)
        && !domain.contains(char::is_whitespace)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

/// Turn a user-facing display name into a DNS-friendly slug.
pub fn slugify(value: &str) -> String {
    slugify_or(value, "domain")
}

fn slugify_or(value: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(32);
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        fallback.to_owned()
    } else {
        out
    }
}

/// Keystone domain name for an additional, user-named domain.
///
/// Domain names are cloud-wide unique in Keystone, so callers must check
/// availability before creating the domain. No random suffix is appended.
pub fn keystone_domain_name(display_name: &str) -> String {
    slugify(display_name)
}

/// Default-domain display name derived from the email local part.
///
/// The email is expected to be normalized already; the local part is capped at
/// 80 characters to match the UI limit for domain display names.
pub fn default_domain_display_name(email: &str) -> String {
    let local = email_local_part(email);
    if local.is_empty() {
        "user".to_owned()
    } else {
        local.chars().take(80).collect()
    }
}

/// Keystone name for the automatic default domain, derived from the email
/// local part without a random suffix.
pub fn default_keystone_domain_name(email: &str) -> String {
    let local = email_local_part(email);
    slugify_or(&local, "user")
}

/// Default project name inside a newly created domain, derived from the domain
/// display name. For the initial account domain the display name is the email
/// local part, so `alice.smith+prod@example.org` gets the project
/// `alice-smith-prod`.
pub fn default_project_name(domain_display_name: &str) -> String {
    slugify_or(domain_display_name, "default")
}

fn email_local_part(email: &str) -> String {
    email
        .split_once('@')
        .map(|(local, _)| local)
        .unwrap_or(email)
        .trim()
        .to_ascii_lowercase()
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn is_domain_id(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Percent-encode a query parameter value.
pub fn query_escape(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_produces_keystone_safe_slug() {
        assert_eq!(slugify("Acme Réunion!!"), "acme-r-union");
        assert_eq!(slugify("  Hello World  "), "hello-world");
        assert_eq!(slugify("***"), "domain");
    }

    #[test]
    fn domain_names_have_no_random_suffix() {
        assert_eq!(keystone_domain_name("Acme"), "acme");
        assert_eq!(keystone_domain_name("Second Domain"), "second-domain");
    }

    #[test]
    fn default_domain_is_derived_from_email_local_part() {
        let email = "alice@example.org";
        assert_eq!(default_domain_display_name(email), "alice");
        assert_eq!(default_keystone_domain_name(email), "alice");

        let tagged = "alice.smith+prod@example.org";
        assert_eq!(default_domain_display_name(tagged), "alice.smith+prod");
        assert_eq!(default_keystone_domain_name(tagged), "alice-smith-prod");
    }

    #[test]
    fn default_domain_falls_back_to_user_when_local_part_has_no_slug_characters() {
        let email = "é@example.org";
        assert_eq!(default_domain_display_name(email), "é");
        assert_eq!(default_keystone_domain_name(email), "user");
    }

    #[test]
    fn default_project_name_is_derived_from_domain_display_name() {
        assert_eq!(default_project_name("alice"), "alice");
        assert_eq!(default_project_name("alice.smith+prod"), "alice-smith-prod");
        assert_eq!(default_project_name("Second Domain"), "second-domain");
        assert_eq!(default_project_name("é"), "default");
    }

    #[test]
    fn validates_email_shape() {
        assert!(email_looks_valid("alice@example.org"));
        assert!(!email_looks_valid("alice"));
        assert!(!email_looks_valid("alice@localhost"));
        assert!(!email_looks_valid("alice @example.org"));
    }
}
