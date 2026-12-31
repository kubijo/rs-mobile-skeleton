# The wireless lab

A rig for trying, on real phones, how a phone can identify itself to a door reader: over Bluetooth Low Energy, over NFC,
and by its distance over ultra-wideband. Its protocol is its own and is not meant for a product.

- **The app's lab screen** starts each exchange and shows what the radios and motion sensors report. Its decisions are
  made in `crates/core/src/lab.rs`.
- **The harness** (`crates/lab-harness`) plays the reader on the development machine. It sends challenges and judges the
  answers, on a screen or, with `--plain`, in lines of text for a script.
- **A radio bridge** has the radios and does what the harness tells it. The harness takes one, or adds the Flipper's NFC
  to another:

| Bridge                                              | Bluetooth      | NFC reader | Distance |
| --------------------------------------------------- | -------------- | ---------- | -------- |
| Flipper Zero app, `firmware/flipper/lab_bridge`     | one phone      | yes        | no       |
| A Linux machine's own adapter                       | several phones | no         | no       |
| Arduino Stella sketch, `firmware/stella/lab_bridge` | one phone      | no         | yes      |

`just lab` lists the ways to run it. Then open the app's Lab tab and switch on scanning or the card. The bridge's button
stands for a touch on the reader.

Each reader advertises a tag: four hexadecimal digits that come from its own device, the Flipper's identifier or the
Linux adapter's address. It is manufacturer data under 0xFFFF, the company identifier kept for testing, because beside
the lab's service the Flipper's radio leaves room for a name of five letters at most. The app shows the tag after the
name and knows a reader by it, so one that comes back at another address stays one entry. A reader the app has not heard
for ten seconds, and is not connected to, leaves the list. So a reader has to advertise several times a second: once a
scan has run for five minutes, an Android tablet listened only a tenth of the time. The Flipper's firmware slows down to
every 1 to 2.5 s after a minute, which was too rare for that tablet and an iPad, so the bridge starts over before then.

Each line of the harness's log carries the seconds since it started, and each verdict says how long its round took after
the challenge and, on a new connection, after connecting. The harness looks every 50 ms, so the times are no finer. Each
run keeps the whole log in a new file under `.tmp/lab/`, which the log's title names.

## What it is for

The entry it should inform: the phone's owner walks up to a reader and touches it, and the door opens. What the owner
does with the phone depends on the reader's radios:

- **Bluetooth alone:** they unlock the phone and confirm on it. Signal strength limits the reach, so that only a reader
  close by is offered. It is not a security gate: two attackers can pass the messages between a distant phone and the
  reader, and a strong signal proves nothing. The confirmation guards the door.
- **Bluetooth and ultra-wideband:** the phone stays in a pocket, locked, with the app running. The reader measures the
  distance itself and opens only to a phone at the door. A setting can still ask for the phone to be unlocked.

Each way has to work on both Android and the iPhone, or it is dropped. The questions, in the order to try them:

