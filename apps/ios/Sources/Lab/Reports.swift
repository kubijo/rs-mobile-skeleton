import Foundation

/// The number crosses to the shared view,
/// so the order must stay that of the core's `Radio`.
enum RadioState: Int32 {
    case unknown
    case unsupported
    case unauthorized
    case off
    case on // swiftlint:disable:this identifier_name
}

enum RadioReport {
    case bluetoothChanged(radio: RadioState)
    case readerSeen(reader: ReaderId, name: String?, manufacturer: Data?, rssi: SignalStrength)
    case readerConnected(reader: ReaderId)
    case connectFailed(reader: ReaderId, reason: String)
    case readerDropped(reader: ReaderId)
    case rssiRead(reader: ReaderId, rssi: SignalStrength)
    case challengeReceived(reader: ReaderId, bytes: Data)
    case verdictReceived(reader: ReaderId, bytes: Data)
    case rangingAvailable(reader: ReaderId)
    case rangingReceived(reader: ReaderId, bytes: Data)
}

/// The identifiers of the lab's Bluetooth services.
struct LabService {
    let service: String
    let challenge: String
    let response: String
    let verdict: String
    /// A reader may not have this characteristic.
    let signal: String
    /// A reader may not have this service.
    let rangingService: String
    /// Written by the phone.
    let rangingWrite: String
    /// Notified by the reader.
    let rangingNotify: String
}
