//! Prints the lab protocol's identifiers as `key=value` lines,
//! for the places where a platform needs one but runs no code:
//! Android's manifest resources and iOS's entitlements.

use lab_protocol::{apdu, ble};

fn main() {
    println!("service={}", ble::SERVICE);
    println!("challenge={}", ble::CHALLENGE);
    println!("response={}", ble::RESPONSE);
    println!("verdict={}", ble::VERDICT);
    println!("application={}", apdu::AID.to_string().to_uppercase());
}
