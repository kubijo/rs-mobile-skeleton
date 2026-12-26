//! This machine's own Bluetooth adapter as the bridge, through BlueZ.
//!
//! Unlike the device bridge it holds as many phones as the adapter will take at once, which is
//! what the phone's "stay connected to every reader in range" mode needs to be tried from the
//! reader's side. It has no NFC.
//!
//! BlueZ gives each phone that asks for notifications a channel of its own, so the reader can
//! challenge one phone and not another. A phone counts as connected once it asks for verdicts
//! and as ready once it asks for challenges, which is the order the app asks in.
//!
//! None of this has been run against a real adapter.

// `BlueZ` is a name, written as its makers write it.
#![allow(clippy::doc_markdown)]

use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

use bluer::{
    Adapter, Address, Uuid,
    adv::{Advertisement, AdvertisementHandle},
    gatt::{
        CharacteristicWriter,
        local::{
            Application, Characteristic, CharacteristicControl, CharacteristicControlEvent,
            CharacteristicNotify, CharacteristicNotifyMethod, CharacteristicWrite,
            CharacteristicWriteMethod, Service, characteristic_control,
        },
    },
};
use futures::{FutureExt, StreamExt, pin_mut};
use lab_protocol::{
    ble,
    bridge::{FromBridge, ToBridge, VERSION},
};
use tokio::{io::AsyncWriteExt, sync::mpsc as async_mpsc};

use crate::{
    link::Bridge,
    reader::{Heard, Phone, Tell},
};

/// The code this bridge fails an NFC instruction with: it has no such radio.
const NO_NFC: u8 = 0x10;
/// The code for an instruction naming a phone that is not, or no longer, there.
const NO_PHONE: u8 = 0x11;
/// The code for BlueZ refusing something; the log line beside it says what.
const REFUSED: u8 = 0x12;

/// The adapter, serving the lab's service.
pub struct Bluez {
    adapter: String,
    instructions: async_mpsc::UnboundedSender<Tell>,
    reports: Receiver<Result<Heard, String>>,
}

impl Bluez {
    /// Starts serving on the machine's default adapter.
    ///
    /// # Errors
    ///
    /// When BlueZ is not running, there is no adapter, or it will not serve the lab's service.
    ///
    /// `ranging` says whether to serve the ranging characteristic: a phone takes its presence
    /// to mean there is an ultra-wideband radio behind it.
    pub fn open(ranging: bool) -> Result<Self, String> {
        let (instructions, incoming) = async_mpsc::unbounded_channel();
        let (outgoing, reports) = mpsc::channel();
        let (started, starting) = mpsc::channel();
        thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = started.send(Err(error.to_string()));
                    return;
                }
            };
            runtime.block_on(serve(started, incoming, outgoing, ranging));
        });
        let adapter = starting
            .recv()
            .map_err(|_| "the Bluetooth thread stopped before it started".to_owned())??;
        Ok(Self {
            adapter,
            instructions,
            reports,
        })
    }
}

impl Bridge for Bluez {
    fn name(&self) -> String {
        format!("this machine's adapter {}, no NFC", self.adapter)
    }

    fn send(&mut self, tell: &Tell) -> Result<(), String> {
        self.instructions
            .send(tell.clone())
            .map_err(|_| "the Bluetooth thread is gone".to_owned())
    }

    fn poll(&mut self) -> Result<Vec<Heard>, String> {
        let mut out = Vec::new();
        loop {
            match self.reports.try_recv() {
                Ok(Ok(heard)) => out.push(heard),
                Ok(Err(reason)) => return Err(reason),
                Err(TryRecvError::Empty) => return Ok(out),
                Err(TryRecvError::Disconnected) => {
                    return Err("the Bluetooth thread is gone".to_owned());
                }
            }
        }
    }
}

/// One phone's channels, as far as it has asked for them.
#[derive(Default)]
struct Channels {
    challenge: Option<CharacteristicWriter>,
    verdict: Option<CharacteristicWriter>,
    ranging: Option<CharacteristicWriter>,
}

/// Which phone is which. BlueZ knows them by address; the reader by a small number.
#[derive(Default)]
struct Phones {
    numbers: BTreeMap<Address, Phone>,
    channels: BTreeMap<Phone, Channels>,
    next: Phone,
}

impl Phones {
    fn number(&mut self, address: Address) -> Phone {
        if let Some(number) = self.numbers.get(&address) {
            return *number;
        }
        let number = self.next;
        self.next += 1;
        self.numbers.insert(address, number);
        number
    }

