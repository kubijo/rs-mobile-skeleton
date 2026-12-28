import CoreBluetooth

// The core's own types again, for Swift:
// only plain values cross to and from the shared view.

struct ReaderId: Hashable {
    let text: String
}

struct SignalStrength {
    let dbm: Int16
}

struct Distance {
    let metres: Float
}

struct Acceleration {
    let g: Float // swiftlint:disable:this identifier_name
}

struct RotationRate {
    let radiansPerSecond: Float
}

extension CBPeripheral {
    /// iOS makes this up, because it does not reveal addresses.
    var reader: ReaderId {
        ReaderId(text: identifier.uuidString)
    }
}
