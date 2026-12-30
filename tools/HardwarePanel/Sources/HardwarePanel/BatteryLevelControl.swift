import SwiftUI

struct BatteryLevelControl: View {
    let level: Int
    let apply: (Int) -> Void
    @State private var draft: Double?

    var body: some View {
        let selected = Int(draft ?? Double(level))
        HStack {
            Slider(value: Binding(
                get: { draft ?? Double(level) },
                set: { draft = $0 }
            ), in: 0...100, step: 1) {
                Text("Battery level")
            }
            .accessibilityLabel("Battery level")
            .accessibilityValue("\(selected)%")
            Text("\(selected)%")
                .monospacedDigit()
                .frame(minWidth: 38, alignment: .trailing)
            Button("Apply") {
                draft = nil
                apply(selected)
            }
            .accessibilityLabel("Apply battery level")
            .disabled(selected == level)
        }
    }
}