    fn address(&self, phone: Phone) -> Option<Address> {
        self.numbers
            .iter()
            .find(|(_, number)| **number == phone)
            .map(|(address, _)| *address)
    }

    fn forget(&mut self, phone: Phone) {
        self.channels.remove(&phone);
        self.numbers.retain(|_, number| *number != phone);
    }
}

fn uuid(text: &str) -> Uuid {
    text.parse()
        .expect("the protocol's identifiers are well formed")
}

fn notifying(uuid: Uuid) -> (Characteristic, CharacteristicControl) {
    let (control, handle) = characteristic_control();
    let characteristic = Characteristic {
        uuid,
        notify: Some(CharacteristicNotify {
            notify: true,
            method: CharacteristicNotifyMethod::Io,
            ..Default::default()
        }),
        control_handle: handle,
        ..Default::default()
    };
    (characteristic, control)
}

async fn advertise(adapter: &Adapter) -> bluer::Result<AdvertisementHandle> {
    adapter
        .advertise(Advertisement {
            service_uuids: [uuid(ble::SERVICE)].into_iter().collect(),
            discoverable: Some(true),
            local_name: Some("Lab reader".to_owned()),
            ..Default::default()
        })
        .await
}

#[allow(clippy::too_many_lines)]
async fn serve(
    started: Sender<Result<String, String>>,
    mut instructions: async_mpsc::UnboundedReceiver<Tell>,
    reports: Sender<Result<Heard, String>>,
    ranging: bool,
) {
    let said = |phone: Phone, report: FromBridge| {
        let _ = reports.send(Ok(Heard { phone, report }));
    };

    let adapter = match async {
        let session = bluer::Session::new().await?;
        let adapter = session.default_adapter().await?;
        adapter.set_powered(true).await?;
        Ok::<_, bluer::Error>(adapter)
    }
    .await
    {
        Ok(adapter) => adapter,
        Err(error) => {
            let _ = started.send(Err(format!(
                "BlueZ: {error}. Is bluetoothd running, and is there an adapter?"
            )));
            return;
        }
    };

    // A phone's response arrives with the address of the phone that wrote it.
    let (responses, mut responded) = async_mpsc::unbounded_channel::<(Address, Vec<u8>)>();
    let response = Characteristic {
        uuid: uuid(ble::RESPONSE),
        write: Some(CharacteristicWrite {
            write: true,
            write_without_response: true,
            method: CharacteristicWriteMethod::Fun(Box::new(move |value, request| {
                let _ = responses.send((request.device_address, value));
                async { Ok(()) }.boxed()
            })),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (challenge, challenge_asked) = notifying(uuid(ble::CHALLENGE));
    let (verdict, verdict_asked) = notifying(uuid(ble::VERDICT));

    // Ranging messages go both ways on one characteristic.
    let (sent, mut arrived) = async_mpsc::unbounded_channel::<(Address, Vec<u8>)>();
    let (mut both_ways, ranging_asked) = notifying(uuid(ble::RANGING));
    both_ways.write = Some(CharacteristicWrite {
        write: true,
        write_without_response: true,
        method: CharacteristicWriteMethod::Fun(Box::new(move |value, request| {
            let _ = sent.send((request.device_address, value));
            async { Ok(()) }.boxed()
        })),
        ..Default::default()
    });

    let mut characteristics = vec![challenge, response, verdict];
    // Left out, it is still held to the end of this function, so that its stream stays open.
    let _unserved = if ranging {
        characteristics.push(both_ways);
        None
    } else {
        Some(both_ways)
    };
    let application = Application {
        services: vec![Service {
            uuid: uuid(ble::SERVICE),
            primary: true,
            characteristics,
            ..Default::default()
        }],
        ..Default::default()
    };
    // Held for as long as the service is to be served.
    let _serving = match adapter.serve_gatt_application(application).await {
        Ok(handle) => handle,
        Err(error) => {
            let _ = started.send(Err(format!(
                "BlueZ would not serve the lab's service: {error}"
            )));
            return;
        }
    };
    let _ = started.send(Ok(adapter.name().to_owned()));

    let mut phones = Phones::default();
    let mut advertising: Option<AdvertisementHandle> = None;
    // A phone that stops asking for verdicts has left.
    let (left, mut leaving) = async_mpsc::unbounded_channel::<Phone>();
    pin_mut!(challenge_asked);
    pin_mut!(verdict_asked);
    pin_mut!(ranging_asked);

    loop {
        tokio::select! {
            tell = instructions.recv() => {
                let Some(Tell { phone, instruction }) = tell else { return };
                match instruction {
                    ToBridge::Hello => said(0, FromBridge::Hello(VERSION)),
                    ToBridge::BleAdvertise(true) => {
                        if advertising.is_none() {
                            match advertise(&adapter).await {
                                Ok(handle) => advertising = Some(handle),
                                Err(error) => {
                                    let _ = reports.send(Err(format!("BlueZ would not advertise: {error}")));
                                    return;
                                }
                            }
                        }
                    }
                    // Dropping the handle is what stops it.
                    ToBridge::BleAdvertise(false) => advertising = None,
                    ToBridge::BleChallenge(bytes) => {
                        let writer = phones.channels.get_mut(&phone).and_then(|own| own.challenge.as_mut());
                        if let Some(code) = notify(writer, &bytes).await {
                            said(phone, FromBridge::Failed(code));
                        }
                    }
                    ToBridge::BleVerdict(byte) => {
                        let writer = phones.channels.get_mut(&phone).and_then(|own| own.verdict.as_mut());
                        if let Some(code) = notify(writer, &[byte]).await {
                            said(phone, FromBridge::Failed(code));
                        }
                    }
                    ToBridge::BleRanging(bytes) => {
                        let writer = phones.channels.get_mut(&phone).and_then(|own| own.ranging.as_mut());
                        if let Some(code) = notify(writer, &bytes).await {
                            said(phone, FromBridge::Failed(code));
                        }
                    }
                    ToBridge::BleDisconnect => {
                        let dropped = match phones.address(phone).map(|address| adapter.device(address)) {
                            Some(Ok(device)) => device.disconnect().await.is_ok(),
                            _ => false,
                        };
                        if !dropped {
                            said(phone, FromBridge::Failed(NO_PHONE));
                        }
                    }
                    ToBridge::NfcPoll(_) | ToBridge::NfcExchange(_) => said(0, FromBridge::Failed(NO_NFC)),
                }
            }
            event = verdict_asked.next() => {
                let Some(CharacteristicControlEvent::Notify(writer)) = event else { continue };
                let phone = phones.number(writer.device_address());
                phones.channels.entry(phone).or_default().verdict = Some(writer);
                said(phone, FromBridge::BleConnected);
            }
            event = challenge_asked.next() => {
                let Some(CharacteristicControlEvent::Notify(writer)) = event else { continue };
                let phone = phones.number(writer.device_address());
                phones.channels.entry(phone).or_default().challenge = Some(writer);
                // This channel closing is how the phone's leaving is noticed. Waiting on it
                // would borrow the channel for as long as it is open, and it is needed for
                // writing meanwhile, so it is looked at every so often instead.
                tokio::spawn(watch(phone, left.clone()));
                said(phone, FromBridge::BleSubscribed);
            }
            (address, value) = async { responded.recv().await.unwrap_or((Address::any(), Vec::new())) } => {
                if address != Address::any() {
                    said(phones.number(address), FromBridge::BleResponse(value));
                }
            }
            event = ranging_asked.next(), if ranging => {
                let Some(CharacteristicControlEvent::Notify(writer)) = event else { continue };
                let phone = phones.number(writer.device_address());
                phones.channels.entry(phone).or_default().ranging = Some(writer);
            }
            written = arrived.recv(), if ranging => {
                let Some((address, value)) = written else { continue };
                said(phones.number(address), FromBridge::BleRanging(value));
            }
            phone = leaving.recv() => {
                let Some(phone) = phone else { continue };
                let closed = phones
                    .channels
                    .get(&phone)
                    .and_then(|own| own.challenge.as_ref())
                    .is_none_or(|writer| writer.is_closed().unwrap_or(true));
                if closed {
                    phones.forget(phone);
                    said(phone, FromBridge::BleDisconnected);
                } else {
                    tokio::spawn(watch(phone, left.clone()));
                }
            }
        }
    }
}

/// Notifies one phone on one of its channels. Returns the failure's code, if it failed.
async fn notify(writer: Option<&mut CharacteristicWriter>, bytes: &[u8]) -> Option<u8> {
    match writer {
        None => Some(NO_PHONE),
        Some(writer) => writer.write_all(bytes).await.err().map(|_| REFUSED),
    }
}

/// Asks, a little later, whether a phone is still there.
async fn watch(phone: Phone, left: async_mpsc::UnboundedSender<Phone>) {
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let _ = left.send(phone);
}