1. Does an exchange over Bluetooth work between a real phone and a reader?
2. How well does signal strength tell a phone at the door from one further away?
3. Do both kinds of phone keep the connection and the ranging going from a pocket, while locked?
4. How does a reader pick the right phone out of several?
5. How long does the [planned handshake](#the-planned-handshake) take over Bluetooth?
6. How much better does ultra-wideband do on questions 2 and 4?

## What is exchanged

The reader sends a random 16-byte challenge. The phone answers with its credential's 8-byte identifier and the first 16
bytes of an HMAC-SHA-256 over both. The reader answers with one byte: granted, unknown credential, wrong key, or
malformed. Both sides use `crates/lab-protocol`.

A credential is derived from a passphrase, so typing the same words into the phone and the harness enrols the phone.
Both start with the same one.

| Over      | The phone is       | The three messages travel as                                   |
| --------- | ------------------ | -------------------------------------------------------------- |
| Bluetooth | the client         | a notified challenge, a written response, a notified verdict   |
| NFC       | a contactless card | command frames, after the reader selects the lab's application |

An Android phone that is done switches off its notifications of challenges, and the Flipper or the Stella then closes
the connection. Android itself may keep it open for seconds after the app has hung up, which would shut everyone else
out: both serve one phone at a time. The Stella's library lets nobody in for another 1.5 s after a phone has left.

## The planned handshake

The exchange above only stands in for this one, which is not written yet. It follows
[Aliro 1.0](https://csa-iot.org/all-solutions/aliro/), a standard for opening doors with a phone, built much like the
one for car keys. Its keys are on the P-256 curve, which the secure hardware of both kinds of phone supports.

1. The reader and the phone each make a key for this one opening. The reader signs with its lasting key, which the phone
   learnt at enrolment, so the phone knows the reader before it says anything about itself.
2. Both derive an encrypted channel from the two keys. Through it the phone sends the name of its own lasting key and a
   signature. The phone's secure hardware made that key and never gives it out.
3. If both have ultra-wideband, they set up the ranging session inside the same channel. The measuring is left to the
   phone's system and the reader's module, and none of it is written here. The channel only makes sure that the phone
   being measured is the one that signed.

This is a proof of concept, so the core keeps the algorithms replaceable.

Aliro ranges the way car keys do, and none of the pages below offers that to an ordinary app. So the third step differs
from the standard, and each kind of phone keeps the session it has [today](#measuring-distance).

What the two systems allow, by their documentation. **None of it has been tried here.**

| Needed                               | Android                       | iPhone                                   |
| ------------------------------------ | ----------------------------- | ---------------------------------------- |
| A signing key in secure hardware     | Yes                           | Yes                                      |
| A key that works only while unlocked | Yes, reliably from Android 15 | Yes                                      |
| A key that works while locked        | Yes                           | Yes, once unlocked after a restart       |
| Ranging with the app out of sight    | On phones that support it     | With a paired reader, or a Live Activity |
| Ranging while locked                 | Not stated                    | Not stated                               |
| A secret of our own for the ranging  | Yes, from Android 14          | No way given: iOS makes the session      |

An iPhone hands the app a block of settings for the reader, and the app would send it through the encrypted channel.
What in that block protects the ranging is a question for the maker of the reader's ultra-wideband module.

The sources are Android's pages on [keys](https://developer.android.com/privacy-and-security/keystore) and
[ultra-wideband](https://developer.android.com/develop/connectivity/uwb), and Apple's on the
[Secure Enclave](https://developer.apple.com/documentation/security/protecting-keys-with-the-secure-enclave) and
[Nearby Interaction](https://developer.apple.com/documentation/nearbyinteraction).

## What the lab screen can do

| Control or readout     | What it exercises                                                     |
| ---------------------- | --------------------------------------------------------------------- |
| Scan for readers       | Discovery                                                             |
| Signal strength, trend | Proximity: the last reading, a quick average, and where it is heading |
| Connect: on tap        | Entry from the app: connect to one reader, answer, leave              |
| Connect: in range      | Entry by touching the reader: stay connected to up to eight           |
| Connect: when near     | Entry by holding the phone close: connect once the signal is strong   |
| Motion, and its gate   | Optionally, "when near" only fires while the phone moves              |
| Act as a card          | NFC card emulation                                                    |
| Distance               | Ultra-wideband ranging with a connected reader                        |
| Passphrase, forged key | Enrolment, and both refusals: a stranger, and a bad key               |

## Measuring distance

Ultra-wideband times a pulse's flight between two radios, to within some ten centimetres. The radio does nothing else,
so the two sides first agree on a session over Bluetooth. Apple published that exchange for accessories, and the chip
makers extended it to Android. The Stella's library implements it, and the phone's side is in
`crates/lab-protocol/src/ranging.rs`.

1. The phone connects and says which kind it is, if both sides have the radio.
2. The board answers with its configuration. iOS replies with a block of its own. Android takes the board's address from
   it, picks a session identifier, and sends that with its own address.
3. Both sides measure. The harness can challenge a phone that comes within a metre. It goes by the board's measurement,
   because the phone is the side being judged.

On Android the session's key is the same for everyone, so it does not resist a relay. The
[planned handshake](#the-planned-handshake) would give each session a secret one. The Stella's library has a setting for
that, which nothing here has tried.

## Recording a walk

With the Stella, the harness can write every reading to a new file as it comes in. It never overwrites one.

```bash
just lab::run-stella PORT --record .tmp/signal/hallway.csv
```

| Measure       | What it is                                                 | How often           |
| ------------- | ---------------------------------------------------------- | ------------------- |
| `reader_dbm`  | How strongly the board hears the phone                     | Five times a second |
| `phone_dbm`   | How strongly the phone hears the board, as it tells it     | Once a second       |
| `distance_cm` | The ultra-wideband distance, to compare the strengths with | As the radios range |

Each row also has the seconds since the start, the phone, and the place. Press `l`, or enter `place WORDS` with
`--plain`, to say where the phone is, such as "3 m, back pocket". The words go with every reading from then on.

Only a connected phone is measured, so choose "in range" on the lab screen. The harness looks for readings every 50 ms,
and the times are no finer than that. `just lab::run-simulated --record PATH` tries all this without hardware.

## What has been tried

The protocol, the phone's state machine, the harness and its driver for the Stella are tested without radios, alone and
against each other. With radios, one phone and two tablets have been tried. The phone, a Pixel 9 Pro XL on Android 17:

- **Bluetooth, through the Flipper:** the real key was granted and a forged one refused. A round took 1.4 seconds, from
  starting to connect to hanging up.
- **Bluetooth, through a laptop's Intel AX210:** the same answers, but slower. The phone changes the connection's timing
  twice in a round, and the link mostly went silent for four seconds each time. The Flipper showed no such pause.
- **NFC, through the Flipper:** the same answers, each in under 0.3 seconds. Android shows a reader to Google Wallet
  first, which held the tap until it had a fingerprint. So the app asks for its own card to come first, which Android
  grants only while the app is on screen.
- **Both at once, Bluetooth through an Intel AX210 and NFC through the Flipper:** a tap was granted in 0.2 seconds while
  the phone stayed connected over Bluetooth.

The tablets have neither NFC nor ultra-wideband, and were tried with the real key only, over the Flipper's Bluetooth:

- **A Galaxy Tab S9 FE with Android 17** was granted 1 second after connecting, and had left 0.2 seconds later.
- **An iPad Air (3rd generation) with iPadOS 26.7.5** was granted 1.5 to 1.7 seconds after connecting, and had left 0.2
  seconds later. It also finds and connects to the reader again after its Bluetooth was off.
- **One straight after the other:** the iPad connected 0.8 seconds after the Android tablet had left.

The Android tablet was also left scanning for a Linux reader. Once Android had cut the scan back, it went at most four
seconds without hearing the reader, measured over two minutes.

**No iPhone, no Stella and no ultra-wideband has been tried.** Where to look first:

- **A phone and the Stella do not range.** Nothing has checked the session's parameters, the byte order of the two
  addresses, or the unit of the library's distances, taken to be centimetres.
- **The phone's own readings stop in a pocket.** Nothing asks either system to keep the app running with the screen off.
  The board's readings go on for as long as the connection does, so the recording shows which of the two ended.
- **The Stella is silent.** Its port sends nothing until the other end raises the "terminal ready" line, which the
  harness does. Lines the harness shows after `board:` are the library's own log.

## Limits that are not ours to lift

- **iOS card emulation** needs an entitlement Apple grants to organisations in the European Economic Area, and a phone
  and an account from there. `ios.card_emulation` in `app.toml` signs it in, which a free personal team cannot do.
- **An iPhone ranges only with Apple's protocol**, which the chip makers ship as a compiled library. So the board's
  library runs the ranging, and the harness only hears the distance.
- **Android ranging** needs Android 12 and a phone with the radio.
- **The Stella ranges with one phone.** Its library could take several, but the frames to the harness name no phone.
- **iOS hides a reader's address**, so the identifier it gives a reader differs from phone to phone, and changes with
  the reader's address. The tag is what stays.
- **Both bridges are pinned on x86_64 Linux only.** Elsewhere the Flipper's build tool downloads the newest SDK and
  compiler, and the Stella's sketch cannot be built.
