//! 不進入 TUI 的命令列路徑：印出資訊後結束，或在開啟終端前就報錯

use assert_cmd::Command;
use predicates::prelude::*;
use predicates::str::contains;

fn wedi(args: &[&str]) -> assert_cmd::assert::Assert {
    Command::new(env!("CARGO_BIN_EXE_wedi")).args(args).assert()
}

#[test]
fn version_and_help() {
    for flag in ["-v", "--version"] {
        wedi(&[flag])
            .success()
            .stdout(format!("wedi {}\n", env!("CARGO_PKG_VERSION")));
    }
    for flag in ["-h", "--help"] {
        wedi(&[flag]).success().stdout(contains("--encoding"));
    }
}

#[test]
fn unsupported_encodings_are_rejected() {
    for flag in [
        "-e",
        "-f",
        "-t",
        "--encoding",
        "--from-encoding",
        "--to-encoding",
    ] {
        wedi(&[flag, "no-such-encoding", "x.txt"])
            .failure()
            .stderr(contains(
                "Unsupported encoding: no-such-encoding (try utf-8, utf-16le, big5, gbk, shift-jis, cp1252, ...)",
            ));
    }
}

#[test]
fn option_without_a_value_is_rejected() {
    wedi(&["--encoding"])
        .failure()
        .stderr(contains("--encoding"));
}

#[test]
fn unused_arguments_are_reported() {
    // 用無效編碼讓程式在開啟終端前結束
    wedi(&["-e", "no-such-encoding", "a.txt", "extra"])
        .failure()
        .stderr(contains("unused arguments").and(contains("extra")));
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn lists_themes_and_languages() {
    wedi(&["--list-themes"])
        .success()
        .stdout(contains("base16-eighties.dark"));
    wedi(&["--list-languages"])
        .success()
        .stdout(contains("Rust").and(contains("Total:")));
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn unknown_theme_is_rejected() {
    wedi(&["--theme", "nope", "x.txt"])
        .failure()
        .stderr(contains("Unknown theme 'nope'; see --list-themes"));
}
