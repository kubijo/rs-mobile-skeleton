//! This machine's own Bluetooth adapter as the bridge, through BlueZ.
//!
//! It holds as many phones as the adapter will take, and has no NFC.
//!
//! BlueZ gives each phone that asks for notifications a channel
//! of its own, so one can be challenged and not another.
//! A phone counts as connected once it asks for verdicts,
//! and as ready once it asks for challenges: the app's own order.

#![allow(clippy::doc_markdown)]

use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Duration,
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
    ReaderTag, ble,
    bridge::{FailureCode, FromBridge, ToBridge, VERSION},
};
use tokio::{io::AsyncWriteExt, sync::mpsc as async_mpsc};

use crate::{
    link::Bridge,
    reader::{Heard, Phone, Tell},
};

const NO_NFC: FailureCode = FailureCode::new(0x10);
const NO_PHONE: FailureCode = FailureCode::new(0x11);
const REFUSED: FailureCode = FailureCode::new(0x12);

pub struct Bluez {
    adapter: String,
    instructions: async_mpsc::UnboundedSender<Tell>,
    reports: Receiver<Result<Heard, String>>,
}

impl Bluez {
    /// Serves on the machine's default adapter.
    ///
    /// # Errors
    ///
    /// When BlueZ is not running, has no adapter, or refuses the service.
    pub fn open() -> Result<Self, String> {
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
            runtime.block_on(serve(started, incoming, outgoing));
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

/// What one phone has asked to be notified of.
#[derive(Default)]
struct Channels {
    challenge: Option<CharacteristicWriter>,
    verdict: Option<CharacteristicWriter>,
}

/// BlueZ knows a phone by its address, the reader by a small number.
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
        self.next = number.next();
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
    // Phones know the reader again by its tag,
    // whatever address it comes from.
    let Address(address) = adapter.address().await?;
    adapter
        .advertise(Advertisement {
            service_uuids: [ble::SERVICE].into_iter().collect(),
            discoverable: Some(true),
            local_name: Some("Lab reader".to_owned()),
            manufacturer_data: [(
                ReaderTag::COMPANY,
                ReaderTag::folded(&address).payload().to_vec(),
            )]
            .into_iter()
            .collect(),
            // The kernel's default is every 1.28 s, too rare
            // for a phone that listens only a tenth of the time.
            min_interval: Some(Duration::from_millis(80)),
            max_interval: Some(Duration::from_millis(100)),
            ..Default::default()
        })
        .await
}

#[allow(clippy::too_many_lines)]
async fn serve(
    started: Sender<Result<String, String>>,
    mut instructions: async_mpsc::UnboundedReceiver<Tell>,
    reports: Sender<Result<Heard, String>>,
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

    let (responses, mut responded) = async_mpsc::unbounded_channel::<(Address, Vec<u8>)>();
    let response = Characteristic {
        uuid: ble::RESPONSE,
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
    let (challenge, challenge_asked) = notifying(ble::CHALLENGE);
    let (verdict, verdict_asked) = notifying(ble::VERDICT);

    let application = Application {
        services: vec![Service {
            uuid: ble::SERVICE,
            primary: true,
            characteristics: vec![challenge, response, verdict],
            ..Default::default()
        }],
        ..Default::default()
    };
    // Dropping the handle ends the service.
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
    let (left, mut leaving) = async_mpsc::unbounded_channel::<Phone>();
    pin_mut!(challenge_asked);
    pin_mut!(verdict_asked);

    loop {
        tokio::select! {
            tell = instructions.recv() => {
                let Some(Tell { phone, instruction }) = tell else { return };
                match instruction {
                    ToBridge::Hello => said(Phone::FIRST, FromBridge::Hello(VERSION)),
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
                    // Dropping the handle stops it.
                    ToBridge::BleAdvertise(false) => advertising = None,
                    ToBridge::BleChallenge(challenge) => {
                        let writer = phones.channels.get_mut(&phone).and_then(|own| own.challenge.as_mut());
                        if let Some(code) = notify(writer, challenge.as_bytes()).await {
                            said(phone, FromBridge::Failed(code));
                        }
                    }
                    ToBridge::BleVerdict(verdict) => {
                        let writer = phones.channels.get_mut(&phone).and_then(|own| own.verdict.as_mut());
                        if let Some(code) = notify(writer, &[verdict.to_byte()]).await {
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
                    ToBridge::NfcPoll(_) | ToBridge::NfcExchange(_) => {
                        said(Phone::FIRST, FromBridge::Failed(NO_NFC));
                    }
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
                // This channel closes when the phone leaves.
                // Waiting for that would borrow it, and it is needed
                // for writing, so it is polled instead.
                tokio::spawn(watch(phone, left.clone()));
                said(phone, FromBridge::BleSubscribed);
            }
            (address, value) = async { responded.recv().await.unwrap_or((Address::any(), Vec::new())) } => {
                if address != Address::any() {
                    said(phones.number(address), FromBridge::BleResponse(value));
                }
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

/// Returns what went wrong, if anything did.
async fn notify(writer: Option<&mut CharacteristicWriter>, bytes: &[u8]) -> Option<FailureCode> {
    match writer {
        None => Some(NO_PHONE),
        Some(writer) => writer.write_all(bytes).await.err().map(|_| REFUSED),
    }
}

/// Has a phone's channel looked at a little later.
async fn watch(phone: Phone, left: async_mpsc::UnboundedSender<Phone>) {
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _ = left.send(phone);
}
