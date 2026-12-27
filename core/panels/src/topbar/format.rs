//! Render the top bar's numbers as game text before comparing them with the display.
use eu4_harmony_core_domain::EnvoyCount;
use eu4_harmony_remote::countries::LegitimacyKind;

pub(super) fn treasury(milli: i64) -> String {
    let amount = milli / 1000;
    if amount.unsigned_abs() >= 10_000 {
        format!("{}k", amount / 1000)
    } else {
        amount.to_string()
    }
}

pub(super) fn personnel(n: i32) -> String {
    match n {
        ..1000 => n.to_string(),
        1000..100_000 => format!("{},{:03}", n / 1000, n % 1000),
        _ => format!("{}k", n / 1000),
    }
}

pub(super) fn corruption(milli: i32) -> i32 {
    let ceil = milli / 1000 + i32::from(milli % 1000 > 0);
    if milli < 100_000 {
        ceil.min(99)
    } else {
        ceil
    }
}

// The section sign in game text is one Windows-1252 byte.
pub(super) fn colored(color: u8, number: impl std::fmt::Display, reset: bool) -> Vec<u8> {
    let mut text = vec![0xa7, color];
    text.extend(number.to_string().bytes());
    if reset {
        text.extend_from_slice(b"\xa7W");
    }
    text
}

pub(super) fn signed(n: i32, stability: bool) -> Vec<u8> {
    if n < 0 {
        colored(b'R', n, false)
    } else if n == 0 && !stability {
        colored(b'Y', n, false)
    } else {
        colored(b'W', format_args!("{n:+}"), false)
    }
}

pub(super) fn power(n: i32, cap: i32) -> Vec<u8> {
    let color = if n == cap {
        b'G'
    } else if n > 0 && n < cap {
        b'W'
    } else {
        b'g'
    };
    colored(color, n, true)
}

pub(super) fn legitimacy(kind: LegitimacyKind, milli: i32) -> Vec<u8> {
    let color = match milli {
        ..=33000 => b'R',
        33001..=66000 => b'Y',
        _ => b'W',
    };
    let mut bytes = colored(color, milli / 1000, false);
    if matches!(kind, LegitimacyKind::Meritocracy | LegitimacyKind::HordeUnity) {
        bytes.extend_from_slice(b"\xa7!");
    }
    bytes
}

pub(super) fn envoy(EnvoyCount { free, total }: EnvoyCount) -> Vec<u8> {
    let color = if free == 0 {
        b'g'
    } else if free == total {
        b'G'
    } else {
        b'W'
    };
    colored(color, format_args!("{free}/{total}"), true)
}
