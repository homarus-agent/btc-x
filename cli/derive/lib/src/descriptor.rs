//! Output descriptor generation for BIP44, BIP49, BIP84 and BIP86 wallets.
//!
//! Descriptors are public and read-only by default. Private descriptors are
//! only added when [`DescriptorOptions::private`] is set and the input key
//! actually contains private material.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use bitcoin::bip32::{Xpriv, Xpub};
use bitcoin::secp256k1::Secp256k1;
use bitcoin::{PrivateKey, PublicKey, XOnlyPublicKey};
use serde::Serialize;

use crate::address::AddressScheme;
use crate::cli::CliError;
use crate::error::{GenError, Result};
use crate::json;
use crate::keys::{base58_check, render_path, ExtendedKey, KeyVersion, PathElement};
use crate::mnemonic;
use crate::network::Network;

/// One supported descriptor purpose.
#[derive(Debug, Clone, Copy)]
struct PurposeSpec {
    purpose: u32,
    label: &'static str,
    scheme: AddressScheme,
}

const PURPOSES: [PurposeSpec; 4] = [
    PurposeSpec {
        purpose: 44,
        label: "legacy (P2PKH)",
        scheme: AddressScheme::P2pkh,
    },
    PurposeSpec {
        purpose: 49,
        label: "nested segwit (P2SH-P2WPKH)",
        scheme: AddressScheme::P2shP2wpkh,
    },
    PurposeSpec {
        purpose: 84,
        label: "native segwit (P2WPKH)",
        scheme: AddressScheme::P2wpkh,
    },
    PurposeSpec {
        purpose: 86,
        label: "taproot (P2TR)",
        scheme: AddressScheme::P2tr,
    },
];

/// Command line options accepted by `gen-descriptors`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptorOptions {
    /// Seed file with one BIP39 mnemonic per line.
    pub input: Option<PathBuf>,
    /// Inline key: mnemonic, extended key (`xprv`/`xpub`) or compressed WIF.
    pub key: Option<String>,
    /// Inline BIP39 mnemonic.
    pub mnemonic: Option<String>,
    /// Output directory; when omitted JSON is printed to stdout.
    pub outdir: Option<PathBuf>,
    /// BIP39 passphrase for mnemonic input.
    pub passphrase: String,
    /// Account index below the purpose / coin type level.
    pub account: u32,
    /// BIP purposes to generate, in canonical order.
    pub purposes: Vec<u32>,
    /// Use testnet coin type and `tpub`/`tprv` versions.
    pub testnet: bool,
    /// Bitcoin network used for coin type, keys and report metadata.
    pub network: Network,
    /// Also emit private descriptors (off by default).
    pub private: bool,
    /// Optional key origin for account-level or WIF input, e.g.
    /// `73c5da0a/84'/0'/0'`.
    pub origin: Option<String>,
    /// Print progress to stderr.
    pub verbose: bool,
}

impl Default for DescriptorOptions {
    fn default() -> Self {
        Self {
            input: None,
            key: None,
            mnemonic: None,
            outdir: None,
            passphrase: String::new(),
            account: 0,
            purposes: PURPOSES.iter().map(|spec| spec.purpose).collect(),
            testnet: false,
            network: Network::Mainnet,
            private: false,
            origin: None,
            verbose: false,
        }
    }
}

/// The receive and change descriptors for one script type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DescriptorSet {
    /// Receive chain descriptor (`/0/*`), or the single-key descriptor for WIF input.
    pub receive: String,
    /// Change chain descriptor (`/1/*`), omitted for single-key WIF input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
}

/// One script type's descriptor bundle for one key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DescriptorEntry {
    /// One-based line number in a seed file, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed_line: Option<usize>,
    /// One-based seed counter, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed_index: Option<usize>,
    /// BIP purpose, for example `84`.
    pub purpose: u32,
    /// Human readable script type.
    pub script_type: String,
    /// Root fingerprint, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_fingerprint: Option<String>,
    /// Account derivation path, when derived from a master key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_path: Option<String>,
    /// Key origin without brackets, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_origin: Option<String>,
    /// Canonical account extended public key, when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xpub: Option<String>,
    /// Canonical account extended private key (private mode only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xprv: Option<String>,
    /// Public read-only descriptors.
    pub descriptors: DescriptorSet,
    /// Private descriptors, only present when `--private` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_descriptors: Option<DescriptorSet>,
}

/// The document produced by `gen-descriptors`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DescriptorReport {
    /// `mainnet`, `testnet`, `signet` or `regtest`.
    pub network: &'static str,
    /// True when no private descriptors are present.
    pub watch_only: bool,
    /// One entry per seed and script type.
    pub wallets: Vec<DescriptorEntry>,
}

