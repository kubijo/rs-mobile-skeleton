import CoreMotion
import Foundation

/// How the phone is moving: acceleration without gravity, in g, and rotation, in radians a second.
@MainActor
final class Motion {
    private let manager = CMMotionManager()
    private let report: (Float, Float) -> Void

    init(report: @escaping (Float, Float) -> Void) {
        self.report = report
    }

    func start() {
        guard manager.isDeviceMotionAvailable, !manager.isDeviceMotionActive else { return }
        // A few times a second is plenty for a screen and for a decision.
        manager.deviceMotionUpdateInterval = 0.2
        manager.startDeviceMotionUpdates(to: .main) { [weak self] motion, _ in
            guard let motion else { return }
            let acceleration = Self.magnitude(
                motion.userAcceleration.x, motion.userAcceleration.y, motion.userAcceleration.z
            )
            let rotation = Self.magnitude(
                motion.rotationRate.x, motion.rotationRate.y, motion.rotationRate.z
            )
            MainActor.assumeIsolated { self?.report(Float(acceleration), Float(rotation)) }
        }
    }

    func stop() {
        manager.stopDeviceMotionUpdates()
    }

    private nonisolated static func magnitude(_ first: Double, _ second: Double, _ third: Double) -> Double {
        (first * first + second * second + third * third).squareRoot()
    }
}
