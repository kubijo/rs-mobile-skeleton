import CoreBluetooth
import Foundation

/// Core Bluetooth is given the main queue,
/// which is what lets its callbacks assume the main actor.
@MainActor
final class BleCentral: NSObject {
    private let report: (RadioReport) -> Void
    private let service: CBUUID
    private let challenge: CBUUID
    private let response: CBUUID
    private let verdict: CBUUID
    private let signal: CBUUID
    private let rangingService: CBUUID?
    private let rangingWrite: CBUUID?
    private let rangingNotify: CBUUID?

    private var manager: CBCentralManager?
    private var peripherals: [ReaderId: CBPeripheral] = [:]
    private var ready: Set<ReaderId> = []
    /// Ends each attempt that has not connected yet, as iOS never does.
    private var limits: [ReaderId: Task<Void, Never>] = [:]
    /// Why a connection was given up, until iOS has closed it.
    private var failures: [ReaderId: String] = [:]
    private var rssiTimer: Timer?

    init(identifiers: LabService, report: @escaping (RadioReport) -> Void) {
        self.report = report
        service = CBUUID(string: identifiers.service)
        challenge = CBUUID(string: identifiers.challenge)
        response = CBUUID(string: identifiers.response)
        verdict = CBUUID(string: identifiers.verdict)
        signal = CBUUID(string: identifiers.signal)
        // An empty identifier would make `CBUUID` trap.
        let optional = { (text: String) in UUID(uuidString: text).map { CBUUID(nsuuid: $0) } }
        rangingService = optional(identifiers.rangingService)
        rangingWrite = optional(identifiers.rangingWrite)
        rangingNotify = optional(identifiers.rangingNotify)
    }

    /// Creating the manager makes iOS ask for permission.
    func start() {
        guard manager == nil else { return }
        manager = CBCentralManager(delegate: self, queue: .main)
    }

    func startScan() {
        // Each duplicate carries a fresh signal strength.
        manager?.scanForPeripherals(
            withServices: [service],
            options: [CBCentralManagerScanOptionAllowDuplicatesKey: true]
        )
    }

    func stopScan() {
        manager?.stopScan()
    }

