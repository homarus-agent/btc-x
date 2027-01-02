//! Bitcoin Core `importdescriptors` JSON output.
//!
//! Reuses the generator options and descriptor derivation from
//! [`crate::descriptor`], then formats each public or private descriptor in the
//! JSON shape accepted by Bitcoin Core's `importdescriptors` RPC.

use serde::Serialize;

use crate::cli::CliError;
use crate::descriptor::{self, DescriptorOptions, DescriptorReport};
use crate::error::{GenError, Result};
use crate::json;

/// Default descriptor index range used for both receive and change chains.
pub const DEFAULT_RANGE: [u32; 2] = [0, 999];

/// One entry of the Bitcoin Core `importdescriptors` JSON array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BitcoinCoreDescriptor {
    /// Descriptor string with `h` hardened markers and a BIP380 checksum.
    pub desc: String,
    /// Whether the descriptor is active in the wallet.
    pub active: bool,
    /// True for the change chain, false for the receive chain.
    pub internal: bool,
    /// Index range `[begin, end]` covered by the descriptor.
    pub range: [u32; 2],
    /// Import timestamp; `0` requests rescanning from the genesis block.
    pub timestamp: u64,
}

/// Parses arguments using the same syntax as `gen-descriptors`, with help text
/// tailored to the Bitcoin Core import format.
///
/// # Errors
/// Returns [`CliError::Help`], [`CliError::Version`] or [`CliError::Invalid`].
pub fn parse_args(
    program: &str,
    args: &[String],
) -> std::result::Result<DescriptorOptions, CliError> {
    descriptor::parse_args(program, args).map_err(|error| match error {
        CliError::Help(_) => CliError::Help(usage(program)),
        other => other,
    })
}

/// Builds the Bitcoin Core import descriptor array from a descriptor report.
///
/// # Errors
/// Returns [`GenError::Usage`] when private descriptors are requested but the
/// report does not contain them, or when a descriptor cannot be re-checksummed.
pub fn build_report(
    report: &DescriptorReport,
    private: bool,
) -> Result<Vec<BitcoinCoreDescriptor>> {
    let mut output = Vec::new();
    for entry in &report.wallets {
        let descriptors = if private {
            entry.private_descriptors.as_ref().ok_or_else(|| {
                GenError::Usage("private descriptor requested without a private key".to_string())
            })?
        } else {
            &entry.descriptors
        };

        output.push(core_descriptor(&descriptors.receive, false)?);
        if let Some(change) = &descriptors.change {
            output.push(core_descriptor(change, true)?);
        }
    }
    Ok(output)
}

/// Generates Bitcoin Core import descriptors without writing output.
///
/// # Errors
/// Propagates errors from [`descriptor::generate`] and [`build_report`].
pub fn generate(options: &DescriptorOptions) -> Result<Vec<BitcoinCoreDescriptor>> {
    let report = descriptor::generate(options)?;
    build_report(&report, options.private)
}

/// Generates Bitcoin Core import descriptors and prints them to stdout, or
/// writes `bitcoin-core-descriptors.json` when `--outdir` is set.
///
/// # Errors
/// Propagates errors from [`generate`] and file output.
pub fn run(options: &DescriptorOptions) -> Result<Vec<BitcoinCoreDescriptor>> {
    let descriptors = generate(options)?;

    if let Some(outdir) = &options.outdir {
        std::fs::create_dir_all(outdir)?;
        let path = outdir.join("bitcoin-core-descriptors.json");
        let contents = format!("{}\n", json::to_string_pretty(&descriptors, 4));
        descriptor::write_output_file(&path, &contents, options.private)?;
        if options.verbose {
            eprintln!(
                "Wrote {} Bitcoin Core descriptor(s) to '{}'.",
                descriptors.len(),
                path.display()
            );
        }
    } else {
        println!("{}", json::to_string_pretty(&descriptors, 4));
    }

    Ok(descriptors)
}

