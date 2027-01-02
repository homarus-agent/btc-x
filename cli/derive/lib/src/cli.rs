//! Command line parsing shared by the generation tools.
//!
//! Every input is passed as a named option. Options that take a value accept
//! both `--name VALUE` and `--name=VALUE`.

use serde::Serialize;

use crate::json;
use crate::mnemonic::DEFAULT_MNEMONIC;
use crate::network::Network;

/// The mnemonic and address count accepted by the derivation tools.
#[derive(Debug, Clone)]
pub struct DerivationArgs {
    /// The BIP39 phrase to derive from.
    pub mnemonic: String,
    /// How many addresses to derive.
    pub count: usize,
    /// The Bitcoin network to derive addresses for.
    pub network: Network,
}

/// Something the caller should print and exit for, rather than a hard failure.
#[derive(Debug)]
pub enum CliError {
    /// Help text; print to stdout and exit successfully.
    Help(String),
    /// A version request; print `program version` to stdout and exit successfully.
    Version,
    /// A usage problem; print to stderr and exit with status 2.
    Invalid(String),
}

/// The count option names accepted by the derivation tools.
const COUNT_FLAGS: [&str; 2] = ["-n", "--count"];

/// Returns the program name without its directory, mirroring `argparse`'s `prog`.
pub fn program_name() -> String {
    std::env::args()
        .next()
        .map(|arg| {
            std::path::Path::new(&arg)
                .file_name()
                .map_or_else(|| arg.clone(), |name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// Returns the command line arguments, excluding the program name.
pub fn argv() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// Parses the mnemonic and count used by every `m-...` tool.
///
/// Supported forms:
///
/// * `tool`
/// * `tool --mnemonic "mnemonic words"`
/// * `tool --mnemonic="mnemonic words"`
/// * `tool -n 5`
/// * `tool --count 5`
/// * `tool --count=5`
/// * any combination of the count and mnemonic options
pub fn parse_derivation_args(
    program: &str,
    description: &str,
    args: &[String],
) -> std::result::Result<DerivationArgs, CliError> {
    let label = format!("argument {} COUNT", COUNT_FLAGS.join("/"));
    let mut mnemonic: Option<String> = None;
    let mut count: Option<usize> = None;
    let mut network: Option<Network> = None;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => return Err(CliError::Help(usage(program, description))),
            "-V" | "--version" => return Err(CliError::Version),
            "-n" | "--count" | "--mnemonic" | "--network" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid(format!("argument {arg}: expected one argument"))
                })?;
                match arg {
                    "--mnemonic" => mnemonic = Some(value.clone()),
                    "--network" => network = Some(parse_network(value)?),
                    _ => count = Some(parse_count(value, &label)?),
                }
            }
            other if other.starts_with("--mnemonic=") => {
                let value = other.strip_prefix("--mnemonic=").expect("checked prefix");
                mnemonic = Some(value.to_string());
            }
            other if other.starts_with("--network=") => {
                let value = other.strip_prefix("--network=").expect("checked prefix");
                network = Some(parse_network(value)?);
            }
            other => {
                if let Some(value) = inline_count_value(other) {
                    count = Some(parse_count(value, &label)?);
                } else if other.starts_with('-') {
                    return Err(CliError::Invalid(format!(
                        "unrecognized arguments: {other}"
                    )));
                } else {
                    return Err(CliError::Invalid(format!(
                        "unexpected positional argument '{other}'; use --mnemonic or --count"
                    )));
                }
            }
        }
        index += 1;
    }

    Ok(DerivationArgs {
        mnemonic: mnemonic.unwrap_or_else(|| DEFAULT_MNEMONIC.to_string()),
        count: count.unwrap_or(1),
        network: network.unwrap_or_default(),
    })
}

/// Parses the arguments of the `all-address-types` tool.
///
/// It accepts the same named options as the `m-...` tools.
pub fn parse_all_types_args(
    program: &str,
    description: &str,
    args: &[String],
) -> std::result::Result<DerivationArgs, CliError> {
    parse_derivation_args(program, description, args)
}