/// Parses the arguments of `gen-descriptors`.
///
/// # Errors
/// Returns [`CliError::Help`], [`CliError::Version`] or [`CliError::Invalid`]
/// for the usual CLI outcomes.
pub fn parse_args(
    program: &str,
    args: &[String],
) -> std::result::Result<DescriptorOptions, CliError> {
    let mut options = DescriptorOptions::default();
    let mut input_set = false;
    let mut key_set = false;
    let mut mnemonic_set = false;
    let mut purposes: Option<Vec<u32>> = None;
    let mut script_types: Option<Vec<AddressScheme>> = None;
    let mut positional_only = false;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            positional_only = true;
            index += 1;
            continue;
        }
        if positional_only {
            return Err(CliError::Invalid(format!("unrecognized arguments: {arg}")));
        }

        match arg {
            "-h" | "--help" => return Err(CliError::Help(usage(program))),
            "-V" | "--version" => return Err(CliError::Version),
            "-v" | "--verbose" => options.verbose = true,
            "--no-verbose" => options.verbose = false,
            "--private" => options.private = true,
            "--no-private" => options.private = false,
            "--testnet" => {
                options.testnet = true;
                options.network = Network::Testnet;
            }
            "--no-testnet" => {
                options.testnet = false;
                options.network = Network::Mainnet;
            }
            "--input" | "--key" | "--mnemonic" | "--outdir" | "--output" | "-o"
            | "--passphrase" | "--account" | "--purpose" | "--script-type" | "--origin"
            | "--network" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid(format!("argument {arg}: expected one argument"))
                })?;
                let flag = match arg {
                    "-o" | "--output" => "--outdir",
                    other => other,
                };
                match flag {
                    "--input" => input_set = true,
                    "--key" => key_set = true,
                    "--mnemonic" => mnemonic_set = true,
                    _ => {}
                }
                apply_value(&mut options, &mut purposes, &mut script_types, flag, value)?;
            }
            other => match inline_value(other) {
                Some((flag, value)) => {
                    let flag = if flag == "--output" { "--outdir" } else { flag };
                    match flag {
                        "--input" => input_set = true,
                        "--key" => key_set = true,
                        "--mnemonic" => mnemonic_set = true,
                        _ => {}
                    }
                    apply_value(&mut options, &mut purposes, &mut script_types, flag, value)?;
                }
                None => {
                    return Err(CliError::Invalid(format!(
                        "unrecognized arguments: {other}"
                    )));
                }
            },
        }
        index += 1;
    }

    let modes = usize::from(input_set) + usize::from(key_set) + usize::from(mnemonic_set);
    if modes > 1 {
        return Err(CliError::Invalid(
            "--input, --key and --mnemonic are mutually exclusive".to_string(),
        ));
    }
    if purposes.is_some() && script_types.is_some() {
        return Err(CliError::Invalid(
            "--purpose and --script-type are mutually exclusive".to_string(),
        ));
    }

    let selected = if let Some(purposes) = purposes {
        purposes
    } else if let Some(script_types) = script_types {
        script_types
            .into_iter()
            .map(|scheme| {
                PURPOSES
                    .iter()
                    .find(|spec| spec.scheme == scheme)
                    .map(|spec| spec.purpose)
                    .expect("every supported scheme has a purpose")
            })
            .collect()
    } else {
        PURPOSES.iter().map(|spec| spec.purpose).collect()
    };

    let mut selected = selected;
    selected.sort_unstable();
    selected.dedup();
    options.purposes = selected;

    Ok(options)
}

/// Extracts the value of `--flag=value` style arguments.
fn inline_value(arg: &str) -> Option<(&str, &str)> {
    const VALUE_FLAGS: [&str; 11] = [
        "--input",
        "--key",
        "--mnemonic",
        "--outdir",
        "--output",
        "--passphrase",
        "--account",
        "--purpose",
        "--script-type",
        "--origin",
        "--network",
    ];

    for flag in VALUE_FLAGS {
        if let Some(rest) = arg.strip_prefix(flag) {
            if let Some(value) = rest.strip_prefix('=') {
                return Some((flag, value));
            }
        }
    }
    None
}

fn apply_value(
    options: &mut DescriptorOptions,
    purposes: &mut Option<Vec<u32>>,
    script_types: &mut Option<Vec<AddressScheme>>,
    flag: &str,
    value: &str,
) -> std::result::Result<(), CliError> {
    match flag {
        "--input" => options.input = Some(PathBuf::from(value)),
        "--key" => options.key = Some(value.to_string()),
        "--mnemonic" => options.mnemonic = Some(value.to_string()),
        "--outdir" => options.outdir = Some(PathBuf::from(value)),
        "--passphrase" => options.passphrase = value.to_string(),
        "--account" => {
            let account = value.parse::<u32>().map_err(|_| {
                CliError::Invalid(format!("argument --account: invalid int value: '{value}'"))
            })?;
            if account > 2_147_483_647 {
                return Err(CliError::Invalid(
                    "argument --account: must be at most 2147483647".to_string(),
                ));
            }
            options.account = account;
        }
        "--purpose" => {
            let list = parse_purposes(value)?;
            purposes.get_or_insert_with(Vec::new).extend(list);
        }
        "--script-type" => {
            let list = parse_script_types(value)?;
            script_types.get_or_insert_with(Vec::new).extend(list);
        }
        "--origin" => {
            options.origin = Some(
                normalize_origin(value)
                    .map_err(|error| CliError::Invalid(format!("argument --origin: {error}")))?,
            );
        }
        "--network" => {
            let network = Network::from_name(value).ok_or_else(|| {
                CliError::Invalid(format!(
                    "argument --network: invalid choice: '{value}' (choose from {})",
                    Network::CHOICES
                ))
            })?;
            options.network = network;
            options.testnet = network == Network::Testnet;
        }
        _ => unreachable!("only value flags are dispatched here"),
    }
    Ok(())
}

fn parse_purposes(value: &str) -> std::result::Result<Vec<u32>, CliError> {
    let mut parsed = Vec::new();
    for item in value.split(',') {
        let item = item.trim();
        let purpose = item.parse::<u32>().map_err(|_| {
            CliError::Invalid(format!(
                "argument --purpose: invalid value '{item}' (choose from 44, 49, 84, 86)"
            ))
        })?;
        if !PURPOSES.iter().any(|spec| spec.purpose == purpose) {
            return Err(CliError::Invalid(format!(
                "argument --purpose: unsupported purpose {purpose} (choose from 44, 49, 84, 86)"
            )));
        }
        parsed.push(purpose);
    }
    if parsed.is_empty() {
        return Err(CliError::Invalid(
            "argument --purpose: at least one purpose is required".to_string(),
        ));
    }
    Ok(parsed)
}

