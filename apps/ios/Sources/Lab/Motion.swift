import CoreMotion
import Foundation

/// Reports how the phone is moved and turned.
@MainActor
final class Motion {
    private let manager = CMMotionManager()
    private let report: (Acceleration, RotationRate) -> Void

    init(report: @escaping (Acceleration, RotationRate) -> Void) {
        self.report = report
    }

    func start() {
        guard manager.isDeviceMotionAvailable, !manager.isDeviceMotionActive else { return }
        manager.deviceMotionUpdateInterval = 0.2
        manager.startDeviceMotionUpdates(to: .main) { [weak self] motion, _ in
            guard let motion else { return }
            let acceleration = Acceleration(g: Self.magnitude(
                motion.userAcceleration.x, motion.userAcceleration.y, motion.userAcceleration.z
            ))
            let rotation = RotationRate(radiansPerSecond: Self.magnitude(
                motion.rotationRate.x, motion.rotationRate.y, motion.rotationRate.z
            ))
            MainActor.assumeIsolated { self?.report(acceleration, rotation) }
        }
    }

    func stop() {
        manager.stopDeviceMotionUpdates()
    }

    private nonisolated static func magnitude(_ first: Double, _ second: Double, _ third: Double) -> Float {
        Float((first * first + second * second + third * third).squareRoot())
    }
}