/// The strength and network accepted by the mnemonic generation tool.
#[derive(Debug, Clone)]
pub struct MnemonicArgs {
    /// Entropy strength in bits.
    pub strength: usize,
    /// The Bitcoin network whose root key version is reported.
    pub network: Network,
}

/// Parses the `--strength` flag of the mnemonic generation tool (mainnet).
///
/// # Errors
/// Returns [`CliError::Help`] for `-h`/`--help`, [`CliError::Version`] for
/// `-V`/`--version`, and [`CliError::Invalid`] for anything that is not one of
/// the five BIP39 strengths.
pub fn parse_strength_args(args: &[String]) -> std::result::Result<usize, CliError> {
    parse_mnemonic_args("generate-mnemonic", args).map(|parsed| parsed.strength)
}

/// Parses the `--strength` and `--network` options of `generate-mnemonic`.
///
/// # Errors
/// Returns [`CliError::Help`] for `-h`/`--help`, [`CliError::Version`] for
/// `-V`/`--version`, and [`CliError::Invalid`] for unknown flags or invalid
/// values.
pub fn parse_mnemonic_args(
    program: &str,
    args: &[String],
) -> std::result::Result<MnemonicArgs, CliError> {
    const CHOICES: [usize; 5] = [128, 160, 192, 224, 256];

    let mut strength: Option<usize> = None;
    let mut network: Option<Network> = None;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => return Err(CliError::Help(strength_usage(program))),
            "-V" | "--version" => return Err(CliError::Version),
            "-s" | "--strength" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid("argument -s/--strength: expected one argument".to_string())
                })?;
                strength = Some(parse_strength(value, &CHOICES)?);
            }
            "--network" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid("argument --network: expected one argument".to_string())
                })?;
                network = Some(parse_network(value)?);
            }
            other if other.starts_with("--network=") => {
                let value = other.strip_prefix("--network=").expect("checked prefix");
                network = Some(parse_network(value)?);
            }
            other => {
                let value = other
                    .strip_prefix("--strength=")
                    .or_else(|| other.strip_prefix("-s").filter(|rest| !rest.is_empty()))
                    .ok_or_else(|| CliError::Invalid(format!("unrecognized arguments: {other}")))?;
                strength = Some(parse_strength(value, &CHOICES)?);
            }
        }
        index += 1;
    }

    Ok(MnemonicArgs {
        strength: strength.unwrap_or(128),
        network: network.unwrap_or_default(),
    })
}

/// Unwraps a parse result, handling help, version and usage errors.
///
/// `version` is the caller crate's `env!("CARGO_PKG_VERSION")`, so the version
/// line always names the binary the user invoked.
///
/// # Panics
/// Does not return when the outcome is [`CliError::Help`],
/// [`CliError::Version`] or [`CliError::Invalid`]; it prints the message and
/// exits instead.
pub fn resolve<T>(program: &str, version: &str, outcome: std::result::Result<T, CliError>) -> T {
    match outcome {
        Ok(value) => value,
        Err(CliError::Help(text)) => {
            println!("{text}");
            std::process::exit(0);
        }
        Err(CliError::Version) => {
            println!("{program} {version}");
            std::process::exit(0);
        }
        Err(CliError::Invalid(message)) => {
            eprintln!("{program}: error: {message}");
            eprintln!("Try '{program} --help' for more information.");
            std::process::exit(2);
        }
    }
}

/// Prints a serialisable result as indented JSON, or reports the failure.
///
/// # Panics
/// Does not return when `result` is an error; it prints `Error: ...` to stderr
/// and exits with status 1.
pub fn print_json<T: Serialize>(result: crate::error::Result<T>) {
    match result {
        Ok(value) => println!("{}", json::to_string_pretty(&value, 4)),
        Err(error) => {
            eprintln!("Error: {error}");
            std::process::exit(1);
        }
    }
}