fn parse_script_types(value: &str) -> std::result::Result<Vec<AddressScheme>, CliError> {
    let mut parsed = Vec::new();
    for item in value.split(',') {
        let item = item.trim();
        let scheme = AddressScheme::from_name(item).ok_or_else(|| {
            CliError::Invalid(format!(
                "argument --script-type: invalid value '{item}' \
                 (choose from p2pkh, p2sh-p2wpkh, p2wpkh, p2tr)"
            ))
        })?;
        parsed.push(scheme);
    }
    if parsed.is_empty() {
        return Err(CliError::Invalid(
            "argument --script-type: at least one script type is required".to_string(),
        ));
    }
    Ok(parsed)
}

/// Validates a key origin and strips optional surrounding brackets.
fn normalize_origin(value: &str) -> Result<String> {
    let text = value.trim();
    let text = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(text);
    let mut parts = text.split('/');
    let fingerprint = parts.next().unwrap_or_default();
    if fingerprint.len() != 8 || !fingerprint.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(GenError::Usage(
            "root fingerprint must be 8 hexadecimal characters".to_string(),
        ));
    }

    let mut normalized = fingerprint.to_lowercase();
    for element in parts {
        let cleaned = element
            .trim()
            .trim_end_matches(['\'', 'h'])
            .parse::<u32>()
            .map_err(|_| {
                GenError::Usage(format!(
                    "invalid derivation path element '{element}' in key origin"
                ))
            })?;
        normalized.push('/');
        normalized.push_str(&cleaned.to_string());
        if element.ends_with('\'') || element.ends_with('h') {
            normalized.push('\'');
        }
    }
    Ok(normalized)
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
         Generate public read-only (and optionally private) output descriptors.\n\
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
         (STRING, optional) output directory; writes descriptors.json and\n                        \
         descriptors.txt instead of printing JSON to stdout\n  \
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
         WIF input, e.g. '73c5da0a/84\\'/0\\'/0\\''\n  \
         --network NETWORK     (STRING, optional) one of mainnet, testnet, signet\n                        \
         or regtest (default: mainnet). Both --network NETWORK and\n                        \
         --network=NETWORK accepted.\n  \
         --testnet, --no-testnet\n                        \
         (flag pair, optional) shorthand for --network testnet / mainnet\n  \
         --private, --no-private\n                        \
         (flag pair, optional) also emit private descriptors (default: public only)\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (I/O, mnemonic or derivation error)\n\
           2  usage error (bad arguments, invalid options or an out-of-range value)\n",
        space = " ".repeat(8 + program.len())
    )
}

/// Generates descriptors without writing them anywhere.
///
/// # Errors
/// Returns [`GenError::Usage`] for invalid input combinations or unsupported
/// keys, and propagates mnemonic, derivation and I/O failures.
pub fn generate(options: &DescriptorOptions) -> Result<DescriptorReport> {
    let specs = selected_purposes(&options.purposes)?;
    let mut entries = Vec::new();
    let mut effective_network = effective_network(options);

    if let Some(mnemonic_phrase) = &options.mnemonic {
        if options.origin.is_some() {
            return Err(GenError::Usage(
                "argument --origin: only valid with account-level or WIF --key input".to_string(),
            ));
        }
        let seed = mnemonic::seed(mnemonic_phrase, &options.passphrase)?;
        let master = ExtendedKey::master_on(&seed, effective_network)?;
        let fingerprint = hex::encode(master.fingerprint());
        derive_master_entries(
            &master,
            &fingerprint,
            options,
            effective_network,
            &specs,
            None,
            None,
            &mut entries,
        )?;
    } else if let Some(key) = &options.key {
        effective_network = run_inline_key(key, options, &specs, &mut entries)?;
    } else if let Some(path) = &options.input {
        if options.origin.is_some() {
            return Err(GenError::Usage(
                "argument --origin: only valid with account-level or WIF --key input".to_string(),
            ));
        }
        run_seed_file(path, options, &specs, &mut entries)?;
    } else {
        if options.origin.is_some() {
            return Err(GenError::Usage(
                "argument --origin: only valid with account-level or WIF --key input".to_string(),
            ));
        }
        let seed = mnemonic::seed(mnemonic::DEFAULT_MNEMONIC, &options.passphrase)?;
        let master = ExtendedKey::master_on(&seed, effective_network)?;
        let fingerprint = hex::encode(master.fingerprint());
        derive_master_entries(
            &master,
            &fingerprint,
            options,
            effective_network,
            &specs,
            None,
            None,
            &mut entries,
        )?;
    }

    Ok(DescriptorReport {
        network: effective_network.as_str(),
        watch_only: !options.private,
        wallets: entries,
    })
}

/// Resolves the network from the dedicated option and the legacy `--testnet`
/// flag.
fn effective_network(options: &DescriptorOptions) -> Network {
    if options.testnet {
        Network::Testnet
    } else {
        options.network
    }
}

/// Lets a testnet-prefixed key imply testnet when no network was requested.
fn merge_key_network(requested: Network, key_is_testnet: bool) -> Network {
    if key_is_testnet && requested == Network::Mainnet {
        Network::Testnet
    } else {
        requested
    }
}

