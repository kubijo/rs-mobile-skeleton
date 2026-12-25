//! Prints the lab protocol's identifiers as `key=value` lines.
//!
//! A platform's packaging has to name some of them where no code runs: Android's manifest
//! resources name the NFC application a card service answers for, and so do iOS's entitlements.
//! The build reads them from here, so that they are written down once, in this crate.

use lab_protocol::{apdu, ble, hex};

fn main() {
    println!("service={}", ble::SERVICE);
    println!("challenge={}", ble::CHALLENGE);
    println!("response={}", ble::RESPONSE);
    println!("verdict={}", ble::VERDICT);
    println!("application={}", hex(&apdu::AID).to_uppercase());
}