/// Extracts the value of `--count=5` or `-n5` style flags.
fn inline_count_value(arg: &str) -> Option<&str> {
    arg.strip_prefix("--count=")
        .or_else(|| arg.strip_prefix("-n").filter(|value| !value.is_empty()))
}

fn parse_network(value: &str) -> std::result::Result<Network, CliError> {
    Network::from_name(value).ok_or_else(|| {
        CliError::Invalid(format!(
            "argument --network: invalid choice: '{value}' (choose from {})",
            Network::CHOICES
        ))
    })
}

fn parse_count(value: &str, label: &str) -> std::result::Result<usize, CliError> {
    match value.parse::<i64>() {
        Ok(parsed) if parsed >= 1 => Ok(parsed as usize),
        Ok(_) => Err(CliError::Invalid(format!(
            "{label}: number of addresses must be at least 1"
        ))),
        Err(_) => Err(CliError::Invalid(format!(
            "{label}: invalid positive_count value: '{value}'"
        ))),
    }
}

fn parse_strength(value: &str, choices: &[usize]) -> std::result::Result<usize, CliError> {
    let list = choices
        .iter()
        .map(usize::to_string)
        .collect::<Vec<String>>()
        .join(", ");

    value
        .parse::<usize>()
        .ok()
        .filter(|parsed| choices.contains(parsed))
        .ok_or_else(|| {
            CliError::Invalid(format!(
                "argument -s/--strength: invalid choice: {value} (choose from {list})"
            ))
        })
}

/// Exit-code documentation shared by the derivation tools' `--help`.
const EXIT_CODES_HELP: &str = "\
exit codes:
  0  success
  1  runtime failure (invalid mnemonic or a derivation error)
  2  usage error (bad arguments, invalid options or an out-of-range value)
";

fn usage(program: &str, description: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-n COUNT] [--count COUNT] [--mnemonic MNEMONIC]\n\
         {indent}[--network NETWORK]\n\n\
         {description}\n\n\
         options:\n  \
         -h, --help           (flag) show this help message and exit\n  \
         -V, --version        (flag) print '{program} <version>' and exit\n  \
         -n COUNT, --count COUNT\n                       \
         (INTEGER, optional) number of addresses to derive (default: 1).\n                       \
         Both --count COUNT and --count=COUNT accepted. Note: -n is kept for\n                       \
         backward compatibility although it conventionally means --dry-run.\n  \
         --mnemonic MNEMONIC  (STRING, optional) quoted 12- or 24-word BIP39\n                       \
         mnemonic; defaults to the public test mnemonic. Both\n                       \
         --mnemonic MNEMONIC and --mnemonic=MNEMONIC accepted.\n  \
         --network NETWORK    (STRING, optional) one of mainnet, testnet, signet\n                       \
         or regtest (default: mainnet). Both --network NETWORK and\n                       \
         --network=NETWORK accepted.\n\n\
         {EXIT_CODES_HELP}",
        indent = " ".repeat(8 + program.len())
    )
}

fn strength_usage(program: &str) -> String {
    let indent = " ".repeat(8 + program.len());
    format!(
        "usage: {program} [-h] [-V] [-s STRENGTH] [--strength STRENGTH]\n\
         {indent}[--network NETWORK]\n\n\
         Generate a BIP39 mnemonic, seed, and BIP32 root key.\n\n\
         options:\n  \
         -h, --help            (flag) show this help message and exit\n  \
         -V, --version         (flag) print '{program} <version>' and exit\n  \
         -s STRENGTH, --strength STRENGTH\n                       \
         (INTEGER, optional; one of 128, 160, 192, 224, 256)\n                       \
         Strength of the mnemonic in bits (default: 128 for 12 words,\n                       \
         256 for 24 words). Both --strength N and --strength=N accepted.\n  \
         --network NETWORK     (STRING, optional) one of mainnet, testnet, signet\n                       \
         or regtest (default: mainnet). Both --network NETWORK and\n                       \
         --network=NETWORK accepted.\n\n\
         {EXIT_CODES_HELP}"
    )
}