/// Generates descriptors and writes them to `--outdir`, or prints JSON to
/// stdout when no output directory was requested.
///
/// # Errors
/// Propagates errors from [`generate`] and file output.
pub fn run(options: &DescriptorOptions) -> Result<DescriptorReport> {
    let report = generate(options)?;

    if let Some(outdir) = &options.outdir {
        std::fs::create_dir_all(outdir)?;
        let json_text = format!("{}\n", json::to_string_pretty(&report, 4));
        write_output_file(
            &outdir.join("descriptors.json"),
            &json_text,
            options.private,
        )?;
        write_output_file(
            &outdir.join("descriptors.txt"),
            &render_text(&report),
            options.private,
        )?;
        if options.verbose {
            eprintln!(
                "Wrote {} descriptor bundle(s) to '{}/'.",
                report.wallets.len(),
                outdir.display()
            );
        }
    } else {
        println!("{}", json::to_string_pretty(&report, 4));
    }

    Ok(report)
}

fn selected_purposes(requested: &[u32]) -> Result<Vec<PurposeSpec>> {
    if requested.is_empty() {
        return Err(GenError::Usage(
            "at least one purpose must be selected".to_string(),
        ));
    }
    let mut specs = Vec::new();
    for spec in PURPOSES {
        if requested.contains(&spec.purpose) {
            specs.push(spec);
        }
    }
    if specs.len() != requested.iter().collect::<HashSet<_>>().len() {
        return Err(GenError::Usage(
            "unsupported purpose requested (choose from 44, 49, 84, 86)".to_string(),
        ));
    }
    Ok(specs)
}

