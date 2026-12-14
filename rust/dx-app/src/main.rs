//! Stage 0 placeholder binary for the DroidExtend host rewrite.
//!
//! Running `cargo run -p dx-app` prints the workspace banner and exits
//! successfully. Argument parsing, the lightweight `--fix-display` path and
//! startup ordering arrive in later stages; see the audit report (docs/,
//! section 9.1).

use std::process::ExitCode;

fn main() -> ExitCode {
    println!("{}", dx_app::banner());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    #[test]
    fn banner_identifies_the_scaffold_binary() {
        let text = dx_app::banner();
        assert!(text.starts_with("DroidExtend "));
        assert!(text.contains(dx_app::version()));
        assert!(text.ends_with("(dx-app)"));
    }
}