/// The passphrase and network accepted by `brain-wallet`.
#[derive(Debug, Clone)]
pub struct BrainWalletArgs {
    /// The brain wallet passphrase.
    pub passphrase: String,
    /// The Bitcoin network to encode the address and WIF for.
    pub network: Network,
}

/// Help text for `brain-wallet`.
pub fn passphrase_usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--passphrase PASSPHRASE] [--network NETWORK]\n\n\
         Derive a Bitcoin address from a BIP39-passphrase-style brain wallet.\n\n\
         options:\n  \
         -h, --help                  (flag) show this help message and exit\n  \
         -V, --version               (flag) print '{program} <version>' and exit\n  \
         --passphrase PASSPHRASE     (STRING, optional) passphrase; an empty\n                              \
         passphrase derives the well-known empty wallet. Both\n                              \
         --passphrase VALUE and --passphrase=VALUE accepted.\n  \
         --network NETWORK           (STRING, optional) one of mainnet, testnet,\n                              \
         signet or regtest (default: mainnet). Both\n                              \
         --network NETWORK and --network=NETWORK accepted.\n\n\
         {EXIT_CODES_HELP}"
    )
}

/// Parses the `--passphrase` option of `brain-wallet` (mainnet).
///
/// Prefer [`parse_brain_wallet_args`] when the network is also needed.
pub fn parse_passphrase_args(
    program: &str,
    args: &[String],
) -> std::result::Result<String, CliError> {
    parse_brain_wallet_args(program, args).map(|parsed| parsed.passphrase)
}

