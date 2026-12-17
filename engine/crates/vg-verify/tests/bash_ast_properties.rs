#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use proptest::prelude::*;
use vg_verify::extract_bash_commands;

fn name_strategy() -> impl Strategy<Value = String> {
    "tool[a-z]{1,6}"
}

proptest! {
    #[test]
    fn any_text_is_read_without_a_panic(script in any::<String>()) {
        let _ = extract_bash_commands(&script);
    }

    #[test]
    fn shell_looking_text_is_read_without_a_panic(script in "[a-z \\n;|&\"'$(){}<>`=-]{0,80}") {
        let _ = extract_bash_commands(&script);
    }

    #[test]
    fn nested_shells_are_read_without_a_panic(depth in 0usize..12, name in name_strategy()) {
        let mut script = format!("{name} main");
        for _ in 0..depth {
            script = format!("bash -c \"{}\"", script.replace('"', "'"));
        }
        let _ = extract_bash_commands(&script);
    }

    #[test]
    fn a_quoted_string_never_becomes_a_command(inner in name_strategy(), argument in "[a-z]{1,6}") {
        let script = format!("echo \"x; {inner} {argument}\"");
        let commands = extract_bash_commands(&script);
        prop_assert!(commands.iter().all(|command| command.argv.first().map(String::as_str) != Some(inner.as_str())), "{commands:?}");
    }

    #[test]
    fn a_single_quoted_string_never_becomes_a_command(inner in name_strategy(), argument in "[a-z]{1,6}") {
        let script = format!("echo 'x; {inner} {argument}'");
        let commands = extract_bash_commands(&script);
        prop_assert!(commands.iter().all(|command| command.argv.first().map(String::as_str) != Some(inner.as_str())), "{commands:?}");
    }

    #[test]
    fn every_command_of_a_chain_is_found_in_order(
        names in proptest::collection::vec(name_strategy(), 1..5),
        joiner in prop::sample::select(vec![";", "&&", "||", "|"]),
    ) {
        let script = names.iter().map(|name| format!("{name} arg")).collect::<Vec<_>>().join(&format!(" {joiner} "));
        let found: Vec<String> = extract_bash_commands(&script)
            .into_iter()
            .filter_map(|command| command.argv.into_iter().next())
            .collect();
        prop_assert_eq!(found, names);
    }
}
