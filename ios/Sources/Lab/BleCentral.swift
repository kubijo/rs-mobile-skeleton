import CoreBluetooth
import Foundation

/// The phone's Bluetooth side: it scans for readers and connects to them, as the core asks.
///
/// Core Bluetooth is given the main queue, so every report reaches `report` on the main actor.
/// A reader is known by the identifier iOS gives its peripheral; iOS does not reveal addresses.
@MainActor
final class BleCentral: NSObject {
    private let report: (RadioReport) -> Void
    private let service: CBUUID
    private let challenge: CBUUID
    private let response: CBUUID
    private let verdict: CBUUID
    private let ranging: CBUUID

    private var manager: CBCentralManager?
    private var peripherals: [String: CBPeripheral] = [:]
    private var ready: Set<String> = []
    private var rssiTimer: Timer?

    init(identifiers: LabService, report: @escaping (RadioReport) -> Void) {
        self.report = report
        service = CBUUID(string: identifiers.service)
        challenge = CBUUID(string: identifiers.challenge)
        response = CBUUID(string: identifiers.response)
        verdict = CBUUID(string: identifiers.verdict)
        ranging = CBUUID(string: identifiers.ranging)
    }

    /// Creates the manager, which is also what makes iOS ask the person for permission.
    func start() {
        guard manager == nil else { return }
        manager = CBCentralManager(delegate: self, queue: .main)
    }

    func startScan() {
        // Duplicates are wanted: each one carries a fresh signal strength.
        manager?.scanForPeripherals(
            withServices: [service],
            options: [CBCentralManagerScanOptionAllowDuplicatesKey: true]
        )
    }

    func stopScan() {
        manager?.stopScan()
    }

    func connect(reader: String) {
        guard let peripheral = peripherals[reader] else { return }
        peripheral.delegate = self
        manager?.connect(peripheral)
        if rssiTimer == nil {
            rssiTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.readSignal() }
            }
        }
    }

    func disconnect(reader: String) {
        guard let peripheral = peripherals[reader] else { return }
        manager?.cancelPeripheralConnection(peripheral)
    }

    func write(reader: String, bytes: Data) {
        guard
            let peripheral = peripherals[reader],
            let target = characteristic(response, of: peripheral)
        else { return }
        peripheral.writeValue(bytes, for: target, type: .withResponse)
    }

    func writeRanging(reader: String, bytes: Data) {
        guard
            let peripheral = peripherals[reader],
            let target = characteristic(ranging, of: peripheral)
        else { return }
        peripheral.writeValue(bytes, for: target, type: .withResponse)
    }

    private func readSignal() {
        for reader in ready {
            peripherals[reader]?.readRSSI()
        }
    }

    private func characteristic(_ uuid: CBUUID, of peripheral: CBPeripheral) -> CBCharacteristic? {
        peripheral.services?
            .first { $0.uuid == service }?
            .characteristics?
            .first { $0.uuid == uuid }
    }

    private func fail(_ peripheral: CBPeripheral, _ reason: String) {
        report(.connectFailed(reader: peripheral.identifier.uuidString, reason: reason))
        manager?.cancelPeripheralConnection(peripheral)
    }
}

