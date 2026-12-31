# To do

Things only the repository's owner can do, and at the end the small faults left for later.

## Watch CI's binary cache

- **Its size.** `.github/actions/nix/action.yml` filters out archives, sources and the Android SDK by name, but one can
  still arrive in another path's closure.
- **The Android job's emulator.** It dropped off `adb` under the previous cache, which ran a background process. If that
  returns, give that job no `cachix-name`.

## Run the iOS job after changing iOS code

It takes half an hour or more, so a pull request gets it only with the label `ios`. After a change to `apps/ios/` or to
the shared module's iOS side, add the label for one run.

## Bench-test the lab

Bluetooth and NFC work on one Android phone, and Bluetooth on an Android tablet and an iPad. The lab's notes say
[what has been tried, and where to look first](wireless-lab.md#what-has-been-tried) when something fails. What is left:

1. `just lab::run-flipper`, with the app on an iPhone: Bluetooth through the Flipper.
2. `just lab::install-stella PORT`, then `just lab::run-stella PORT`: ranging. Check the distance against a tape
   measure, since the unit the board reports in is an assumption. Then authenticate on an Android phone and see in the
   log that it leaves well under a second after the verdict.
3. The same with `--record .tmp/signal/NAME.csv`: [a recorded walk](wireless-lab.md#recording-a-walk).

## Settle what pocket entry needs

The [planned handshake](wireless-lab.md#the-planned-handshake) lets a locked phone open the door from a pocket, but only
if Android and the iPhone can both do it. Before that part is built:

1. Ask the maker of the board's ultra-wideband module what protects an iPhone's ranging session, and whether the reader
   can trust it.
2. Range with a locked Pixel and a locked iPhone in a pocket, once ranging works at all. Neither system's documentation
   says that a lock leaves the session running.
3. Wake the app with Bluetooth when a reader is near, since neither system documents a way for ultra-wideband to do it.
   Nothing here does this yet. Android offers
   [a background scan or a paired companion device](https://developer.android.com/develop/connectivity/bluetooth/ble/background),
   the iPhone a Bluetooth background mode or
   [an iBeacon](https://developer.apple.com/documentation/corelocation/determining-the-proximity-to-an-ibeacon-device).
   Try each with the app closed, with the phone locked, and after the owner has force-quit the app.
4. Decide whether the key may sign while the phone is locked. Pocket entry needs that; a tap or a confirmation does not.

If either phone fails, the owner confirms on the phone at every door.

An NFC tap can start the app by itself on Android, but Google Wallet may ask for a fingerprint first while the app is
closed. Try that too. On an iPhone it takes
[Apple's entitlement](https://developer.apple.com/support/hce-transactions-in-apps/), the European Economic Area, and
being the owner's default contactless app.

## Have the handshake reviewed before a pilot

A cryptographer should check the design before anyone's door depends on it. It follows a published standard, so ask
about what the standard does not cover:

- **Ranging.** Ours is set up through the encrypted channel, not the standard's way. Does it still stop a relay, where
  two attackers pass the messages between a distant phone and the door?
- **Confirming on the phone.** With Bluetooth alone, this is all that stops a relay. The standard's Bluetooth-only way
  is still marked provisional.
- **Enrolment.** The standard leaves it out. The phone has to get the real reader's key and the reader the real phone's,
  so it needs a trusted place or another way to check both.
- **Quantum computers.** The standard has no answer to them. Is it worth adding ML-KEM to the encrypted channel, so that
  a recording made today cannot be read later?

## Settle the licences before a product

- **Aliro.** The [specification](https://csa-iot.org/all-solutions/aliro/) is free to read. Its licence grants no patent
  rights to anyone outside the Connectivity Standards Alliance and does not allow passing the document on. Find out what
  following its handshake requires, and whether membership or certification is part of that.
- **Apple's accessory specification**, for ranging with an iPhone. Its agreement binds the person or company that
  accepts it, and covers products whose ultra-wideband module Apple has approved. Decide whose name it should be in, and
  check what it says about publishing code, since this repository is public.

## Small faults left for later

- **Connecting to a Linux reader can run out of time.** Through an Intel AX210, a Pixel once took 9.2 s to find the
  reader's services, and the app gives up on an attempt after 10 s. The wait began when Android changed the connection's
  timing. Whether the adapter, its driver or BlueZ causes it is not known.
- **A phone can hang the Flipper's bridge** by connecting in the same moment as it starts advertising again, about every
  50 s. The firmware's `furi_hal_bt_stop_advertising` may then wait until that phone leaves. The chance is a few
  milliseconds in 50 s.