fn run_seed_file(
    path: &Path,
    options: &DescriptorOptions,
    specs: &[PurposeSpec],
    entries: &mut Vec<DescriptorEntry>,
) -> Result<()> {
    let content = read_seed_file(path)?;
    let mut seen = HashSet::new();
    let mut seed_counter = 0usize;

    for (line_number, phrase) in read_mnemonics(&content) {
        if !seen.insert(phrase.clone()) {
            eprintln!("[line {line_number}] duplicate seed, skipping");
            continue;
        }
        let parsed = match mnemonic::parse(&phrase) {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!(
                    "[line {line_number}] invalid BIP39 mnemonic (bad word or checksum), \
                     skipping"
                );
                continue;
            }
        };

        seed_counter += 1;
        let seed = parsed.to_seed(&options.passphrase);
        let network = effective_network(options);
        let master = ExtendedKey::master_on(&seed, network)?;
        let fingerprint = hex::encode(master.fingerprint());
        derive_master_entries(
            &master,
            &fingerprint,
            options,
            network,
            specs,
            Some(line_number),
            Some(seed_counter),
            entries,
        )?;
    }

    if seed_counter == 0 {
        return Err(GenError::Usage(
            "No valid seeds found, nothing written.".to_string(),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn derive_master_entries(
    master: &ExtendedKey,
    fingerprint: &str,
    options: &DescriptorOptions,
    network: Network,
    specs: &[PurposeSpec],
    seed_line: Option<usize>,
    seed_index: Option<usize>,
    entries: &mut Vec<DescriptorEntry>,
) -> Result<()> {
    let coin_type = network.coin_type();
    let key_version = network.key_version(KeyVersion::Xpub);

    for spec in specs {
        let path = [
            PathElement::FixedHardened(spec.purpose),
            PathElement::FixedHardened(coin_type),
            PathElement::FixedHardened(options.account),
        ];
        let node = master.derive_path(&path)?;
        let xpub = node.to_extended_public(key_version);
        let xprv = node.to_extended_private(key_version);
        let account_path = render_path(&path, None);
        let origin = format!(
            "{fingerprint}/{}",
            account_path.strip_prefix("m/").unwrap_or(&account_path)
        );

        entries.push(build_account_entry(
            spec,
            Some(fingerprint.to_string()),
            Some(account_path),
            Some(origin),
            xpub,
            Some(xprv),
            options.private,
            seed_line,
            seed_index,
        )?);
    }
    Ok(())
}

fn run_inline_key(
    key: &str,
    options: &DescriptorOptions,
    specs: &[PurposeSpec],
    entries: &mut Vec<DescriptorEntry>,
) -> Result<Network> {
    let requested = effective_network(options);

    match detect_inline_key(key)? {
        InlineKey::Mnemonic(phrase) => {
            if options.origin.is_some() {
                return Err(GenError::Usage(
                    "argument --origin: only valid with account-level or WIF --key input"
                        .to_string(),
                ));
            }
            let seed = mnemonic::seed(&phrase, &options.passphrase)?;
            let master = ExtendedKey::master_on(&seed, requested)?;
            let fingerprint = hex::encode(master.fingerprint());
            derive_master_entries(
                &master,
                &fingerprint,
                options,
                requested,
                specs,
                None,
                None,
                entries,
            )?;
            Ok(requested)
        }
        InlineKey::MasterPrivate { master, testnet } => {
            if options.origin.is_some() {
                return Err(GenError::Usage(
                    "argument --origin: only valid with account-level or WIF --key input"
                        .to_string(),
                ));
            }
            let effective = merge_key_network(requested, testnet);
            let fingerprint = hex::encode(master.fingerprint());
            derive_master_entries(
                &master,
                &fingerprint,
                options,
                effective,
                specs,
                None,
                None,
                entries,
            )?;
            Ok(effective)
        }
        InlineKey::Account {
            xpub,
            xprv,
            testnet,
        } => {
            let effective = merge_key_network(requested, testnet);
            if options.private && xprv.is_none() {
                return Err(GenError::Usage(
                    "cannot generate private descriptors from an extended public key".to_string(),
                ));
            }
            let (origin, fingerprint) = origin_parts(options.origin.as_deref());

            for spec in specs {
                entries.push(build_account_entry(
                    spec,
                    fingerprint.clone(),
                    None,
                    origin.clone(),
                    xpub.clone(),
                    xprv.clone(),
                    options.private,
                    None,
                    None,
                )?);
            }
            Ok(effective)
        }
        InlineKey::Wif { key } => {
            if !key.compressed {
                return Err(GenError::Usage(
                    "uncompressed WIF keys are not supported for descriptors".to_string(),
                ));
            }
            let (origin, fingerprint) = origin_parts(options.origin.as_deref());
            let origin_prefix = origin
                .as_deref()
                .map(|value| format!("[{value}]"))
                .unwrap_or_default();
            let public = key.public_key(&Secp256k1::new());
            let public_wif = key.to_wif();

            for spec in specs {
                let public_hex = descriptor_public_key_hex(spec.scheme, &public);
                let receive_body =
                    descriptor_body(spec.scheme, &format!("{origin_prefix}{public_hex}"));
                let receive = with_checksum(&receive_body)?;
                let private_descriptors = if options.private {
                    let body =
                        descriptor_body(spec.scheme, &format!("{origin_prefix}{public_wif}"));
                    Some(DescriptorSet {
                        receive: with_checksum(&body)?,
                        change: None,
                    })
                } else {
                    None
                };
                entries.push(DescriptorEntry {
                    seed_line: None,
                    seed_index: None,
                    purpose: spec.purpose,
                    script_type: spec.label.to_string(),
                    root_fingerprint: fingerprint.clone(),
                    account_path: None,
                    key_origin: origin.clone(),
                    xpub: None,
                    xprv: None,
                    descriptors: DescriptorSet {
                        receive,
                        change: None,
                    },
                    private_descriptors,
                });
            }
            Ok(merge_key_network(requested, !key.network.is_mainnet()))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_account_entry(
    spec: &PurposeSpec,
    root_fingerprint: Option<String>,
    account_path: Option<String>,
    origin: Option<String>,
    xpub: String,
    xprv: Option<String>,
    private: bool,
    seed_line: Option<usize>,
    seed_index: Option<usize>,
) -> Result<DescriptorEntry> {
    let origin_prefix = origin
        .as_deref()
        .map(|value| format!("[{value}]"))
        .unwrap_or_default();
    let public_key = format!("{origin_prefix}{xpub}");
    let descriptors = DescriptorSet {
        receive: descriptor(spec.scheme, &format!("{public_key}/0/*"))?,
        change: Some(descriptor(spec.scheme, &format!("{public_key}/1/*"))?),
    };

    let private_descriptors = if private {
        let xprv = xprv.as_deref().ok_or_else(|| {
            GenError::Usage("private descriptor requested without a private key".to_string())
        })?;
        let private_key = format!("{origin_prefix}{xprv}");
        Some(DescriptorSet {
            receive: descriptor(spec.scheme, &format!("{private_key}/0/*"))?,
            change: Some(descriptor(spec.scheme, &format!("{private_key}/1/*"))?),
        })
    } else {
        None
    };

    Ok(DescriptorEntry {
        seed_line,
        seed_index,
        purpose: spec.purpose,
        script_type: spec.label.to_string(),
        root_fingerprint,
        account_path,
        key_origin: origin,
        xpub: Some(xpub),
        xprv: if private { xprv } else { None },
        descriptors,
        private_descriptors,
    })
}

fn origin_parts(origin: Option<&str>) -> (Option<String>, Option<String>) {
    match origin {
        Some(origin) => (
            Some(origin.to_string()),
            origin.split('/').next().map(str::to_string),
        ),
        None => (None, None),
    }
}

fn descriptor_body(scheme: AddressScheme, key_expression: &str) -> String {
    match scheme {
        AddressScheme::P2pkh => format!("pkh({key_expression})"),
        AddressScheme::P2shP2wpkh => format!("sh(wpkh({key_expression}))"),
        AddressScheme::P2wpkh => format!("wpkh({key_expression})"),
        AddressScheme::P2tr => format!("tr({key_expression})"),
    }
}

fn descriptor(scheme: AddressScheme, key_expression: &str) -> Result<String> {
    with_checksum(&descriptor_body(scheme, key_expression))
}

fn descriptor_public_key_hex(scheme: AddressScheme, key: &PublicKey) -> String {
    match scheme {
        AddressScheme::P2tr => XOnlyPublicKey::from(*key).to_string(),
        _ => key.to_string(),
    }
}

/// An inline `--key` value, after format detection.
#[derive(Debug)]
enum InlineKey {
    Mnemonic(String),
    MasterPrivate {
        master: ExtendedKey,
        testnet: bool,
    },
    Account {
        xpub: String,
        xprv: Option<String>,
        testnet: bool,
    },
    Wif {
        key: PrivateKey,
    },
}

fn detect_inline_key(text: &str) -> Result<InlineKey> {
    let normalized = normalize_mnemonic(text);
    if mnemonic::parse(&normalized).is_ok() {
        return Ok(InlineKey::Mnemonic(normalized));
    }

    if let Some(key) = parse_extended_key(text)? {
        return Ok(key);
    }

    if let Ok(key) = PrivateKey::from_wif(text.trim()) {
        return Ok(InlineKey::Wif { key });
    }

    Err(GenError::Usage(
        "Error: unrecognized key format; expected a BIP39 mnemonic, a BIP32 extended \
         key (xprv/xpub/yprv/ypub/zprv/zpub/tprv/tpub/uprv/upub/vprv/vpub) or a \
         compressed WIF private key. If you passed a mnemonic, check the words and checksum."
            .to_string(),
    ))
}

fn parse_extended_key(text: &str) -> Result<Option<InlineKey>> {
    let data = match bs58::decode(text.trim()).with_check(None).into_vec() {
        Ok(data) => data,
        Err(_) => return Ok(None),
    };
    if data.len() != 78 {
        return Ok(None);
    }

    let version: [u8; 4] = data[0..4].try_into().expect("length checked above");
    const PRIVATE_MAINNET: [[u8; 4]; 3] = [
        [0x04, 0x88, 0xAD, 0xE4], // xprv
        [0x04, 0x9D, 0x78, 0x78], // yprv
        [0x04, 0xB2, 0x43, 0x0C], // zprv
    ];
    const PRIVATE_TESTNET: [[u8; 4]; 3] = [
        [0x04, 0x35, 0x83, 0x94], // tprv
        [0x04, 0x4A, 0x4E, 0x28], // uprv
        [0x04, 0x5F, 0x18, 0xBC], // vprv
    ];
    const PUBLIC_MAINNET: [[u8; 4]; 3] = [
        [0x04, 0x88, 0xB2, 0x1E], // xpub
        [0x04, 0x9D, 0x7C, 0xB2], // ypub
        [0x04, 0xB2, 0x47, 0x46], // zpub
    ];
    const PUBLIC_TESTNET: [[u8; 4]; 3] = [
        [0x04, 0x35, 0x87, 0xCF], // tpub
        [0x04, 0x4A, 0x52, 0x62], // upub
        [0x04, 0x5F, 0x1C, 0xF6], // vpub
    ];

    let private_mainnet = PRIVATE_MAINNET.contains(&version);
    let private_testnet = PRIVATE_TESTNET.contains(&version);
    let public_mainnet = PUBLIC_MAINNET.contains(&version);
    let public_testnet = PUBLIC_TESTNET.contains(&version);
    if !(private_mainnet || private_testnet || public_mainnet || public_testnet) {
        let preview: String = text.trim().chars().take(8).collect();
        return Err(GenError::Usage(format!(
            "Error: unknown extended key version prefix of '{preview}...'."
        )));
    }

    let is_private = private_mainnet || private_testnet;
    let is_testnet = private_testnet || public_testnet;
    let depth = data[4];
    let mut payload = [0u8; 78];
    payload.copy_from_slice(&data);

    if is_private {
        payload[0..4].copy_from_slice(&KeyVersion::Xpub.private_bytes());
        let inner = Xpriv::decode(&payload).map_err(|e| GenError::InvalidKey(e.to_string()))?;
        let extended = ExtendedKey::from_xpriv(inner);
        let version = if is_testnet {
            KeyVersion::Tpub
        } else {
            KeyVersion::Xpub
        };
        if depth == 0 {
            Ok(Some(InlineKey::MasterPrivate {
                master: extended,
                testnet: is_testnet,
            }))
        } else {
            Ok(Some(InlineKey::Account {
                xpub: extended.to_extended_public(version),
                xprv: Some(extended.to_extended_private(version)),
                testnet: is_testnet,
            }))
        }
    } else {
        payload[0..4].copy_from_slice(&KeyVersion::Xpub.public_bytes());
        let _ = Xpub::decode(&payload).map_err(|e| GenError::InvalidKey(e.to_string()))?;
        let canonical_version = if is_testnet {
            KeyVersion::Tpub.public_bytes()
        } else {
            KeyVersion::Xpub.public_bytes()
        };
        payload[0..4].copy_from_slice(&canonical_version);
        Ok(Some(InlineKey::Account {
            xpub: base58_check(&payload),
            xprv: None,
            testnet: is_testnet,
        }))
    }
}

/// Computes the BIP380 descriptor checksum for `expression`.
///
/// Returns `None` when the expression contains a character outside the
/// descriptor input charset.
pub fn descriptor_checksum(expression: &str) -> Option<String> {
    const INPUT_CHARSET: &str = concat!(
        "0123456789()[],'/*abcdefgh@:$%{}",
        "IJKLMNOPQRSTUVWXYZ&+-.;<=>?!^_|~",
        "ijklmnopqrstuvwxyzABCDEFGH`#\"\\ "
    );
    const CHECKSUM_CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

    let mut checksum: u64 = 1;
    let mut class: u64 = 0;
    let mut class_count = 0;
    for character in expression.chars() {
        let position = INPUT_CHARSET.find(character)? as u64;
        checksum = poly_mod(checksum, position & 31);
        class = class * 3 + (position >> 5);
        class_count += 1;
        if class_count == 3 {
            checksum = poly_mod(checksum, class);
            class = 0;
            class_count = 0;
        }
    }
    if class_count > 0 {
        checksum = poly_mod(checksum, class);
    }
    for _ in 0..8 {
        checksum = poly_mod(checksum, 0);
    }
    checksum ^= 1;

    let mut encoded = String::with_capacity(8);
    for index in 0..8 {
        let shift = 5 * (7 - index);
        encoded.push(CHECKSUM_CHARSET[((checksum >> shift) & 31) as usize] as char);
    }
    Some(encoded)
}

fn poly_mod(mut checksum: u64, value: u64) -> u64 {
    let top = checksum >> 35;
    checksum = ((checksum & 0x7_FFFF_FFFF) << 5) ^ value;
    if top & 1 != 0 {
        checksum ^= 0x00F5_DEE5_1989;
    }
    if top & 2 != 0 {
        checksum ^= 0x00A9_FDCA_3312;
    }
    if top & 4 != 0 {
        checksum ^= 0x001B_AB10_E32D;
    }
    if top & 8 != 0 {
        checksum ^= 0x0037_06B1_677A;
    }
    if top & 16 != 0 {
        checksum ^= 0x0064_4D62_6FFD;
    }
    checksum
}

/// Appends the BIP380 checksum to a descriptor expression.
///
/// # Errors
/// Returns [`GenError::Usage`] when the expression contains a character that
/// is not part of the descriptor charset.
pub fn with_checksum(expression: &str) -> Result<String> {
    let checksum = descriptor_checksum(expression)
        .ok_or_else(|| GenError::Usage("descriptor contains an invalid character".to_string()))?;
    Ok(format!("{expression}#{checksum}"))
}

fn read_seed_file(path: &Path) -> Result<String> {
    if !path.is_file() {
        return Err(GenError::Usage(format!(
            "Error: input file '{}' not found.",
            path.display()
        )));
    }
    Ok(std::fs::read_to_string(path)?)
}

fn read_mnemonics(content: &str) -> Vec<(usize, String)> {
    content
        .lines()
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            Some((index + 1, normalize_mnemonic(line)))
        })
        .collect()
}

fn normalize_mnemonic(line: &str) -> String {
    line.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_text(report: &DescriptorReport) -> String {
    let mut lines = vec![
        "Bitcoin output descriptors".to_string(),
        format!("Network: {}", report.network),
        format!(
            "Mode: {}",
            if report.watch_only {
                "public read-only"
            } else {
                "includes private descriptors"
            }
        ),
        String::new(),
    ];

    for entry in &report.wallets {
        if let (Some(index), Some(line)) = (entry.seed_index, entry.seed_line) {
            lines.push(format!("Seed #{index:02} (file line {line})"));
        }
        lines.push(format!("BIP{} {}", entry.purpose, entry.script_type));
        if let Some(path) = &entry.account_path {
            lines.push(format!("  Account path        : {path}"));
        }
        if let Some(origin) = &entry.key_origin {
            lines.push(format!("  Key origin          : {origin}"));
        }
        lines.push(format!(
            "  Receive descriptor  : {}",
            entry.descriptors.receive
        ));
        if let Some(change) = &entry.descriptors.change {
            lines.push(format!("  Change descriptor   : {change}"));
        }
        if let Some(private) = &entry.private_descriptors {
            lines.push(format!("  Private receive     : {}", private.receive));
            if let Some(change) = &private.change {
                lines.push(format!("  Private change      : {change}"));
            }
        }
        lines.push(String::new());
    }
    lines.join("\n")
}

pub(crate) fn write_output_file(path: &Path, content: &str, private: bool) -> Result<()> {
    if private {
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;

            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(content.as_bytes())?;
            return Ok(());
        }
    }
    std::fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().copied().map(String::from).collect()
    }

    #[test]
    fn descriptor_checksum_matches_the_bip380_reference() {
        assert_eq!(
            with_checksum("raw(deadbeef)").expect("checksum"),
            "raw(deadbeef)#89f8spxm"
        );
    }

    #[test]
    fn public_descriptors_match_the_default_mnemonic() {
        let options = DescriptorOptions {
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        assert_eq!(report.network, "mainnet");
        assert!(report.watch_only);
        let entry = &report.wallets[0];
        assert_eq!(entry.purpose, 84);
        assert_eq!(entry.root_fingerprint.as_deref(), Some("73c5da0a"));
        assert_eq!(entry.account_path.as_deref(), Some("m/84'/0'/0'"));
        assert_eq!(entry.key_origin.as_deref(), Some("73c5da0a/84'/0'/0'"));
        assert_eq!(
            entry.descriptors.receive,
            "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#wc3n3van"
        );
        assert!(entry.descriptors.receive.contains("/0/*)#"));
        assert!(entry
            .descriptors
            .change
            .as_deref()
            .expect("change")
            .contains("/1/*)#"));
        assert!(entry.xprv.is_none());
        assert!(entry.private_descriptors.is_none());
    }

    #[test]
    fn private_descriptors_use_canonical_xprv_and_are_optional() {
        let options = DescriptorOptions {
            purposes: vec![44],
            private: true,
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        assert!(!report.watch_only);
        let entry = &report.wallets[0];
        assert_eq!(
            entry.xpub.as_deref(),
            Some("xpub6BosfCnifzxcFwrSzQiqu2DBVTshkCXacvNsWGYJVVhhawA7d4R5WSWGFNbi8Aw6ZRc1brxMyWMzG3DSSSSoekkudhUd9yLb6qx39T9nMdj")
        );
        assert!(entry.xprv.as_deref().expect("xprv").starts_with("xprv"));
        let private = entry.private_descriptors.as_ref().expect("private");
        assert!(private.receive.starts_with("pkh([73c5da0a/44'/0'/0']xprv"));
        assert!(!entry.descriptors.receive.contains("xprv"));
    }

    #[test]
    fn every_script_type_has_the_expected_wrapper() {
        let report = generate(&DescriptorOptions::default()).expect("generates");
        let bodies: Vec<&str> = report
            .wallets
            .iter()
            .map(|entry| {
                entry
                    .descriptors
                    .receive
                    .split_once('(')
                    .map(|(prefix, _)| prefix)
                    .expect("wrapper")
            })
            .collect();

        assert_eq!(bodies, vec!["pkh", "sh", "wpkh", "tr"]);
    }

    #[test]
    fn testnet_uses_coin_type_one_and_tpub_keys() {
        let options = DescriptorOptions {
            testnet: true,
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        assert_eq!(report.network, "testnet");
        let entry = &report.wallets[0];
        assert_eq!(entry.account_path.as_deref(), Some("m/84'/1'/0'"));
        assert!(entry.descriptors.receive.contains("tpub"));
        assert!(entry.descriptors.receive.contains("[73c5da0a/84'/1'/0']"));
    }

    #[test]
    fn account_xpub_input_is_public_and_read_only() {
        // Account-level BIP84 key of the default mnemonic (canonical xpub).
        let xpub = "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V";
        let mut options = DescriptorOptions {
            key: Some(xpub.to_string()),
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        let entry = &report.wallets[0];
        assert!(entry.root_fingerprint.is_none());
        assert!(entry.account_path.is_none());
        assert_eq!(
            entry.descriptors.receive,
            with_checksum(&format!("wpkh({xpub}/0/*)")).expect("descriptor")
        );
        assert!(entry.xprv.is_none());

        options.private = true;
        assert!(generate(&options).is_err());
    }

    #[test]
    fn account_zpub_is_normalized_to_canonical_xpub() {
        let zpub = "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs";
        let options = DescriptorOptions {
            key: Some(zpub.to_string()),
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        let entry = &report.wallets[0];
        assert!(entry.xpub.as_deref().expect("xpub").starts_with("xpub"));
        assert!(!entry.descriptors.receive.contains("zpub"));
    }

    #[test]
    fn origin_is_used_for_account_xpub_input() {
        let xpub = "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V";
        let options = DescriptorOptions {
            key: Some(xpub.to_string()),
            purposes: vec![84],
            origin: Some(normalize_origin("73C5DA0A/84'/0'/0'").expect("origin")),
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        let entry = &report.wallets[0];
        assert_eq!(entry.root_fingerprint.as_deref(), Some("73c5da0a"));
        assert_eq!(entry.key_origin.as_deref(), Some("73c5da0a/84'/0'/0'"));
        assert!(entry
            .descriptors
            .receive
            .starts_with("wpkh([73c5da0a/84'/0'/0']xpub"));
    }

    #[test]
    fn wif_generates_single_key_descriptors_without_wildcards() {
        let mut options = DescriptorOptions {
            key: Some("KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn".to_string()),
            purposes: vec![84],
            ..DescriptorOptions::default()
        };
        let report = generate(&options).expect("generates");

        let entry = &report.wallets[0];
        assert!(entry.descriptors.receive.starts_with("wpkh(02"));
        assert!(!entry.descriptors.receive.contains("*"));
        assert!(entry.descriptors.change.is_none());
        assert!(entry.private_descriptors.is_none());

        options.private = true;
        let private = generate(&options).expect("generates");
        assert!(private.wallets[0]
            .private_descriptors
            .as_ref()
            .expect("private")
            .receive
            .starts_with("wpkh(KwDiBf"));
    }

    #[test]
    fn parses_default_and_purpose_options() {
        let parsed = parse_args("gen-descriptors", &[]).expect("parses");
        assert_eq!(parsed.purposes, vec![44, 49, 84, 86]);
        assert!(!parsed.private);
        assert!(!parsed.testnet);

        let parsed = parse_args(
            "gen-descriptors",
            &args(&[
                "--mnemonic",
                mnemonic::DEFAULT_MNEMONIC,
                "--purpose",
                "84,86",
                "--private",
                "--testnet",
            ]),
        )
        .expect("parses");
        assert_eq!(parsed.purposes, vec![84, 86]);
        assert!(parsed.private);
        assert!(parsed.testnet);
    }

    #[test]
    fn parses_script_types_and_rejects_invalid_values() {
        let parsed = parse_args("gen-descriptors", &args(&["--script-type", "p2wpkh,p2tr"]))
            .expect("parses");
        assert_eq!(parsed.purposes, vec![84, 86]);

        assert!(matches!(
            parse_args("gen-descriptors", &args(&["--purpose", "85"])),
            Err(CliError::Invalid(_))
        ));
        assert!(matches!(
            parse_args(
                "gen-descriptors",
                &args(&["--purpose", "84", "--script-type", "p2wpkh"])
            ),
            Err(CliError::Invalid(_))
        ));
    }

    #[test]
    fn rejects_mutually_exclusive_input_modes() {
        assert!(matches!(
            parse_args("gen-descriptors", &args(&["--mnemonic", "x", "--key", "y"])),
            Err(CliError::Invalid(_))
        ));
        assert!(matches!(
            parse_args(
                "gen-descriptors",
                &args(&["--input", "x", "--mnemonic", "y"])
            ),
            Err(CliError::Invalid(_))
        ));
    }

    #[test]
    fn help_and_version_are_supported() {
        assert!(matches!(
            parse_args("gen-descriptors", &args(&["--help"])),
            Err(CliError::Help(text)) if text.contains("usage: gen-descriptors")
        ));
        assert!(matches!(
            parse_args("gen-descriptors", &args(&["-V"])),
            Err(CliError::Version)
        ));
    }

    #[test]
    fn writes_descriptor_files_with_private_permissions() {
        let dir = std::env::temp_dir().join(format!("btcx_desc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let options = DescriptorOptions {
            outdir: Some(dir.clone()),
            private: true,
            purposes: vec![84],
            ..DescriptorOptions::default()
        };

        run(&options).expect("writes");
        let json_text =
            std::fs::read_to_string(dir.join("descriptors.json")).expect("descriptor json");
        assert!(json_text.contains("private_descriptors"));
        assert!(json_text.contains("xprv"));
        assert!(dir.join("descriptors.txt").is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("descriptors.json"))
                .expect("metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
