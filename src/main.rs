use std::path::PathBuf;

fn main() {
    let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("cargo-axi"));
    let result = cargo_axi::run(
        invocation_arguments(std::env::args().skip(1)),
        &current_dir,
        &executable,
    );

    print!("{}", result.stdout);
    std::process::exit(result.exit_code);
}

/// Cargo passes an external subcommand its own name as the first argument:
/// `cargo axi packages` invokes `cargo-axi axi packages`. Direct execution does not.
fn invocation_arguments(arguments: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut arguments = arguments.into_iter().peekable();
    if arguments.peek().is_some_and(|argument| argument == "axi") {
        arguments.next();
    }
    arguments.collect()
}

#[cfg(test)]
mod tests {
    use super::invocation_arguments;

    #[test]
    fn cargo_subcommand_name_is_removed() {
        let arguments = invocation_arguments(["axi", "packages", "--full"].map(str::to_owned));
        assert_eq!(arguments, ["packages", "--full"]);
    }

    #[test]
    fn direct_binary_arguments_are_unchanged() {
        let arguments = invocation_arguments(["packages", "--full"].map(str::to_owned));
        assert_eq!(arguments, ["packages", "--full"]);
    }
}