    func connect(reader: ReaderId, within limit: Duration) {
        guard let peripheral = peripherals[reader] else { return }
        peripheral.delegate = self
        manager?.connect(peripheral)
        limits[reader]?.cancel()
        limits[reader] = Task { [weak self] in
            try? await Task.sleep(for: limit)
            if !Task.isCancelled { self?.giveUp(on: reader) }
        }
        if rssiTimer == nil {
            rssiTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.readSignal() }
            }
        }
    }

    func disconnect(reader: ReaderId) {
        guard let peripheral = peripherals[reader] else { return }
        limits.removeValue(forKey: reader)?.cancel()
        manager?.cancelPeripheralConnection(peripheral)
    }

    private func giveUp(on reader: ReaderId) {
        disconnect(reader: reader)
        report(.connectFailed(reader: reader, reason: "no answer"))
    }

    func write(reader: ReaderId, bytes: Data) {
        write(bytes, to: response, of: reader)
    }

    func writeSignal(reader: ReaderId, bytes: Data) {
        write(bytes, to: signal, of: reader)
    }

    func writeRanging(reader: ReaderId, bytes: Data) {
        guard let rangingWrite else { return }
        write(bytes, to: rangingWrite, of: reader)
    }

    /// Does nothing with a reader that has no such characteristic.
    private func write(_ bytes: Data, to uuid: CBUUID, of reader: ReaderId) {
        guard
            let peripheral = peripherals[reader],
            let target = characteristic(uuid, of: peripheral)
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
            .lazy
            .compactMap { $0.characteristics?.first { $0.uuid == uuid } }
            .first
    }

    /// The lab's service and the ranging service are discovered separately,
    /// so this is tried when either is done.
    private func askToRange(_ peripheral: CBPeripheral) {
        guard
            ready.contains(peripheral.reader),
            let rangingNotify,
            let target = characteristic(rangingNotify, of: peripheral),
            !target.isNotifying
        else { return }
        peripheral.setNotifyValue(true, for: target)
    }

    /// Reported once the connection is closed,
    /// because closing it would also cancel a new attempt to the same reader.
    private func fail(_ peripheral: CBPeripheral, _ reason: String) {
        failures[peripheral.reader] = reason
        manager?.cancelPeripheralConnection(peripheral)
    }

    /// The core forgets every reader when Bluetooth goes.
    /// Anything kept here would be taken for part of the next connection.
    private func forgetConnections() {
        for limit in limits.values {
            limit.cancel()
        }
        limits.removeAll()
        ready.removeAll()
        failures.removeAll()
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
        MainActor.assumeIsolated {
            if radio != .on { forgetConnections() }
            report(.bluetoothChanged(radio: radio))
        }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any],
        rssi signal: NSNumber
    ) {
        let name = advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        // With its company's identifier first, from the scan response once there is one.
        let manufacturer = advertisementData[CBAdvertisementDataManufacturerDataKey] as? Data
        let reader = peripheral.reader
        let strength = SignalStrength(dbm: signal.int16Value)
        MainActor.assumeIsolated {
            peripherals[reader] = peripheral
            report(
                .readerSeen(reader: reader, name: name, manufacturer: manufacturer, rssi: strength)
            )
        }
    }

    nonisolated func centralManager(_: CBCentralManager, didConnect peripheral: CBPeripheral) {
        MainActor.assumeIsolated {
            limits.removeValue(forKey: peripheral.reader)?.cancel()
            peripheral.discoverServices([service] + [rangingService].compactMap { $0 })
        }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didFailToConnect peripheral: CBPeripheral,
        error: Error?
    ) {
        let reason = error?.localizedDescription ?? "no reason given"
        let reader = peripheral.reader
        MainActor.assumeIsolated {
            limits.removeValue(forKey: reader)?.cancel()
            report(.connectFailed(reader: reader, reason: reason))
        }
    }

    nonisolated func centralManager(
        _: CBCentralManager,
        didDisconnectPeripheral peripheral: CBPeripheral,
        error: Error?
    ) {
        let reader = peripheral.reader
        let closed = error?.localizedDescription ?? "disconnected"
        MainActor.assumeIsolated {
            // While a new attempt waits to connect,
            // this can only be about the one before it.
            guard limits[reader] == nil else { return }
            let reason = failures.removeValue(forKey: reader) ?? closed
            if ready.remove(reader) == nil {
                report(.connectFailed(reader: reader, reason: reason))
            } else {
                report(.readerDropped(reader: reader))
            }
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
            peripheral.discoverCharacteristics([challenge, response, verdict, signal], for: found)
            if let extra = peripheral.services?.first(where: { $0.uuid == rangingService }) {
                peripheral.discoverCharacteristics(
                    [rangingWrite, rangingNotify].compactMap { $0 },
                    for: extra
                )
            }
        }
    }

    nonisolated func peripheral(
        _ peripheral: CBPeripheral,
        didDiscoverCharacteristicsFor found: CBService,
        error _: Error?
    ) {
        let discovered = found.uuid
        MainActor.assumeIsolated {
            guard discovered == service else {
                askToRange(peripheral)
                return
            }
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
            if subscribed == rangingNotify {
                // A reader that refuses to range is still a reader.
                if failure == nil {
                    report(.rangingAvailable(reader: peripheral.reader))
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
                let reader = peripheral.reader
                ready.insert(reader)
                report(.readerConnected(reader: reader))
                askToRange(peripheral)
            }
        }
    }

    nonisolated func peripheral(
        _ peripheral: CBPeripheral,
        didUpdateValueFor characteristic: CBCharacteristic,
        error _: Error?
    ) {
        let reader = peripheral.reader
        let changed = characteristic.uuid
        let bytes = characteristic.value ?? Data()
        MainActor.assumeIsolated {
            if changed == challenge {
                report(.challengeReceived(reader: reader, bytes: bytes))
            } else if changed == verdict {
                report(.verdictReceived(reader: reader, bytes: bytes))
            } else if changed == rangingNotify {
                report(.rangingReceived(reader: reader, bytes: bytes))
            }
        }
    }

    nonisolated func peripheral(_ peripheral: CBPeripheral, didReadRSSI signal: NSNumber, error: Error?) {
        guard error == nil else { return }
        let reader = peripheral.reader
        let strength = SignalStrength(dbm: signal.int16Value)
        MainActor.assumeIsolated { report(.rssiRead(reader: reader, rssi: strength)) }
    }
}
