# The wireless lab

A test rig for the two ways a phone can identify itself to a door reader: over Bluetooth Low Energy from a few metres,
and over NFC from a few centimetres. It exists to try those exchanges on real phones, and to see what the radios report
while they happen. Its protocol is the rig's own and is not meant for a product.

There are three parts.

- **The app's lab screen**, on Android and iOS: switches that start each exchange, and readouts of what the radios and
  the motion sensors report. Its decisions are made in the Rust core (`crates/core/src/lab.rs`).
- **The harness** (`crates/lab-harness`), a terminal program on the development machine. It plays the reader: it sends
  challenges and judges the answers.
- **The radio bridge** (`flipper/lab_bridge`), an app for a Flipper Zero. It has the radios the development machine
  lacks, and does what the harness tells it over USB.

## What is exchanged

A reader sends a random 16-byte challenge. The phone answers with its credential's 8-byte identifier and the first 16
bytes of an HMAC-SHA-256 over the challenge and the identifier. The reader answers with one byte: granted, unknown
credential, wrong key, or malformed. `crates/lab-protocol` defines all of it and both sides use that one crate.

A credential is derived from a passphrase, so typing the same words into the phone and the harness enrols the phone.
Both start with the same default passphrase.

| Over      | The phone is                 | The three messages travel as                                   |
| --------- | ---------------------------- | -------------------------------------------------------------- |
| Bluetooth | the one scanning, the client | a notified challenge, a written response, a notified verdict   |
| NFC       | a contactless card           | command frames, after the reader selects the lab's application |

## What the lab screen can do

| Control or readout     | What it exercises                                                                    |
| ---------------------- | ------------------------------------------------------------------------------------ |
| Scan for readers       | Discovery: the reader advertises, the phone scans for its service                    |
| Signal strength, trend | Proximity: the last reading, a quick average, and whether it is rising or falling    |
| Connect: on tap        | Entry triggered from the app: connect to one reader, answer, leave                   |
| Connect: in range      | Staying connected to up to eight readers, so a touch on the reader gets an answer    |
| Connect: when near     | Presenting the phone like a card, over Bluetooth: connect once the signal is strong  |
| Motion, and its gate   | Accelerometer and gyroscope; optionally "when near" only fires while the phone moves |
| Act as a card          | NFC card emulation                                                                   |
| Distance               | Ultra-wideband ranging with a connected reader that has the radio too, in metres     |
| Passphrase, forged key | Enrolment, and the two refusals: a stranger, and the right identifier with a bad key |
| Granted, refused, log  | What happened                                                                        |

On the harness, `a` starts and stops advertising, `c` challenges the connected phone now, `t` switches between
challenging as soon as a phone is ready and waiting for a touch, `d` drops the phone, `n` starts and stops looking for a
card, `u` switches challenging a phone when it comes within a metre, and `p` enrols another passphrase. The bridge's OK
button is the touch on the reader.

## Measuring distance

Signal strength says roughly how near a phone is. Ultra-wideband measures it: the two radios time a pulse's flight, to
within some ten centimetres. The radio does nothing else, so the two sides agree on a session over Bluetooth first, on
one more characteristic of the lab's service. A reader has that characteristic only when it has the radio.

1. The phone connects as before. If the reader has the ranging characteristic and the phone has the radio, the phone
   says what kind of ranging it does.
2. An Android phone sends the two-byte address it will answer on. The reader picks a session identifier and a key,
   starts its own radio, and sends them back. The phone joins.
3. Both sides now have the distance. The phone shows it. The reader can act on its own measurement: with `u` on, it
   challenges the phone when the phone comes within a metre, and again only after the phone has stepped back.

The reader decides on what its own radio measured, not on what the phone reports, because the phone is the side being
judged.

The session is a plain one: one phone, two-way ranging, channel 9, a key sent in the clear over the Bluetooth link. It
shows what the radios measure. It does not resist a relay, and a product would provision the key through a secure
channel instead.

**An iPhone** ranges only with a radio whose firmware implements Apple's accessory protocol. That firmware produces a
block of bytes for the phone and takes one back, and the lab's messages carry both. The phone's side of that is written;
no reader here speaks it, so the harness tells an iPhone it cannot range.

**The reader's radio** is a development board on its own USB cable, running firmware for the standard command interface
(UCI), which the harness speaks itself. It works together with `just lab bluez`, since the Flipper's Bluetooth service
has no ranging characteristic.

## Running it

```sh
# The harness with no hardware: phones inside the program answer it, and one walks up and away.
just lab simulate

# Build the bridge app with the pinned SDK, then install and start it on the Flipper plugged in over USB.
just lab bridge-install

# The harness against that Flipper. Close any other program holding its serial port first.
just lab harness

# The harness with this Linux machine's own Bluetooth adapter as the reader: several phones, no NFC.
just lab bluez

# The same, with an ultra-wideband board on that serial port measuring the distance to a phone.
just lab ranging /dev/ttyACM0
```

Then open the app on a phone, open its Lab tab, and switch on scanning or the card.

With its own adapter the harness lists every connected phone and challenges each on its own, which is what the phone's
"in range" mode needs from the reader's side. `bluetoothd` must be running and the user allowed to use it; on most
desktops both are already so. A phone counts as connected once it asks for verdicts and as ready once it asks for
challenges.

## What has and has not been tried

The protocol, the phone's state machine and the harness's are tested, and the harness runs against its simulated phone.
Both apps compile with the lab in them. **No radio code has been run**: not the phones' Bluetooth, NFC and
ultra-wideband, not the bridge app, not the USB link between the harness and the bridge, not the harness on a real
Bluetooth adapter, not the harness against an ultra-wideband board. Expect to find faults there.

The ranging session's parameters, and the byte order of its addresses and key, follow a published example of a
development board ranging with an Android phone. They are the first thing to check when a phone and a board do not hear
each other.

## Limits that are not ours to lift

- **iOS card emulation** needs an entitlement Apple grants on application, to organisations established in the European
  Economic Area, and works only on a phone that is in the EEA with an account from there. The code is in
  `ios/Sources/Lab/Card.swift`; `ios.card_emulation` in `app.toml` signs the entitlement in. Without it the screen says
  NFC is not available, and a free personal team cannot sign with it at all.
- **An iPhone ranges only with Apple's protocol on the other side.** The chip makers ship it as a compiled library
  inside firmware that runs the Bluetooth link itself, so a board driven from this machine cannot offer it.
- **Android ranging needs Android 12 and a phone with the radio**, and one phone ranges with the board at a time.
- **iOS hides a reader's address**, so the lab screen names a reader by an identifier that differs from phone to phone.
- **The bridge app is pinned on x86_64 Linux only.** There the flake fetches the firmware's SDK and its cross-compiler
  by hash and builds the app in the sandbox. On a Mac, or on ARM Linux, the firmware's build tool downloads its own,
  whatever is newest, because the flake names no compiler for those.
- **One phone at a time** connects to the Flipper over Bluetooth. For several at once, use this machine's own adapter
  instead: `just lab bluez`. It is Linux only, because it drives BlueZ, and it has no NFC.