fn core_descriptor(descriptor: &str, internal: bool) -> Result<BitcoinCoreDescriptor> {
    Ok(BitcoinCoreDescriptor {
        desc: to_core_notation(descriptor)?,
        active: true,
        internal,
        range: DEFAULT_RANGE,
        timestamp: 0,
    })
}

/// Converts descriptor key origins from `'` to `h` hardened markers and
/// recomputes the checksum to match Bitcoin Core's representation.
fn to_core_notation(descriptor: &str) -> Result<String> {
    let expression = descriptor
        .rsplit_once('#')
        .map_or(descriptor, |(body, _)| body);
    let expression = expression.replace('\'', "h");
    descriptor::with_checksum(&expression)
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-v] [--input INPUT] [--key KEY]\n\
         {space}[--mnemonic MNEMONIC] [--outdir DIR | -o DIR | --output DIR]\n\
         {space}[--passphrase PASSPHRASE] [--account ACCOUNT]\n\
         {space}[--purpose PURPOSE] [--script-type SCRIPT_TYPE]\n\
         {space}[--network NETWORK] [--testnet | --no-testnet]\n\
         {space}[--private | --no-private]\n\
         {space}[--origin ORIGIN] [--verbose | --no-verbose]\n\n\
         Generate Bitcoin Core importdescriptors JSON with h-style key origins.\n\
         JSON is printed to stdout unless --outdir is given; diagnostics go to stderr.\n\n\
         options:\n  \
         -h, --help            (flag) show this help message and exit\n  \
         -V, --version         (flag) print '{program} <version>' and exit\n  \
         -v, --verbose, --no-verbose\n                        \
         (flag pair, optional) print per-item progress to stderr\n  \
         --input INPUT         (STRING, optional) seed file with one BIP39 mnemonic per line\n  \
         --key KEY             (STRING, optional) inline BIP39 mnemonic,\n                        \
         BIP32 extended key (xprv/xpub/yprv/ypub/zprv/zpub/tprv/tpub/uprv/upub/vprv/vpub)\n                        \
         or compressed WIF private key\n  \
         --mnemonic MNEMONIC   (STRING, optional) inline BIP39 mnemonic\n  \
         --outdir DIR, -o DIR, --output DIR\n                        \
         (STRING, optional) output directory; writes\n                        \
         bitcoin-core-descriptors.json instead of printing JSON to stdout\n  \
         --passphrase PASSPHRASE\n                        \
         (STRING, optional) BIP39 passphrase for mnemonic input\n  \
         --account ACCOUNT     (INTEGER, optional) account index, 0..2147483647\n                        \
         (default: 0)\n  \
         --purpose PURPOSE     (STRING, optional) comma-separated purposes from\n                        \
         44, 49, 84, 86 (default: all). Repeatable.\n  \
         --script-type SCRIPT_TYPE\n                        \
         (STRING, optional) comma-separated p2pkh, p2sh-p2wpkh, p2wpkh, p2tr\n                        \
         (default: all). Repeatable; mutually exclusive with --purpose.\n  \
         --origin ORIGIN       (STRING, optional) key origin for account-level or\n                        \
         WIF input, e.g. '73c5da0a/84h/0h/0h'\n  \
         --network NETWORK     (STRING, optional) one of mainnet, testnet, signet\n                        \
         or regtest (default: mainnet). Both --network NETWORK and\n                        \
         --network=NETWORK accepted.\n  \
         --testnet, --no-testnet\n                        \
         (flag pair, optional) shorthand for --network testnet / mainnet\n  \
         --private, --no-private\n                        \
         (flag pair, optional) emit private descriptors (default: public only)\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (I/O, mnemonic or derivation error)\n\
           2  usage error (bad arguments, invalid options or an out-of-range value)\n",
        space = " ".repeat(8 + program.len())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expected_example() -> Vec<serde_json::Value> {
        serde_json::from_str(
            r#"[
  {
    "desc": "wpkh([73c5da0a/84h/0h/0h]xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#afwvtk2s",
    "active": true,
    "internal": false,
    "range": [0, 999],
    "timestamp": 0
  },
  {
    "desc": "wpkh([73c5da0a/84h/0h/0h]xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/1/*)#vatdkr6g",
    "active": true,
    "internal": true,
    "range": [0, 999],
    "timestamp": 0
  }
]"#,
        )
        .expect("valid example json")
    }

    #[test]
    fn matches_the_requested_bitcoin_core_example() {
        let options = DescriptorOptions {
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let descriptors = generate(&options).expect("generates");
        let actual = serde_json::to_value(&descriptors).expect("serialises");

        assert_eq!(actual, serde_json::Value::Array(expected_example()));
    }

    #[test]
    fn private_mode_outputs_private_descriptors() {
        let options = DescriptorOptions {
            purposes: vec![84],
            private: true,
            ..DescriptorOptions::default()
        };
        let descriptors = generate(&options).expect("generates");

        assert_eq!(descriptors.len(), 2);
        assert!(descriptors[0]
            .desc
            .starts_with("wpkh([73c5da0a/84h/0h/0h]xprv"));
        assert!(descriptors[0].desc.contains("#"));
        assert!(descriptors[0].desc.contains("/0/*)#"));
        assert!(descriptors[1].internal);
    }

    #[test]
    fn testnet_and_custom_origins_use_h_notation() {
        let options = DescriptorOptions {
            key: Some(
                "tpubDC5FSnBiZDMmhiuCmWAYsLwgLYrrT9rAqvTySfuCCrgsWz8wxMXUS9Tb9iVMvcRbvFcAHGkMD5Kx8koh4GquNGNTfohfk7pgjhaPCdXpoba"
                    .to_string(),
            ),
            purposes: vec![44],
            testnet: true,
            origin: Some("73c5da0a/44h/1h/0h".to_string()),
            ..DescriptorOptions::default()
        };
        let descriptors = generate(&options).expect("generates");

        assert_eq!(descriptors.len(), 2);
        assert!(descriptors[0]
            .desc
            .starts_with("pkh([73c5da0a/44h/1h/0h]tpub"));
        assert!(descriptors[0].desc.contains("/0/*)#"));
        assert!(descriptors[1].internal);
    }

    #[test]
    fn wif_input_produces_only_one_descriptor() {
        let options = DescriptorOptions {
            key: Some("KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn".to_string()),
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let descriptors = generate(&options).expect("generates");

        assert_eq!(descriptors.len(), 1);
        assert!(!descriptors[0].internal);
        assert!(descriptors[0].desc.starts_with("wpkh(02"));
    }

    #[test]
    fn parse_args_keeps_gen_descriptors_syntax_with_core_help() {
        let options = parse_args(
            "gen-bitcoin-core-descriptors",
            &[
                "--purpose".to_string(),
                "84".to_string(),
                "--private".to_string(),
            ],
        )
        .expect("parses");
        assert_eq!(options.purposes, vec![84]);
        assert!(options.private);

        let outcome = parse_args("gen-bitcoin-core-descriptors", &["--help".to_string()]);
        assert!(matches!(
            outcome,
            Err(CliError::Help(text))
                if text.contains("usage: gen-bitcoin-core-descriptors")
                    && text.contains("importdescriptors")
        ));
    }

    #[test]
    fn writes_json_file_to_outdir() {
        let dir = std::env::temp_dir().join(format!("btcx_core_desc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let options = DescriptorOptions {
            outdir: Some(dir.clone()),
            purposes: vec![84],
            ..DescriptorOptions::default()
        };

        run(&options).expect("writes");
        let text = std::fs::read_to_string(dir.join("bitcoin-core-descriptors.json"))
            .expect("descriptor json");
        assert!(text.contains("\"desc\""));
        assert!(text.contains("\"internal\""));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
