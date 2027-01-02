import SwiftUI
import WidgetKit

/// Shows what the app last saved for its timer, word for word.
@main
struct SavedTextWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "saved-text", provider: SavedTextProvider()) { entry in
            Text(entry.text)
                .font(.system(.caption2, design: .monospaced))
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("Saved text")
        .description("What the app last saved for its timer, word for word.")
        .supportedFamilies([.systemSmall])
    }
}

private struct SavedText: TimelineEntry {
    let date = Date.now
    let text: String

    /// What the app has saved, or why there is nothing to show.
    static func load() -> SavedText {
        guard
            let group = Bundle.main.object(forInfoDictionaryKey: "AppGroup") as? String,
            let directory = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
        else {
            return SavedText(text: "This build was signed without the App Group.")
        }
        let text = try? String(contentsOf: directory.appending(path: "timer.json"), encoding: .utf8)
        return SavedText(text: text ?? "The app has saved nothing yet.")
    }
}

private struct SavedTextProvider: TimelineProvider {
    func placeholder(in _: Context) -> SavedText {
        SavedText(text: "{ }")
    }

    func getSnapshot(in _: Context, completion: @escaping (SavedText) -> Void) {
        completion(.load())
    }

    func getTimeline(in _: Context, completion: @escaping (Timeline<SavedText>) -> Void) {
        completion(Timeline(entries: [.load()], policy: .never))
    }
}
