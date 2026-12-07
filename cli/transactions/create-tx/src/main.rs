//! Create an unsigned Bitcoin transaction from a JSON request.
//!
//! The request is read from the first command-line argument or from stdin when
//! no argument is given. The hex-encoded unsigned transaction is written to
//! stdout.

use std::io::{self, Read};

use btcx_lib::{create_unsigned, CreateTxRequest, Network};

fn usage(program: &str) {
    eprintln!("Usage: {program} [json_input]");
    eprintln!("Reads the JSON request from stdin when json_input is omitted.");
    eprintln!("Example JSON:");
    eprintln!(
        r#"{{"utxos": [{{"txid": "...", "vout": 0, "amount": 100000, "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"}}], "outputs": [{{"address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "amount": 50000}}], "change_address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "fee_rate": 1.0}}"#
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let program = args.first().map(String::as_str).unwrap_or("create-tx");

    let json_input = match args.get(1) {
        Some(input) => input.clone(),
        None => {
            let mut buffer = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut buffer) {
                eprintln!("Error reading stdin: {e}");
                std::process::exit(1);
            }
            buffer
        }
    };

    let request: CreateTxRequest = match serde_json::from_str(&json_input) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("Error parsing JSON: {e}");
            usage(program);
            std::process::exit(1);
        }
    };

    match create_unsigned(&request, Network::Bitcoin) {
        Ok(tx) => println!("{}", tx.to_hex()),
        Err(e) => {
            eprintln!("Error creating transaction: {e}");
            std::process::exit(1);
        }
    }
}
