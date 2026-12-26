import SwiftUI

/// The bar that switches between the app's screens.
///
/// It is built from SwiftUI's own stacks, images and text, and takes everything about its looks
/// from the core: which tabs, in what order, and one set of measurements and colours. The
/// Android shell builds the same bar from Compose's, out of the same values, which is why the
/// two match.
struct TabBar: View {
    let tabs: [TabItem]
    let style: BarStyle
    let select: (Screen) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(tabs, id: \.screen) { tab in
                let tint = Color(argb: tab.selected ? style.selected : style.unselected)
                Button {
                    select(tab.screen)
                } label: {
                    VStack(spacing: 0) {
                        Rectangle()
                            .fill(tab.selected ? tint : .clear)
                            .frame(height: CGFloat(style.indicatorHeight))
                            .padding(.horizontal, CGFloat(style.indicatorInset))
                        Spacer(minLength: 0)
                        // The glyph Nix rendered from `assets/tabs`, found by the core's name for it.
                        Image("tab_\(tab.icon)")
                            .resizable()
                            .frame(width: CGFloat(style.iconSize), height: CGFloat(style.iconSize))
                            // The title beside it already says what the tab is.
                            .accessibilityHidden(true)
                        Text(tab.title)
                            .font(.system(size: CGFloat(style.labelSize)))
                            .padding(.top, CGFloat(style.gap))
                        Spacer(minLength: 0)
                    }
                    .foregroundStyle(tint)
                    .frame(maxWidth: .infinity)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(tab.selected ? .isSelected : [])
            }
        }
        .frame(height: CGFloat(style.height))
        // The colour runs under the home indicator; the tabs stop above it.
        .background(Color(argb: style.background).ignoresSafeArea(edges: .bottom))
    }
}

private extension Color {
    /// The core's `0xAARRGGBB`.
    init(argb: UInt32) {
        self.init(
            .sRGB,
            red: Double((argb >> 16) & 0xFF) / 255,
            green: Double((argb >> 8) & 0xFF) / 255,
            blue: Double(argb & 0xFF) / 255,
            opacity: Double((argb >> 24) & 0xFF) / 255
        )
    }
}