extension BleCentral: CBCentralManagerDelegate {
    nonisolated func centralManagerDidUpdateState(_ central: CBCentralManager) {
        let radio: RadioState =
            switch central.state {
            case .poweredOn: .on
            case .poweredOff: .off
            case .unauthorized: .unauthorized
            case .unsupported: .unsupported
            default: .unknown
            }
        MainActor.assumeIsolated { report(.bluetoothChanged(radio: radio)) }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any],
        rssi signal: NSNumber
    ) {
        let name = advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        let reader = peripheral.identifier.uuidString
        let strength = signal.int16Value
        MainActor.assumeIsolated {
            peripherals[reader] = peripheral
            report(.readerSeen(reader: reader, name: name, rssi: strength))
        }
    }

    nonisolated func centralManager(_: CBCentralManager, didConnect peripheral: CBPeripheral) {
        MainActor.assumeIsolated { peripheral.discoverServices([service]) }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didFailToConnect peripheral: CBPeripheral,
        error: Error?
    ) {
        let reason = error?.localizedDescription ?? "no reason given"
        let reader = peripheral.identifier.uuidString
        MainActor.assumeIsolated { report(.connectFailed(reader: reader, reason: reason)) }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didDisconnectPeripheral peripheral: CBPeripheral,
        error _: Error?
    ) {
        let reader = peripheral.identifier.uuidString
        MainActor.assumeIsolated {
            ready.remove(reader)
            report(.readerDropped(reader: reader))
        }
    }
}

extension BleCentral: CBPeripheralDelegate {
    nonisolated func peripheral(_ peripheral: CBPeripheral, didDiscoverServices _: Error?) {
        MainActor.assumeIsolated {
            guard let found = peripheral.services?.first(where: { $0.uuid == service }) else {
                fail(peripheral, "the reader does not offer the lab's service")
                return
            }
            peripheral.discoverCharacteristics([challenge, response, verdict, ranging], for: found)
        }
    }

    nonisolated func peripheral(
        _ peripheral: CBPeripheral,
        didDiscoverCharacteristicsFor _: CBService,
        error _: Error?
    ) {
        MainActor.assumeIsolated {
            // Verdicts first: a reader may challenge the moment it is asked for challenges.
            guard let target = characteristic(verdict, of: peripheral) else {
                fail(peripheral, "the reader has no verdict characteristic")
                return
            }
            peripheral.setNotifyValue(true, for: target)
        }
    }

    nonisolated func peripheral(
        _ peripheral: CBPeripheral,
        didUpdateNotificationStateFor characteristic: CBCharacteristic,
        error: Error?
    ) {
        let subscribed = characteristic.uuid
        let failure = error?.localizedDescription
        MainActor.assumeIsolated {
            if subscribed == ranging {
                // Ranging is an extra: a reader that refuses it is still a reader.
                if failure == nil {
                    report(.rangingAvailable(reader: peripheral.identifier.uuidString))
                }
            } else if let failure {
                fail(peripheral, "notifications refused: \(failure)")
            } else if subscribed == verdict {
                guard let target = self.characteristic(challenge, of: peripheral) else {
                    fail(peripheral, "the reader has no challenge characteristic")
                    return
                }
                peripheral.setNotifyValue(true, for: target)
            } else {
                let reader = peripheral.identifier.uuidString
                ready.insert(reader)
                report(.readerConnected(reader: reader))
                // Most readers have no such radio, and so no such characteristic.
                if let extra = self.characteristic(ranging, of: peripheral) {
                    peripheral.setNotifyValue(true, for: extra)
                }
            }
        }
    }

    nonisolated func peripheral(
        _ peripheral: CBPeripheral,
        didUpdateValueFor characteristic: CBCharacteristic,
        error _: Error?
    ) {
        let reader = peripheral.identifier.uuidString
        let changed = characteristic.uuid
        let bytes = characteristic.value ?? Data()
        MainActor.assumeIsolated {
            if changed == challenge {
                report(.challengeReceived(reader: reader, bytes: bytes))
            } else if changed == verdict {
                report(.verdictReceived(reader: reader, bytes: bytes))
            } else if changed == ranging {
                report(.rangingReceived(reader: reader, bytes: bytes))
            }
        }
    }

    nonisolated func peripheral(_ peripheral: CBPeripheral, didReadRSSI signal: NSNumber, error: Error?) {
        guard error == nil else { return }
        let reader = peripheral.identifier.uuidString
        let strength = signal.int16Value
        MainActor.assumeIsolated { report(.rssiRead(reader: reader, rssi: strength)) }
    }
}
