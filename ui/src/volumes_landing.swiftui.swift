import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

private struct LandingVolumeModel: Decodable, Equatable, Identifiable {
    let id: String
    let name: String
    let path: String
    let totalBytes: Int64
    let usedBytes: Int64
    let freeBytes: Int64
    let usedLabel: String
    let totalLabel: String
    let freeLabel: String
    let usedPercentLabel: String
    let usedRatio: Double
}

private struct LandingShortcutModel: Decodable, Equatable, Identifiable {
    let id: String
    let name: String
    let path: String
    let displayPath: String
    let iconKind: String
}

private struct LandingDevSummaryModel: Decodable, Equatable {
    let scanned: Bool
    let count: Int
    let totalBytes: UInt64
    let totalLabel: String
}

private struct LandingPayloadModel: Decodable, Equatable {
    let volumes: [LandingVolumeModel]
    let shortcuts: [LandingShortcutModel]
    let devSummary: LandingDevSummaryModel

    static let empty = LandingPayloadModel(
        volumes: [],
        shortcuts: [],
        devSummary: LandingDevSummaryModel(scanned: false, count: 0, totalBytes: 0, totalLabel: "")
    )
}

private func parseLandingPayload(_ json: String) -> LandingPayloadModel {
    guard let data = json.data(using: .utf8),
          let decoded = try? JSONDecoder().decode(LandingPayloadModel.self, from: data)
    else {
        return .empty
    }
    return decoded
}

struct OrbitalLandingNativeView: View {
    let props: OrbitalLandingNativeProps
    let actions: OrbitalLandingNativeActions
    let theme: BernNativeTheme

    @State private var selectedVolumeId: String = ""
    @State private var dropTargeted: Bool = false

    private var stageBackground: Color {
        theme.dark ? Color(red: 0.082, green: 0.086, blue: 0.098) : Color(red: 0.965, green: 0.961, blue: 0.949)
    }

    private var cardBackground: Color {
        theme.dark ? Color(red: 0.114, green: 0.122, blue: 0.141) : Color.white
    }

    private var subtleRowBackground: Color {
        theme.dark ? Color(red: 0.145, green: 0.153, blue: 0.176) : Color(red: 0.969, green: 0.965, blue: 0.949)
    }

    private var steelColor: Color {
        theme.dark ? Color(red: 0.35, green: 0.49, blue: 0.60) : Color(red: 0.310, green: 0.435, blue: 0.533)
    }

    private var crimsonColor: Color {
        Color(red: 0.820, green: 0.220, blue: 0.294)
    }

    private var primaryBlueColor: Color {
        Color(red: 0.098, green: 0.459, blue: 0.949)
    }

