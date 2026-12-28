//! Takes secrets out of text before it is stored.

use regex::{Captures, Regex, RegexSet};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::HashSet, ops::Range, sync::LazyLock};

/// Names of things that hold a secret, as in `DB_PASSWORD` or `"apiKey"`.
const NAME: &str = r#"(?i)\b[a-z0-9_\-]*(?:passw(?:or)?d|passphrase|pwd|secret|token|(?:api|access|private|signing|encryption)[_\-]?key)["']?"#;

/// What it is, and what it looks like. Without a group, all of it is the secret. Otherwise the group is, and its name says
/// how it is written: `known` in a place where only secrets stand, `literal` as a value in code or settings, `prose` in
/// something that may as well be a sentence.
static RULES: LazyLock<Vec<(&str, String)>> = LazyLock::new(|| {
    let mut rules: Vec<(&str, String)> = [
        (
            "private key",
            r"-----BEGIN [A-Z0-9 \-]*PRIVATE KEY(?: BLOCK)?-----[\s\S]*?(?:-----END [A-Z0-9 \-]*PRIVATE KEY(?: BLOCK)?-----|\z)",
        ),
        ("GitHub token", r"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{50,})"),
        ("GitLab token", r"\bgl[a-z]{2,5}-[A-Za-z0-9_\-]{20,}"),
        ("API key", r"\bsk-(?P<prose>[A-Za-z0-9_\-]{20,})"),
        ("Google key", r"\b(?:AIza[A-Za-z0-9_\-]{35}|GOCSPX-[A-Za-z0-9_\-]{20,})"),
        ("Google token", r"\bya29\.[A-Za-z0-9_\-.]{20,}"),
        ("AWS key", r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b"),
        ("Slack token", r"\bxox[abeoprs]-[A-Za-z0-9\-]{10,}"),
        ("Stripe key", r"\b(?:sk|rk|whsec)_(?:live_|test_)?[A-Za-z0-9]{20,}"),
        ("npm token", r"\bnpm_[A-Za-z0-9]{36}"),
        ("Hugging Face token", r"\bhf_[A-Za-z0-9]{30,}"),
        ("Tailscale key", r"\btskey-[a-z]+-[A-Za-z0-9\-]{10,}"),
        ("age key", r"\bAGE-SECRET-KEY-(?:PQ-)?1[A-Z0-9]{50,}"),
        ("Telegram token", r"\b[0-9]{8,10}:[A-Za-z0-9_\-]{35}\b"),
        ("token", r"\beyJ[A-Za-z0-9_\-]{10,}\.eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}"),
        (
            "token",
            r"\b(?:SG\.[A-Za-z0-9_\-]{16,}\.[A-Za-z0-9_\-]{16,}|pypi-[A-Za-z0-9_\-]{50,}|cio[A-Za-z0-9]{32}\b|do[opr]_v1_[a-f0-9]{64}|re_[A-Za-z0-9]{6,}_[A-Za-z0-9]{20,}|hv[sbr]\.[A-Za-z0-9_\-]{20,}|(?:lin_api_|sbp_|gsk_|xai-|pplx-|dckr_pat_|shpat_)[A-Za-z0-9_\-]{20,})",
        ),
        ("webhook", r"https://hooks\.slack\.com/(?:services|workflows)/(?P<known>[A-Za-z0-9/]+)"),
        ("webhook", r"https://(?:[a-z]+\.)?discord(?:app)?\.com/api/webhooks/[0-9]+/(?P<known>[A-Za-z0-9_\-]+)"),
        ("password", r#"(?i)\b[a-z][a-z0-9+.\-]{1,20}://[^\s:/@"']*:(?P<known>[^\s@/"'<>{}]{3,})@"#),
        ("password", r#"\bcurl\b[^\n]*?\s(?:-u|--user)[\s=]+["']?[^\s:"']+:(?P<known>[^\s"']{3,})"#),
        ("token", r#"(?i)\bauthorization["']?\s*[:=]\s*["']?(?:bearer|basic|token)\s+(?P<literal>[a-z0-9+/._=~:\-]{8,})"#),
    ]
    .map(|(name, rule)| (name, rule.to_string()))
    .into();
    rules.extend([
        ("secret", NAME.to_string() + r#"\s*[:=]\s*["'`](?P<literal>[^\s"'`]{6,})["'`]"#),
        ("secret", NAME.to_string() + r#"=(?P<literal>[^\s"'`,;<>(){}\[\]]{6,})"#),
        ("secret", NAME.to_string() + r#"(?:\s*[:=]\s*|\s+is\s+)["'`]?(?P<prose>[^\s"'`,;<>(){}\[\]]{8,})"#),
    ]);
    rules
});

static SET: LazyLock<RegexSet> = LazyLock::new(|| RegexSet::new(RULES.iter().map(|(_, rule)| rule)).unwrap());
static EACH: LazyLock<Vec<Regex>> = LazyLock::new(|| RULES.iter().map(|(_, rule)| Regex::new(rule).unwrap()).collect());

/// Which rules these are. When it changes, everything stored is cleaned again.
pub fn rules() -> &'static str {
    static HASH: LazyLock<String> = LazyLock::new(|| {
        // Raised by hand when a rule changes that is not in the list.
        let mut hash = Sha256::new_with_prefix("1");
        RULES.iter().for_each(|(name, rule)| hash.update(format!("{name}\n{rule}\n")));
        data_encoding::HEXLOWER.encode(&hash.finalize())
    });
    &HASH
}

/// Replaces each secret by what it was, as in `[GitHub token removed]`.
pub fn redact(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for range in recovery_words(text).into_iter().rev() {
        out.to_mut().replace_range(range, "[recovery words removed]");
    }
    for rule in &SET.matches(&out) {
        for range in found(rule, &out).into_iter().rev() {
            out.to_mut().replace_range(range, &format!("[{} removed]", RULES[rule].0));
        }
    }
    out
}

/// Where the secrets are. Two of these can overlap.
pub fn secrets(text: &str) -> Vec<Range<usize>> {
    let mut all = recovery_words(text);
    for rule in &SET.matches(text) {
        all.extend(found(rule, text));
    }
    all
}

/// What one rule finds, from the first to the last.
fn found(rule: usize, text: &str) -> Vec<Range<usize>> {
    let secret = |hit: Captures| {
        let whole = hit.get(0)?;
        let (secret, is_secret) = match (hit.name("known"), hit.name("literal"), hit.name("prose")) {
            (Some(value), ..) => (value, !is_stand_in(value.as_str())),
            (_, Some(value), _) => (value, is_secret(value.as_str(), true)),
            (.., Some(value)) => (value, is_secret(value.as_str(), false)),
            _ => (whole, true),
        };
        // The start of a key goes with the key: only a name in front of it stays.
        let start = if RULES[rule].0 == "API key" { whole.start() } else { secret.start() };
        is_secret.then_some(start..secret.end())
    };
    EACH[rule].captures_iter(text).filter_map(secret).collect()
}

/// Something that stands where a secret would: `$TOKEN`, `<password>`, `********`, `your-key-here`.
fn is_stand_in(value: &str) -> bool {
    let lower = value.to_lowercase();
    let first = value.chars().next();
    first.is_none_or(|first| "$%<{[*".contains(first) || value.chars().all(|c| c == first))
        || ["your", "my-", "my_", "example", "placeholder"].iter().any(|start| lower.starts_with(start))
        || ["pass", "password", "passwd", "secret", "token", "user", "process", "test"].contains(&lower.as_str())
        || ["removed]", "...", "…"].iter().any(|part| value.contains(part))
}

/// Tells a password from the name of a type, a variable, a file or an ordinary word. In code, a value that is written out
/// is more likely one than a word in a sentence is.
fn is_secret(value: &str, literal: bool) -> bool {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        // A path, an address, a constant's name, something.with.parts and a type's name.
        let files = r"~?/[\w.\-]+(?:/[\w.\-]+)*/?|\.{1,2}/.*|[A-Za-z]:\\.*|https?://.*";
        let names = r"[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+|\w{1,24}(?:(?:\.|::|->)[A-Za-z_]\w{0,24}\??)+";
        let types = r"(?:[A-Z][a-z]*[0-9]*)+(?:Key|Hash|Token|Secret|String|Password|Type|Str)\??";
        Regex::new(&format!("^(?:{files}|{names}|{types})$")).unwrap()
    });
    static SLUG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[a-z]+[0-9]*|[0-9]+[a-z]*)(?:[_\-./](?:[a-z]+[0-9]*|[0-9]+[a-z]*))+$").unwrap()
    });
    let value = value.trim_end_matches(['.', ':', '!', '?', '\\']);
    if is_stand_in(value) || CODE.is_match(value) {
        return false;
    }
    let has_letter = value.chars().any(char::is_alphabetic);
    let has_other = value.chars().any(|c| c.is_ascii_digit() || "!@#$%^&*+=/~?".contains(c));
    if !has_other {
        // Only letters: words, unless they run on longer than words do.
        return literal && value.len() >= 16 && value.chars().all(char::is_alphanumeric);
    }
    literal || has_letter && !SLUG.is_match(value)
}

/// Twelve or more words of the list that recovery words are taken from, one after the other: those of this program, or of
/// a wallet. The list has no "the", "is" or "to", so a sentence does not look like that.
fn recovery_words(text: &str) -> Vec<Range<usize>> {
    static WORDS: LazyLock<HashSet<&str>> =
        LazyLock::new(|| bip39::Language::English.word_list().iter().copied().collect());
    let mut found = vec![];
    let (mut start, mut count, mut end) = (0, 0, 0);
    for word in text.split_whitespace().chain([""]) {
        if WORDS.contains(word) {
            let at = word.as_ptr() as usize - text.as_ptr() as usize;
            start = if count == 0 { at } else { start };
            (count, end) = (count + 1, at + word.len());
            continue;
        }
        if count >= 12 {
            found.push(start..end);
        }
        count = 0;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, and put together here, so that no scanner takes this file for a leak.
    fn key(prefix: &str, length: usize) -> String {
        format!("{prefix}{}", "Ab3dE7gH9kLm".chars().cycle().take(length).collect::<String>())
    }

    #[test]
    fn secrets_go_and_the_sentence_stays() {
        for (text, want) in [
            (format!("use {} here", key("ghp_", 40)), "use [GitHub token removed] here"),
            (format!("key {}!", key("sk-ant-api03-", 40)), "key [API key removed]!"),
            ("postgres://app:hunter22x@db/x".into(), "postgres://app:[password removed]@db/x"),
            ("POSTGRES://app:Tr0ub$dor9@db/x".into(), "POSTGRES://app:[password removed]@db/x"),
            ("https://me:correcthorse@example.org/".into(), "https://me:[password removed]@example.org/"),
            ("DB_PASSWORD=\"Tr0ub4dor&3\" npm start".into(), "DB_PASSWORD=\"[secret removed]\" npm start"),
            ("DB_PASSWORD=correcthorsebatterystaple".into(), "DB_PASSWORD=[secret removed]"),
            ("GITHUB_TOKEN=a1b2c3d4e5 make".into(), "GITHUB_TOKEN=[secret removed] make"),
            ("password: Tr0ub4dor3".into(), "password: [secret removed]"),
            ("my password is Tr0ub4dor3, keep it".into(), "my password is [secret removed], keep it"),
            ("curl -u admin:Tr0ub4dor3 https://x.org".into(), "curl -u admin:[password removed] https://x.org"),
            (format!("-H 'Authorization: Bearer {}'", key("", 40)), "-H 'Authorization: Bearer [token removed]'"),
            ("Authorization: Bearer abcdefghijklmnopqrst".into(), "Authorization: Bearer [token removed]"),
            ("Authorization: Basic YTpiMTI=".into(), "Authorization: Basic [token removed]"),
            ("-----BEGIN ED25519 PRIVATE KEY-----\nabc".into(), "[private key removed]"),
            ("-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY----- ok".into(), "[private key removed] ok"),
            (format!("{} ok", key("tskey-auth-", 30)), "[Tailscale key removed] ok"),
            (key("https://hooks.slack.com/services/", 30), "https://hooks.slack.com/services/[webhook removed]"),
            (format!("words: {} here", "zoo wolf tiger ".repeat(8).trim()), "words: [recovery words removed] here"),
        ] {
            assert_eq!(redact(&text), want);
            assert_eq!(redact(want), want, "a second pass changes nothing");
        }
        for (prefix, length) in [
            ("glrt-", 20),
            ("pypi-", 60),
            ("cio", 32),
            ("sbp_", 40),
            ("gsk_", 40),
            ("xai-", 40),
            ("pplx-", 40),
            ("lin_api_", 40),
            ("dckr_pat_", 27),
            ("hvs.", 24),
            ("re_Ab3dE7gH_", 24),
            ("ya29.a0Ab.", 40),
            ("12345678:", 35),
        ] {
            let text = redact(&key(prefix, length)).into_owned();
            assert!(text.starts_with('[') && text.ends_with(" removed]"), "{prefix}: {text}");
        }
    }

    #[test]
    fn talk_about_secrets_stays() {
        for text in [
            "password: required for login",
            "Authorization: Bearer token",
            "the api_key = settings.api_key",
            "secret=${SECRET_NAME} and postgres://app:$DB_PASSWORD@db/x",
            "struct Config { password: PasswordHash, private_key: Ed25519Key }",
            "private_key: ~/.ssh/id_ed25519",
            "private_key = /etc/ssl/private/server.key",
            "Check password: Remember to hash it with Argon2",
            "About secret: Management is handled by Vault",
            "api_key: import.meta.env.VITE_API_KEY",
            "api_key = os.Getenv(\"OPENAI_KEY\")",
            "password = request.Password",
            "password=hash_password(raw)",
            "the token is base64-encoded, and max_tokens=4096",
            "rename class sk-navigation-drawer-container and branch sk-proj-migration-plan-2026",
            "API_KEY=YOUR_API_KEY or API_KEY=your-key-1234",
            "Use the word list to make a phrase that is easy to say and hard to guess, then write it down.",
        ] {
            assert_eq!(redact(text), text);
        }
    }
}
