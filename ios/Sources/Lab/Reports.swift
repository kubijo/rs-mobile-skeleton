import Foundation

/// What a radio can do, in the order the core lists its own `Radio`: unknown, unsupported,
/// unauthorized, off, on. The number is what crosses to the shared view.
enum RadioState: Int32 {
    case unknown
    case unsupported
    case unauthorized
    case off
    case on // swiftlint:disable:this identifier_name
}

/// What the Bluetooth side reports, before `Radios` hands it to the shared view.
enum RadioReport {
    case bluetoothChanged(radio: RadioState)
    case readerSeen(reader: String, name: String?, rssi: Int16)
    case readerConnected(reader: String)
    case connectFailed(reader: String, reason: String)
    case readerDropped(reader: String)
    case rssiRead(reader: String, rssi: Int16)
    case challengeReceived(reader: String, bytes: Data)
    case verdictReceived(reader: String, bytes: Data)
    case rangingAvailable(reader: String)
    case rangingReceived(reader: String, bytes: Data)
}

/// The lab's Bluetooth service and its characteristics, by identifier.
struct LabService {
    let service: String
    let challenge: String
    let response: String
    let verdict: String
    let ranging: String
}