    var body: some View {
        let payload = parseLandingPayload(props.landingJson)
        let activeVolume = payload.volumes.first(where: { $0.id == selectedVolumeId }) ?? payload.volumes.first

        GeometryReader { geo in
            let isCompact = geo.size.width < 700
            ScrollView {
                VStack(spacing: isCompact ? 14 : 18) {
                    if let vol = activeVolume {
                        heroVolumeCard(
                            vol: vol,
                            allVolumes: payload.volumes,
                            devSummary: payload.devSummary,
                            compact: isCompact
                        )
                    } else {
                        emptyVolumeCard
                    }

                    if isCompact {
                        VStack(spacing: 14) {
                            shortcutsCard(shortcuts: payload.shortcuts)
                            dropAndDevCard(devSummary: payload.devSummary, compact: true)
                        }
                    } else {
                        HStack(alignment: .top, spacing: 18) {
                            shortcutsCard(shortcuts: payload.shortcuts)
                                .frame(width: min(360, max(280, (min(960, geo.size.width - 48) - 18) * 0.41)))
                            dropAndDevCard(devSummary: payload.devSummary, compact: false)
                                .frame(maxWidth: .infinity)
                        }
                    }
                }
                .padding(.horizontal, isCompact ? 16 : 28)
                .padding(.vertical, isCompact ? 16 : 26)
                .frame(maxWidth: 1016)
                .frame(maxWidth: .infinity, minHeight: geo.size.height, alignment: .center)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(stageBackground)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(stageBackground)
    }

    @ViewBuilder
    private func heroVolumeCard(
        vol: LandingVolumeModel,
        allVolumes: [LandingVolumeModel],
        devSummary: LandingDevSummaryModel,
        compact: Bool
    ) -> some View {
        let usedFrac = CGFloat(max(0.0, min(1.0, vol.usedRatio)))
        let devFrac: CGFloat = {
            guard devSummary.scanned, vol.totalBytes > 0, devSummary.totalBytes > 0 else { return 0 }
            let raw = CGFloat(Double(devSummary.totalBytes) / Double(vol.totalBytes))
            return min(usedFrac * 0.65, max(0.015, raw))
        }()
        let sysFrac = max(0, usedFrac - devFrac)

        VStack(alignment: .leading, spacing: 16) {
            if compact {
                HStack(spacing: 16) {
                    gaugeRing(
                        size: 122,
                        sysFrac: sysFrac,
                        devFrac: devFrac,
                        freeLabel: vol.freeLabel
                    )
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            Text(verbatim: vol.name)
                                .font(.system(size: 19, weight: .bold))
                                .foregroundStyle(theme.textPrimary)
                                .lineLimit(1)
                            pathBadge(vol.path)
                        }
                        Text(verbatim: "\(props.usedLabel) \(vol.usedPercentLabel)") // bern-ignore-l10n
                            .font(.system(size: 12, weight: .medium).monospacedDigit())
                            .foregroundStyle(theme.textSecondary)
                        Text(verbatim: "\(props.usedLabel) \(vol.usedLabel) / \(vol.totalLabel)") // bern-ignore-l10n
                            .font(.system(size: 12).monospacedDigit())
                            .foregroundStyle(theme.textSecondary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }

                volumeBreakdownBar(sysFrac: sysFrac, devFrac: devFrac)
                volumeLegend(vol: vol, devSummary: devSummary, compact: true)

                HStack(spacing: 10) {
                    browseButton(fullWidth: true)
                    scanVolumeButton(vol: vol, fullWidth: true)
                }
            } else {
                HStack(alignment: .center, spacing: 28) {
                    gaugeRing(
                        size: 176,
                        sysFrac: sysFrac,
                        devFrac: devFrac,
                        freeLabel: vol.freeLabel
                    )

                    VStack(alignment: .leading, spacing: 12) {
                        HStack(alignment: .center, spacing: 10) {
                            Text(verbatim: vol.name)
                                .font(.system(size: 22, weight: .bold))
                                .foregroundStyle(theme.textPrimary)
                                .lineLimit(1)
                            pathBadge(vol.path)
                            Spacer()
                            Text(verbatim: "\(props.usedLabel) \(vol.usedPercentLabel)") // bern-ignore-l10n
                                .font(.system(size: 13, weight: .medium).monospacedDigit())
                                .foregroundStyle(theme.textSecondary)
                        }

                        Text(verbatim: "\(props.usedLabel) \(vol.usedLabel) / \(vol.totalLabel) · \(props.freeLabel) \(vol.freeLabel)") // bern-ignore-l10n
                            .font(.system(size: 13).monospacedDigit())
                            .foregroundStyle(theme.textSecondary)

                        volumeBreakdownBar(sysFrac: sysFrac, devFrac: devFrac)
                        volumeLegend(vol: vol, devSummary: devSummary, compact: false)

                        HStack(spacing: 10) {
                            Spacer()
                            browseButton(fullWidth: false)
                            scanVolumeButton(vol: vol, fullWidth: false)
                        }
                        .padding(.top, 4)
                    }
                }
            }

            if allVolumes.count > 1 {
                Divider()
                    .overlay(theme.border)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        Text(verbatim: props.volumesTitle)
                            .font(.system(size: 12, weight: .medium))
                            .foregroundStyle(theme.textSecondary)
                        ForEach(allVolumes) { item in
                            let selected = item.id == vol.id
                            Button {
                                selectedVolumeId = item.id
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: "externaldrive")
                                        .font(.system(size: 11))
                                    Text(verbatim: "\(item.name) · \(item.freeLabel)") // bern-ignore-l10n
                                        .font(.system(size: 12, weight: selected ? .semibold : .medium).monospacedDigit())
                                }
                                .foregroundStyle(selected ? .white : theme.textPrimary)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(
                                    Capsule().fill(selected ? steelColor : subtleRowBackground)
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
        .padding(compact ? 18 : 26)
        .background(cardSurface(radius: 18))
    }

    @ViewBuilder
    private func gaugeRing(
        size: CGFloat,
        sysFrac: CGFloat,
        devFrac: CGFloat,
        freeLabel: String
    ) -> some View {
        let trackWidth: CGFloat = size > 150 ? 15 : 11
        let trackColor = theme.dark ? Color.white.opacity(0.08) : Color(red: 0.906, green: 0.898, blue: 0.875)

        ZStack {
            Circle()
                .stroke(trackColor, lineWidth: trackWidth)

            Circle()
                .trim(from: 0, to: sysFrac)
                .stroke(steelColor, style: StrokeStyle(lineWidth: trackWidth, lineCap: .butt))
                .rotationEffect(.degrees(-90))

            if devFrac > 0 {
                Circle()
                    .trim(from: sysFrac, to: sysFrac + devFrac)
                    .stroke(crimsonColor, style: StrokeStyle(lineWidth: trackWidth, lineCap: .butt))
                    .rotationEffect(.degrees(-90))
            }

            Circle()
                .stroke(theme.border, lineWidth: 1)
                .padding(trackWidth + 6)

            VStack(spacing: 2) {
                Text(verbatim: freeLabel)
                    .font(.system(size: size > 150 ? 22 : 16, weight: .bold).monospacedDigit())
                    .foregroundStyle(theme.textPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.65)
                Text(verbatim: props.freeSpaceLabel)
                    .font(.system(size: size > 150 ? 12 : 10, weight: .medium))
                    .foregroundStyle(theme.textSecondary)
                    .lineLimit(1)
            }
            .padding(.horizontal, trackWidth + 10)
        }
        .frame(width: size, height: size)
        .padding(trackWidth * 0.5)
    }

    @ViewBuilder
    private func volumeBreakdownBar(sysFrac: CGFloat, devFrac: CGFloat) -> some View {
        GeometryReader { barGeo in
            let w = max(1, barGeo.size.width)
            let sysW = sysFrac > 0 ? max(4, w * sysFrac) : 0
            let devW = devFrac > 0 ? max(4, w * devFrac) : 0
            let trackColor = theme.dark ? Color.white.opacity(0.08) : Color(red: 0.910, green: 0.902, blue: 0.882)

            ZStack(alignment: .leading) {
                Capsule().fill(trackColor)
                HStack(spacing: 2) {
                    if sysW > 0 {
                        Rectangle()
                            .fill(steelColor)
                            .frame(width: sysW)
                    }
                    if devW > 0 {
                        Rectangle()
                            .fill(crimsonColor)
                            .frame(width: devW)
                    }
                }
                .clipShape(Capsule())
            }
        }
        .frame(height: 10)
    }

    @ViewBuilder
    private func volumeLegend(
        vol: LandingVolumeModel,
        devSummary: LandingDevSummaryModel,
        compact: Bool
    ) -> some View {
        let items: [(Color, String)] = {
            var arr: [(Color, String)] = [
                (steelColor, "\(props.usedLabel) \(vol.usedLabel)"), // bern-ignore-l10n
            ]
            if devSummary.scanned {
                arr.append((crimsonColor, "\(props.devCleanTitle) \(devSummary.totalLabel)")) // bern-ignore-l10n
            }
            arr.append((theme.dark ? Color.white.opacity(0.24) : Color(red: 0.83, green: 0.82, blue: 0.79), "\(props.freeLabel) \(vol.freeLabel)")) // bern-ignore-l10n
            return arr
        }()

        if compact {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, entry in
                    legendDot(color: entry.0, text: entry.1)
                }
            }
        } else {
            HStack(spacing: 16) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, entry in
                    legendDot(color: entry.0, text: entry.1)
                }
                Spacer(minLength: 0)
            }
        }
    }

    @ViewBuilder
    private func legendDot(color: Color, text: String) -> some View {
        HStack(spacing: 6) {
            Circle()
                .fill(color)
                .frame(width: 8, height: 8)
            Text(verbatim: text)
                .font(.system(size: 12).monospacedDigit())
                .foregroundStyle(theme.textSecondary)
                .lineLimit(1)
        }
    }

    @ViewBuilder
    private func pathBadge(_ path: String) -> some View {
        Text(verbatim: path)
            .font(.system(size: 11, weight: .medium).monospaced())
            .foregroundStyle(theme.textSecondary)
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(subtleRowBackground)
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .stroke(theme.border, lineWidth: 1)
                    )
            )
    }

    @ViewBuilder
    private func browseButton(fullWidth: Bool) -> some View {
        Button {
            pickFolderInteractive()
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "folder")
                    .font(.system(size: 13, weight: .medium))
                Text(verbatim: props.browseFolderLabel)
                    .font(.system(size: 13, weight: .medium))
            }
            .foregroundStyle(theme.textPrimary)
            .frame(maxWidth: fullWidth ? .infinity : nil)
            .padding(.horizontal, 16)
            .padding(.vertical, 9)
            .background(
                Capsule()
                    .fill(subtleRowBackground)
                    .overlay(Capsule().stroke(theme.border, lineWidth: 1))
            )
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func scanVolumeButton(vol: LandingVolumeModel, fullWidth: Bool) -> some View {
        Button {
            actions.setScanTargetPath(vol.path)
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "scope")
                    .font(.system(size: 13, weight: .semibold))
                Text(verbatim: "\(props.scanPrefix) \(vol.name)") // bern-ignore-l10n
                    .font(.system(size: 13, weight: .semibold))
                    .lineLimit(1)
            }
            .foregroundStyle(.white)
            .frame(maxWidth: fullWidth ? .infinity : nil)
            .padding(.horizontal, 18)
            .padding(.vertical, 9)
            .background(Capsule().fill(primaryBlueColor))
            .shadow(color: primaryBlueColor.opacity(theme.dark ? 0.35 : 0.22), radius: 8, y: 3)
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func shortcutsCard(shortcuts: [LandingShortcutModel]) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(verbatim: props.shortcutsTitle)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(theme.textPrimary)

            VStack(spacing: 10) {
                ForEach(shortcuts) { item in
                    Button {
                        actions.setScanTargetPath(item.path)
                    } label: {
                        HStack(spacing: 12) {
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .fill(cardBackground)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        .stroke(theme.border, lineWidth: 1)
                                )
                                .frame(width: 34, height: 34)
                                .overlay {
                                    Image(systemName: shortcutIconName(item.iconKind))
                                        .font(.system(size: 14, weight: .medium))
                                        .foregroundStyle(theme.textSecondary)
                                }

                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: item.name)
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundStyle(theme.textPrimary)
                                    .lineLimit(1)
                                Text(verbatim: item.displayPath)
                                    .font(.system(size: 11).monospaced())
                                    .foregroundStyle(theme.textSecondary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                            }

                            Spacer(minLength: 4)

                            Image(systemName: "chevron.right")
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(theme.textSecondary)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .background(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .fill(subtleRowBackground)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                                        .stroke(theme.border, lineWidth: 1)
                                )
                        )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background(cardSurface(radius: 18))
    }

    @ViewBuilder
    private func dropAndDevCard(devSummary: LandingDevSummaryModel, compact: Bool) -> some View {
        let dropBg = dropTargeted
            ? crimsonColor.opacity(theme.dark ? 0.14 : 0.07)
            : subtleRowBackground
        let dropStroke = dropTargeted ? crimsonColor : theme.border
        let devRowBg = crimsonColor.opacity(theme.dark ? 0.14 : 0.06)
        let devRowStroke = crimsonColor.opacity(theme.dark ? 0.36 : 0.22)

        VStack(alignment: .leading, spacing: 12) {
            Text(verbatim: props.dropPanelTitle)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(theme.textPrimary)

            Button {
                pickFolderInteractive()
            } label: {
                VStack(spacing: 8) {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(cardBackground)
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .stroke(theme.border, lineWidth: 1)
                        )
                        .frame(width: 34, height: 34)
                        .overlay {
                            Image(systemName: "folder.badge.plus")
                                .font(.system(size: 15, weight: .medium))
                                .foregroundStyle(dropTargeted ? crimsonColor : theme.textSecondary)
                        }
                    Text(verbatim: dropTargeted ? props.dropZoneActive : props.dropZoneHint)
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(dropTargeted ? crimsonColor : theme.textPrimary)
                }
                .frame(maxWidth: .infinity)
                .frame(height: compact ? 82 : 128)
                .background(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(dropBg)
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .stroke(dropStroke, style: StrokeStyle(lineWidth: 1.5, dash: [5, 4]))
                        )
                )
            }
            .buttonStyle(.plain)
            .onDrop(of: [.fileURL], isTargeted: $dropTargeted) { providers in
                handleFolderDrop(providers: providers)
            }

            Button {
                actions.quickDevClean()
            } label: {
                HStack(spacing: 12) {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(crimsonColor)
                        .frame(width: 36, height: 36)
                        .overlay {
                            Image(systemName: "bolt.fill")
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundStyle(.white)
                        }

                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: props.devCleanTitle)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(theme.textPrimary)
                        Text(verbatim: props.devCleanSub)
                            .font(.system(size: 11).monospaced())
                            .foregroundStyle(theme.textSecondary)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }

                    Spacer(minLength: 6)

                    Text(verbatim: devSummary.scanned ? devSummary.totalLabel : props.devCleanUnscanned)
                        .font(.system(size: 12, weight: .semibold).monospacedDigit())
                        .foregroundStyle(crimsonColor)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(
                            Capsule()
                                .fill(theme.dark ? Color(red: 0.14, green: 0.09, blue: 0.10) : Color.white)
                                .overlay(Capsule().stroke(devRowStroke, lineWidth: 1))
                        )

                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(crimsonColor)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 10)
                .background(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(devRowBg)
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .stroke(devRowStroke, lineWidth: 1)
                        )
                )
            }
            .buttonStyle(.plain)
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background(cardSurface(radius: 18))
    }

    private var emptyVolumeCard: some View {
        VStack(spacing: 12) {
            Image(systemName: "externaldrive.badge.questionmark")
                .font(.system(size: 32))
                .foregroundStyle(theme.textSecondary)
            Text(verbatim: props.noVolumesLabel)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(theme.textPrimary)
            browseButton(fullWidth: false)
        }
        .padding(32)
        .frame(maxWidth: .infinity)
        .background(cardSurface(radius: 18))
    }

    @ViewBuilder
    private func cardSurface(radius: CGFloat) -> some View {
        RoundedRectangle(cornerRadius: radius, style: .continuous)
            .fill(cardBackground)
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .stroke(theme.border, lineWidth: 1)
            )
            .shadow(color: Color.black.opacity(theme.dark ? 0.22 : 0.04), radius: 12, y: 4)
    }

    private func shortcutIconName(_ kind: String) -> String {
        switch kind {
        case "home": return "house"
        case "downloads": return "arrow.down.circle"
        case "code": return "folder.badge.gearshape"
        default: return "folder"
        }
    }

    private func pickFolderInteractive() {
        #if os(macOS)
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url {
            actions.setScanTargetPath(url.path)
        }
        #else
        if let first = parseLandingPayload(props.landingJson).volumes.first {
            actions.setScanTargetPath(first.path)
        }
        #endif
    }

    private func handleFolderDrop(providers: [NSItemProvider]) -> Bool {
        guard let provider = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) }) else {
            return false
        }
        provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
            let url: URL? = {
                if let data = item as? Data {
                    return URL(dataRepresentation: data, relativeTo: nil)
                }
                if let str = item as? String {
                    return URL(string: str)
                }
                return item as? URL
            }()
            guard let folderURL = url else { return }
            var isDir: ObjCBool = false
            let path = folderURL.path
            guard FileManager.default.fileExists(atPath: path, isDirectory: &isDir) else { return }
            let target = isDir.boolValue ? path : folderURL.deletingLastPathComponent().path
            Task { @MainActor in
                actions.setScanTargetPath(target)
            }
        }
        return true
    }
}