/// Parses the `--passphrase` and `--network` options of `brain-wallet`,
/// rejecting unknown options and positional arguments.
pub fn parse_brain_wallet_args(
    program: &str,
    args: &[String],
) -> std::result::Result<BrainWalletArgs, CliError> {
    let mut passphrase: Option<String> = None;
    let mut network: Option<Network> = None;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => return Err(CliError::Help(passphrase_usage(program))),
            "-V" | "--version" => return Err(CliError::Version),
            "--passphrase" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid("argument --passphrase: expected one argument".to_string())
                })?;
                passphrase = Some(value.clone());
            }
            "--network" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid("argument --network: expected one argument".to_string())
                })?;
                network = Some(parse_network(value)?);
            }
            other if other.starts_with("--passphrase=") => {
                passphrase = Some(
                    other
                        .strip_prefix("--passphrase=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            other if other.starts_with("--network=") => {
                network = Some(parse_network(
                    other.strip_prefix("--network=").expect("checked prefix"),
                )?);
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(CliError::Invalid(format!(
                    "unrecognized arguments: {other}"
                )));
            }
            other => {
                return Err(CliError::Invalid(format!(
                    "unexpected positional argument '{other}'; use --passphrase"
                )));
            }
        }
        index += 1;
    }

    Ok(BrainWalletArgs {
        passphrase: passphrase.unwrap_or_default(),
        network: network.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().copied().map(String::from).collect()
    }

    #[test]
    fn defaults_to_one_address_from_the_test_mnemonic() {
        let parsed = parse_derivation_args("tool", "desc", &[]).expect("parses");

        assert_eq!(parsed.mnemonic, DEFAULT_MNEMONIC);
        assert_eq!(parsed.count, 1);
    }

    #[test]
    fn accepts_named_count_and_mnemonic_options() {
        let parsed = parse_derivation_args(
            "tool",
            "desc",
            &args(&["--count", "4", "--mnemonic", "word"]),
        )
        .expect("parses");

        assert_eq!(parsed.mnemonic, "word");
        assert_eq!(parsed.count, 4);

        let parsed = parse_derivation_args(
            "tool",
            "desc",
            &args(&["--count=7", "--mnemonic=other word"]),
        )
        .expect("parses");

        assert_eq!(parsed.mnemonic, "other word");
        assert_eq!(parsed.count, 7);
    }

    #[test]
    fn accepts_short_count_flags() {
        let parsed = parse_derivation_args("tool", "desc", &args(&["--mnemonic", "word", "-n7"]))
            .expect("parses");

        assert_eq!(parsed.mnemonic, "word");
        assert_eq!(parsed.count, 7);
    }

    #[test]
    fn rejects_positional_arguments() {
        assert!(matches!(
            parse_derivation_args("tool", "desc", &args(&["5"])),
            Err(CliError::Invalid(_))
        ));
        assert!(matches!(
            parse_derivation_args("tool", "desc", &args(&["word"])),
            Err(CliError::Invalid(_))
        ));
        assert!(matches!(
            parse_derivation_args("tool", "desc", &args(&["--", "-word"])),
            Err(CliError::Invalid(_))
        ));
    }

    #[test]
    fn rejects_a_count_below_one() {
        assert!(matches!(
            parse_derivation_args("tool", "desc", &args(&["-n", "0"])),
            Err(CliError::Invalid(_))
        ));
    }

    #[test]
    fn help_is_returned_for_the_help_flag() {
        assert!(matches!(
            parse_derivation_args("tool", "desc", &args(&["--help"])),
            Err(CliError::Help(_))
        ));
    }

    #[test]
    fn all_types_rejects_duplicated_mnemonic_option_values_gracefully() {
        let parsed = parse_all_types_args(
            "tool",
            "desc",
            &args(&["--mnemonic=word", "--mnemonic", "last"]),
        )
        .expect("parses");

        assert_eq!(parsed.mnemonic, "last");
        assert_eq!(parsed.count, 1);
    }

    #[test]
    fn all_types_accepts_named_count_and_mnemonic() {
        let parsed = parse_all_types_args(
            "tool",
            "desc",
            &args(&["--count", "3", "--mnemonic", "word"]),
        )
        .expect("parses");

        assert_eq!(parsed.count, 3);
        assert_eq!(parsed.mnemonic, "word");
    }

    #[test]
    fn strength_defaults_to_128_and_rejects_other_values() {
        assert_eq!(parse_strength_args(&[]).expect("parses"), 128);
        assert_eq!(
            parse_strength_args(&args(&["-s", "256"])).expect("parses"),
            256
        );
        assert!(parse_strength_args(&args(&["-s", "129"])).is_err());
    }

    #[test]
    fn version_flag_is_recognised_by_every_parser() {
        for flag in ["-V", "--version"] {
            assert!(matches!(
                parse_derivation_args("tool", "desc", &args(&[flag])),
                Err(CliError::Version)
            ));
            assert!(matches!(
                parse_all_types_args("tool", "desc", &args(&[flag])),
                Err(CliError::Version)
            ));
            assert!(matches!(
                parse_strength_args(&args(&[flag])),
                Err(CliError::Version)
            ));
            assert!(matches!(
                parse_passphrase_args("tool", &args(&[flag])),
                Err(CliError::Version)
            ));
        }
    }

    #[test]
    fn passphrase_args_accept_named_option_and_reject_positionals() {
        assert_eq!(
            parse_passphrase_args("tool", &args(&["--passphrase", "correct horse"]))
                .expect("parses"),
            "correct horse"
        );
        assert_eq!(
            parse_passphrase_args("tool", &args(&["--passphrase=correct horse"])).expect("parses"),
            "correct horse"
        );
        assert_eq!(parse_passphrase_args("tool", &[]).expect("parses"), "");
        assert!(matches!(
            parse_passphrase_args("tool", &args(&["--bogus"])),
            Err(CliError::Invalid(_))
        ));
        assert!(matches!(
            parse_passphrase_args("tool", &args(&["correct", "horse"])),
            Err(CliError::Invalid(_))
        ));
    }
}
