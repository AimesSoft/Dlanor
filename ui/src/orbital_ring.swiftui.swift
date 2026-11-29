import SwiftUI

private struct StageItemModel: Decodable, Equatable, Identifiable {
    let id: String
    let name: String
    let path: String
    let sizeBytes: UInt64
    let sizeLabel: String
    let share: Double
    let shareLabel: String
    let colorLight: String
    let colorDark: String
    let tileLight: String
    let tileDark: String
    let isDir: Bool
    let isRustTarget: Bool
    let isAggregate: Bool
    let inCollector: Bool
}

private struct TreemapRect: Identifiable {
    let item: StageItemModel
    let rect: CGRect

    var id: String { item.id }
}

private func parseStageItems(_ json: String) -> [StageItemModel] {
    guard let data = json.data(using: .utf8) else { return [] }
    return (try? JSONDecoder().decode([StageItemModel].self, from: data)) ?? []
}

private func groupTreemapItems(
    _ items: [StageItemModel],
    otherPrefix: String,
    itemsUnit: String
) -> [StageItemModel] {
    guard !items.isEmpty else { return [] }
    var primary: [StageItemModel] = []
    var tail: [StageItemModel] = []
    for (idx, item) in items.enumerated() {
        if item.isAggregate {
            tail.append(item)
        } else if idx < 11 && (idx == 0 || item.share >= 0.012) {
            primary.append(item)
        } else {
            tail.append(item)
        }
    }
    if tail.count == 1, let single = tail.first, !single.isAggregate {
        primary.append(single)
    } else if !tail.isEmpty {
        let sumBytes = tail.reduce(UInt64(0)) { $0 + $1.sizeBytes }
        let sumShare = tail.reduce(0.0) { $0 + $1.share }
        if sumBytes > 0 {
            let label = ByteCountFormatter.string(fromByteCount: Int64(min(sumBytes, UInt64(Int64.max))), countStyle: .file)
            let pct = sumShare * 100.0
            let shareStr = pct < 0.1 && sumShare > 0
                ? "<0.1%" // bern-ignore-l10n
                : (pct < 10.0 ? String(format: "%.1f%%", pct) : String(format: "%.0f%%", pct)) // bern-ignore-l10n
            primary.append(StageItemModel(
                id: "treemap_agg_\(tail.count)", // bern-ignore-l10n
                name: "\(otherPrefix) \(tail.count) \(itemsUnit)", // bern-ignore-l10n
                path: "",
                sizeBytes: sumBytes,
                sizeLabel: label,
                share: sumShare,
                shareLabel: shareStr,
                colorLight: "#9599A3",
                colorDark: "#51555E",
                tileLight: "#E8E9EC",
                tileDark: "#282A30",
                isDir: false,
                isRustTarget: false,
                isAggregate: true,
                inCollector: false
            ))
        }
    }
    return primary
}

private func worstAspectRatio(row: [Double], shortSide: Double) -> Double {
    guard !row.isEmpty, shortSide > 0 else { return .infinity }
    let sum = row.reduce(0, +)
    guard sum > 0 else { return .infinity }
    let maxVal = row.max() ?? 0
    let minVal = row.min() ?? 0
    guard minVal > 0 else { return .infinity }
    let s2 = sum * sum
    let w2 = shortSide * shortSide
    return max((w2 * maxVal) / s2, s2 / (w2 * minVal))
}

private func computeSquarifiedRects(
    items: [StageItemModel],
    bounds: CGRect,
    gap: CGFloat = 3
) -> [TreemapRect] {
    guard !items.isEmpty, bounds.width > 8, bounds.height > 8 else { return [] }
    let totalBytes = items.reduce(0.0) { $0 + Double($1.sizeBytes) }
    guard totalBytes > 0 else { return [] }

    let totalArea = Double(bounds.width * bounds.height)
    var indexed: [(StageItemModel, Double)] = items.map {
        ($0, max(1.0, (Double($0.sizeBytes) / totalBytes) * totalArea))
    }

    var result: [TreemapRect] = []
    var rx = Double(bounds.minX)
    var ry = Double(bounds.minY)
    var rw = Double(bounds.width)
    var rh = Double(bounds.height)

    while !indexed.isEmpty && rw > 1 && rh > 1 {
        let shortSide = min(rw, rh)
        var row: [(StageItemModel, Double)] = [indexed.removeFirst()]
        var rowAreas: [Double] = [row[0].1]

        while let next = indexed.first {
            let candidate = rowAreas + [next.1]
            if worstAspectRatio(row: candidate, shortSide: shortSide)
                <= worstAspectRatio(row: rowAreas, shortSide: shortSide)
            {
                row.append(indexed.removeFirst())
                rowAreas = candidate
            } else {
                break
            }
        }

        let rowSum = rowAreas.reduce(0, +)
        if rw >= rh {
            let stripW = min(rw, rowSum / rh)
            var curY = ry
            for (idx, (item, area)) in row.enumerated() {
                let h = (idx + 1 == row.count) ? max(0, ry + rh - curY) : min(ry + rh - curY, area / max(stripW, 1e-6))
                let raw = CGRect(x: rx, y: curY, width: stripW, height: h)
                let inset = raw.insetBy(dx: gap * 0.5, dy: gap * 0.5)
                if inset.width > 1 && inset.height > 1 {
                    result.append(TreemapRect(item: item, rect: inset))
                }
                curY += h
            }
            rx += stripW
            rw = max(0, rw - stripW)
        } else {
            let stripH = min(rh, rowSum / rw)
            var curX = rx
            for (idx, (item, area)) in row.enumerated() {
                let w = (idx + 1 == row.count) ? max(0, rx + rw - curX) : min(rx + rw - curX, area / max(stripH, 1e-6))
                let raw = CGRect(x: curX, y: ry, width: w, height: stripH)
                let inset = raw.insetBy(dx: gap * 0.5, dy: gap * 0.5)
                if inset.width > 1 && inset.height > 1 {
                    result.append(TreemapRect(item: item, rect: inset))
                }
                curX += w
            }
            ry += stripH
            rh = max(0, rh - stripH)
        }
    }
    return result
}

private struct OrbitalArcModel: Decodable, Equatable {
    let id: String
    let name: String
    let path: String
    let sizeLabel: String
    let shareLabel: String
    let depth: Int
    let startDeg: Double
    let endDeg: Double
    let colorLight: String
    let colorDark: String
    let isDir: Bool
    let isRustTarget: Bool
    let inCollector: Bool
}

private func parseOrbitalHex(_ hex: String) -> Color {
    let cleaned = hex.trimmingCharacters(in: CharacterSet(charactersIn: "#"))
    guard cleaned.count == 6, let val = UInt32(cleaned, radix: 16) else {
        return Color.gray
    }
    let r = Double((val >> 16) & 0xFF) / 255.0
    let g = Double((val >> 8) & 0xFF) / 255.0
    let b = Double(val & 0xFF) / 255.0
    return Color(red: r, green: g, blue: b)
}

private func parseOrbitalArcs(_ json: String) -> [OrbitalArcModel] {
    guard let data = json.data(using: .utf8) else { return [] }
    return (try? JSONDecoder().decode([OrbitalArcModel].self, from: data)) ?? []
}

private struct RingRadii {
    let centerR: CGFloat
    let bands: [(CGFloat, CGFloat)] // index 0 -> depth 1, 1 -> depth 2, 2 -> depth 3
}

private func computeRadii(maxR: CGFloat) -> RingRadii {
    let centerR = max(44, maxR * 0.30)
    let r1In = centerR + 5
    let r1Out = r1In + maxR * 0.23
    let r2In = r1Out + 4
    let r2Out = r2In + maxR * 0.20
    let r3In = r2Out + 4
    let r3Out = min(maxR, r3In + maxR * 0.17)
    return RingRadii(centerR: centerR, bands: [(r1In, r1Out), (r2In, r2Out), (r3In, r3Out)])
}

private func ringSectorPath(
    center: CGPoint,
    rIn: CGFloat,
    rOut: CGFloat,
    startDeg: Double,
    endDeg: Double
) -> Path {
    var span = endDeg - startDeg
    if span >= 359.98 { span = 359.98 }
    let end = startDeg + span
    // 0 deg at 12 o'clock -> SwiftUI Angle(degrees: deg - 90)
    let a0 = Angle(degrees: startDeg - 90)
    let a1 = Angle(degrees: end - 90)
    var p = Path()
    p.addArc(center: center, radius: rOut, startAngle: a0, endAngle: a1, clockwise: false)
    p.addArc(center: center, radius: rIn, startAngle: a1, endAngle: a0, clockwise: true)
    p.closeSubpath()
    return p
}

private func polarPoint(center: CGPoint, radius: CGFloat, angleDeg: Double) -> CGPoint {
    let rad = (angleDeg - 90.0) * .pi / 180.0
    return CGPoint(
        x: center.x + radius * CGFloat(cos(rad)),
        y: center.y + radius * CGFloat(sin(rad))
    )
}

private func hitTestArc(
    point: CGPoint,
    center: CGPoint,
    radii: RingRadii,
    arcs: [OrbitalArcModel]
) -> (centerHit: Bool, arc: OrbitalArcModel?) {
    let dx = point.x - center.x
    let dy = point.y - center.y
    let dist = hypot(dx, dy)
    if dist <= radii.centerR {
        return (true, nil)
    }
    var targetDepth = 0
    for (idx, band) in radii.bands.enumerated() {
        if dist >= band.0 && dist <= band.1 + 3 {
            targetDepth = idx + 1
            break
        }
    }
    guard targetDepth > 0 else { return (false, nil) }
    var deg = Double(atan2(dy, dx)) * 180.0 / .pi + 90.0
    if deg < 0 { deg += 360.0 }
    if deg >= 360.0 { deg -= 360.0 }

    let matched = arcs.first {
        $0.depth == targetDepth && deg >= $0.startDeg && deg <= $0.endDeg
    }
    return (false, matched)
}

struct OrbitalRingNativeView: View {
    let props: OrbitalRingNativeProps
    let actions: OrbitalRingNativeActions
    let theme: BernNativeTheme

    @State private var localHoveredArc: OrbitalArcModel? = nil
    @State private var localHoveredStageId: String = ""
    @State private var centerHovered: Bool = false

    private var stageBackground: Color {
        theme.dark ? Color(red: 0.082, green: 0.086, blue: 0.098) : Color(red: 0.965, green: 0.961, blue: 0.949)
    }

    private var wellBackground: Color {
        theme.dark ? Color(red: 0.114, green: 0.122, blue: 0.141) : Color.white
    }

    private var crimsonColor: Color {
        Color(red: 0.820, green: 0.220, blue: 0.294)
    }

    var body: some View {
        let stageItems = parseStageItems(props.stageItemsJson)
        if props.vizModeId == 1 {
            barChartStage(items: stageItems)
        } else if props.vizModeId == 2 {
            treemapStage(items: stageItems)
        } else {
            orbitalBody
        }
    }

    @ViewBuilder
    private var orbitalBody: some View {
        let arcs = parseOrbitalArcs(props.arcsJson)
        let activeArc = localHoveredArc
            ?? (props.hoveredPath.isEmpty ? nil : arcs.first(where: { $0.path == props.hoveredPath }))

        GeometryReader { geo in
            let isCompact = props.isCompact || geo.size.width < 560
            if isCompact {
                VStack(spacing: 10) {
                    sunburstStage(arcs: arcs, activeArc: activeArc, compact: true)
                        .frame(maxWidth: .infinity)
                        .frame(height: 300)
                    compactWellBar
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(stageBackground)
            } else {
                ZStack(alignment: .bottomLeading) {
                    sunburstStage(arcs: arcs, activeArc: activeArc, compact: false)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)

                    desktopDropWell
                        .padding(.leading, 20)
                        .padding(.bottom, 18)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(stageBackground)
            }
        }
        .frame(minHeight: props.isCompact ? 384 : 330)
    }

    @ViewBuilder
    private func barChartStage(items: [StageItemModel]) -> some View {
        let compact = props.isCompact
        let topBarItems = groupTreemapItems(items, otherPrefix: props.otherItemsPrefix, itemsUnit: props.itemsUnit)
        VStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    Text(verbatim: props.compositionTitle)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(theme.textSecondary)
                    Spacer()
                    Text(verbatim: "\(props.rootName) · \(props.rootSize)") // bern-ignore-l10n
                        .font(.system(size: 12, weight: .medium).monospacedDigit())
                        .foregroundStyle(theme.textPrimary)
                        .lineLimit(1)
                }

                GeometryReader { barGeo in
                    let w = max(1, barGeo.size.width)
                    HStack(spacing: 1) {
                        if topBarItems.isEmpty {
                            Rectangle()
                                .fill(theme.border.opacity(0.4))
                                .frame(width: w)
                        } else {
                            ForEach(topBarItems) { item in
                                let segW = max(3, (w - CGFloat(max(0, topBarItems.count - 1))) * CGFloat(max(0, item.share)))
                                let fillHex = theme.dark ? item.colorDark : item.colorLight
                                Rectangle()
                                    .fill(parseOrbitalHex(fillHex))
                                    .frame(width: segW)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                }
                .frame(height: 12)

                HStack {
                    Text(verbatim: "0%") // bern-ignore-l10n
                    Spacer()
                    Text(verbatim: "25%") // bern-ignore-l10n
                    Spacer()
                    Text(verbatim: "50%") // bern-ignore-l10n
                    Spacer()
                    Text(verbatim: "75%") // bern-ignore-l10n
                    Spacer()
                    Text(verbatim: "100%") // bern-ignore-l10n
                }
                .font(.system(size: 10).monospacedDigit())
                .foregroundStyle(theme.textSecondary)
            }
            .padding(12)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(wellBackground)
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .stroke(theme.border, lineWidth: 1)
                    )
            )

            if items.isEmpty {
                Spacer()
                Text(verbatim: props.emptyLabel)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(theme.textSecondary)
                Spacer()
            } else {
                ScrollView {
                    LazyVStack(spacing: 8) {
                        ForEach(items) { item in
                            barChartRow(item: item)
                        }
                    }
                    .padding(.vertical, 2)
                }
                .frame(maxWidth: .infinity, maxHeight: compact ? 240 : .infinity)
            }

            compactWellBar
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .frame(minHeight: compact ? 420 : 330)
        .background(stageBackground)
    }

    @ViewBuilder
    private func barChartRow(item: StageItemModel) -> some View {
        let hex = theme.dark ? item.colorDark : item.colorLight
        let barColor = parseOrbitalHex(hex)
        let isHovered = localHoveredStageId == item.id || (!props.hoveredPath.isEmpty && props.hoveredPath == item.path)

        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Circle()
                    .fill(barColor)
                    .frame(width: 9, height: 9)

                if item.isDir {
                    Image(systemName: "folder")
                        .font(.system(size: 12))
                        .foregroundStyle(theme.textSecondary)
                }

                Text(verbatim: item.name)
                    .font(.system(size: 13, weight: item.isRustTarget ? .semibold : .medium))
                    .foregroundStyle(theme.textPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)

                if item.isRustTarget {
                    Text(verbatim: props.rustBadge)
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(crimsonColor))
                }

                Spacer(minLength: 8)

                Text(verbatim: item.sizeLabel)
                    .font(.system(size: 13, weight: .semibold).monospacedDigit())
                    .foregroundStyle(item.isRustTarget ? crimsonColor : theme.textPrimary)

                Text(verbatim: item.shareLabel)
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(theme.textSecondary)
                    .frame(minWidth: 38, alignment: .trailing)

                if !item.isAggregate && !item.path.isEmpty {
                    Button {
                        actions.setStagePath(item.path)
                    } label: {
                        Image(systemName: item.inCollector ? "checkmark.circle.fill" : "plus.circle")
                            .font(.system(size: 14))
                            .foregroundStyle(item.inCollector ? crimsonColor : theme.textSecondary)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(verbatim: item.inCollector ? props.unstagedHint : props.stageHint))
                }
            }

            GeometryReader { trackGeo in
                let trackW = max(1, trackGeo.size.width)
                let fillW = item.sizeBytes > 0
                    ? max(4, min(trackW, trackW * CGFloat(max(0, item.share))))
                    : 0

                ZStack(alignment: .leading) {
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .fill(theme.dark ? Color.white.opacity(0.07) : Color.black.opacity(0.06))

                    HStack(spacing: 0) {
                        Spacer()
                        Rectangle().fill(theme.border.opacity(0.45)).frame(width: 1)
                        Spacer()
                        Rectangle().fill(theme.border.opacity(0.45)).frame(width: 1)
                        Spacer()
                        Rectangle().fill(theme.border.opacity(0.45)).frame(width: 1)
                        Spacer()
                    }

                    if fillW > 0 {
                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                            .fill(barColor)
                            .frame(width: fillW)
                    }
                }
            }
            .frame(height: 10)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(isHovered ? (theme.dark ? Color.white.opacity(0.06) : Color.black.opacity(0.03)) : wellBackground)
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(
                            item.inCollector ? crimsonColor.opacity(0.75) : (isHovered ? theme.textSecondary.opacity(0.45) : theme.border),
                            lineWidth: item.inCollector || isHovered ? 1.5 : 1
                        )
                )
        )
        .contentShape(Rectangle())
        .onHover { inside in
            localHoveredStageId = inside ? item.id : ""
            let nextPath = inside ? item.path : ""
            if props.hoveredPath != nextPath {
                actions.setHoveredPath(nextPath)
            }
        }
        .onTapGesture {
            guard !item.path.isEmpty else { return }
            if item.isDir {
                actions.setNavigatePath(item.path)
            } else {
                actions.setStagePath(item.path)
            }
        }
    }

    @ViewBuilder
    private func treemapStage(items: [StageItemModel]) -> some View {
        let compact = props.isCompact
        let grouped = groupTreemapItems(items, otherPrefix: props.otherItemsPrefix, itemsUnit: props.itemsUnit)
        let activeItem = grouped.first {
            $0.id == localHoveredStageId || (!props.hoveredPath.isEmpty && $0.path == props.hoveredPath)
        }

        VStack(spacing: 10) {
            GeometryReader { geo in
                let rects = computeSquarifiedRects(
                    items: grouped,
                    bounds: CGRect(origin: .zero, size: geo.size),
                    gap: 4
                )
                ZStack(alignment: .topLeading) {
                    if rects.isEmpty {
                        VStack {
                            Spacer()
                            HStack {
                                Spacer()
                                Text(verbatim: props.emptyLabel)
                                    .font(.system(size: 14, weight: .medium))
                                    .foregroundStyle(theme.textSecondary)
                                Spacer()
                            }
                            Spacer()
                        }
                    } else {
                        ForEach(rects) { entry in
                            treemapTileView(entry: entry)
                                .position(x: entry.rect.midX, y: entry.rect.midY)
                        }
                    }
                }
                .frame(width: geo.size.width, height: geo.size.height)
            }
            .frame(maxWidth: .infinity)
            .frame(height: compact ? 290 : nil)
            .frame(maxHeight: compact ? 290 : .infinity)

            if let activeItem {
                HStack(spacing: 8) {
                    Circle()
                        .fill(parseOrbitalHex(theme.dark ? activeItem.colorDark : activeItem.colorLight))
                        .frame(width: 8, height: 8)
                    Text(verbatim: activeItem.name)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(theme.textPrimary)
                        .lineLimit(1)
                    Spacer()
                    Text(verbatim: "\(activeItem.sizeLabel) · \(activeItem.shareLabel)") // bern-ignore-l10n
                        .font(.system(size: 12).monospacedDigit())
                        .foregroundStyle(theme.textSecondary)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(wellBackground)
                        .overlay(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .stroke(theme.border, lineWidth: 1)
                        )
                )
            }

            compactWellBar
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .frame(minHeight: compact ? 384 : 330)
        .background(stageBackground)
    }

    @ViewBuilder
    private func treemapTileView(entry: TreemapRect) -> some View {
        let item = entry.item
        let w = entry.rect.width
        let h = entry.rect.height
        let fillHex = theme.dark ? item.tileDark : item.tileLight
        let accentHex = theme.dark ? item.colorDark : item.colorLight
        let bg = parseOrbitalHex(fillHex)
        let accent = parseOrbitalHex(accentHex)
        let fg: Color = item.isRustTarget ? .white : theme.textPrimary
        let fgSub: Color = item.isRustTarget ? Color.white.opacity(0.88) : theme.textSecondary
        let isHovered = localHoveredStageId == item.id || (!props.hoveredPath.isEmpty && props.hoveredPath == item.path)
        let shape = RoundedRectangle(cornerRadius: 7, style: .continuous)

        ZStack(alignment: .topLeading) {
            shape.fill(bg)

            if !item.isRustTarget {
                HStack(spacing: 0) {
                    Rectangle()
                        .fill(accent)
                        .frame(width: 4)
                    Spacer(minLength: 0)
                }
                .clipShape(shape)
            }

            if w >= 54 && h >= 22 {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(verbatim: item.name)
                            .font(.system(size: w >= 120 && h >= 64 ? 13 : 11, weight: .semibold))
                            .foregroundStyle(fg)
                            .lineLimit(1)
                            .truncationMode(.tail)
                        Spacer(minLength: 4)
                        if w >= 120 && h >= 64 && !item.isAggregate && !item.path.isEmpty {
                            Button {
                                actions.setStagePath(item.path)
                            } label: {
                                Image(systemName: item.inCollector ? "checkmark.circle.fill" : "plus.circle")
                                    .font(.system(size: 13))
                                    .foregroundStyle(item.isRustTarget ? .white : (item.inCollector ? crimsonColor : theme.textSecondary))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(Text(verbatim: item.inCollector ? props.unstagedHint : props.stageHint))
                        }
                    }
                    if w >= 66 && h >= 42 {
                        Text(verbatim: item.sizeLabel)
                            .font(.system(size: w >= 120 && h >= 64 ? 14 : 11, weight: .bold).monospacedDigit())
                            .foregroundStyle(fg)
                            .lineLimit(1)
                    }
                    if w >= 120 && h >= 64 {
                        Spacer(minLength: 0)
                        HStack(spacing: 6) {
                            if item.isRustTarget {
                                Text(verbatim: props.rustBadge)
                                    .font(.system(size: 10, weight: .semibold))
                                    .foregroundStyle(.white)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(Capsule().fill(Color.white.opacity(0.22)))
                            }
                            Spacer(minLength: 0)
                            Text(verbatim: item.shareLabel)
                                .font(.system(size: 11).monospacedDigit())
                                .foregroundStyle(fgSub)
                        }
                    }
                }
                .padding(.leading, item.isRustTarget ? 10 : 12)
                .padding(.trailing, 8)
                .padding(.vertical, h >= 44 ? 8 : 4)
            }
        }
        .overlay {
            if item.inCollector {
                shape.stroke(item.isRustTarget ? Color.white : crimsonColor, style: StrokeStyle(lineWidth: 2, dash: [5, 3]))
            } else if isHovered {
                shape.stroke(item.isRustTarget ? Color.white : theme.textPrimary.opacity(0.55), lineWidth: 1.5)
            }
        }
        .frame(width: w, height: h)
        .contentShape(Rectangle())
        .onHover { inside in
            localHoveredStageId = inside ? item.id : ""
            let nextPath = inside ? item.path : ""
            if props.hoveredPath != nextPath {
                actions.setHoveredPath(nextPath)
            }
        }
        .onTapGesture {
            guard !item.path.isEmpty else { return }
            if item.isDir {
                actions.setNavigatePath(item.path)
            } else {
                actions.setStagePath(item.path)
            }
        }
    }

    @ViewBuilder
    private func sunburstStage(
        arcs: [OrbitalArcModel],
        activeArc: OrbitalArcModel?,
        compact: Bool
    ) -> some View {
        GeometryReader { geo in
            let w = geo.size.width
            let h = geo.size.height
            let center = CGPoint(x: w * 0.5, y: h * 0.5)
            let maxR = max(110, min(w, h) * (compact ? 0.45 : 0.44))
            let radii = computeRadii(maxR: maxR)

            ZStack {
                if arcs.isEmpty {
                    Circle()
                        .stroke(theme.border, lineWidth: 1)
                        .frame(width: radii.centerR * 2.4, height: radii.centerR * 2.4)
                } else {
                    Canvas { context, _ in
                        let hasFocus = activeArc != nil
                        for arc in arcs {
                            guard arc.depth >= 1 && arc.depth <= radii.bands.count else { continue }
                            let band = radii.bands[arc.depth - 1]
                            let isFocused = activeArc?.id == arc.id
                            let outer = isFocused ? band.1 + 4 : band.1
                            let path = ringSectorPath(
                                center: center,
                                rIn: band.0,
                                rOut: outer,
                                startDeg: arc.startDeg,
                                endDeg: arc.endDeg
                            )
                            let hex = theme.dark ? arc.colorDark : arc.colorLight
                            let baseColor = parseOrbitalHex(hex)
                            let opacity: Double = hasFocus ? (isFocused ? 1.0 : 0.58) : 1.0

                            context.fill(path, with: .color(baseColor.opacity(opacity)))
                            context.stroke(
                                path,
                                with: .color(stageBackground),
                                lineWidth: compact ? 1.2 : 1.6
                            )

                            if arc.inCollector {
                                context.stroke(
                                    path,
                                    with: .color(Color.white.opacity(0.85)),
                                    style: StrokeStyle(lineWidth: 2, dash: [4, 3])
                                )
                            }

                            // Draw crisp labels inside Ring 1 sectors when radial band & arc span allow
                            if arc.depth == 1 {
                                let span = arc.endDeg - arc.startDeg
                                let bandThickness = band.1 - band.0
                                let narrowBand = compact || bandThickness < 52
                                let canTwoLine = !compact && span >= 44 && bandThickness >= 42
                                let canOneLine = span >= 26 && bandThickness >= 26
                                if canTwoLine || canOneLine {
                                    let midDeg = (arc.startDeg + arc.endDeg) * 0.5
                                    let rMid = (band.0 + band.1) * 0.5
                                    let pos = polarPoint(center: center, radius: rMid, angleDeg: midDeg)
                                    let cleanName = arc.name.hasSuffix("/") ? String(arc.name.dropLast()) : arc.name
                                    let maxLen = span >= 68 ? 14 : (span >= 42 ? 10 : 7)
                                    let trimmed = cleanName.count > maxLen
                                        ? String(cleanName.prefix(maxLen - 1)) + "…" // bern-ignore-l10n
                                        : cleanName

                                    let nameFontSize: CGFloat = narrowBand ? 11 : 12
                                    let nameText = Text(verbatim: trimmed)
                                        .font(.system(size: nameFontSize, weight: .semibold))
                                        .foregroundColor(.white)
                                    context.draw(
                                        nameText,
                                        at: CGPoint(x: pos.x, y: canTwoLine ? pos.y - 6 : pos.y),
                                        anchor: .center
                                    )
                                    if canTwoLine {
                                        let sizeFontSize: CGFloat = narrowBand ? 10 : 11
                                        let sizeText = Text(verbatim: arc.sizeLabel)
                                            .font(.system(size: sizeFontSize, weight: .medium).monospacedDigit())
                                            .foregroundColor(.white.opacity(0.9))
                                        context.draw(
                                            sizeText,
                                            at: CGPoint(x: pos.x, y: pos.y + 7),
                                            anchor: .center
                                        )
                                    }
                                }
                            }
                        }
                    }
                    .contentShape(Rectangle())
                    #if os(macOS)
                    .onContinuousHover { phase in
                        switch phase {
                        case .active(let loc):
                            let hit = hitTestArc(point: loc, center: center, radii: radii, arcs: arcs)
                            centerHovered = hit.centerHit && props.canGoUp
                            if localHoveredArc?.id != hit.arc?.id {
                                localHoveredArc = hit.arc
                                let nextPath = hit.arc?.path ?? ""
                                if props.hoveredPath != nextPath {
                                    actions.setHoveredPath(nextPath)
                                }
                            }
                        case .ended:
                            centerHovered = false
                            localHoveredArc = nil
                            if !props.hoveredPath.isEmpty {
                                actions.setHoveredPath("")
                            }
                        }
                    }
                    #endif
                    .gesture(
                        SpatialTapGesture().onEnded { value in
                            let hit = hitTestArc(point: value.location, center: center, radii: radii, arcs: arcs)
                            if hit.centerHit {
                                if props.canGoUp {
                                    actions.goUp()
                                }
                                return
                            }
                            if let arc = hit.arc, !arc.path.isEmpty {
                                if arc.isDir {
                                    actions.setNavigatePath(arc.path)
                                } else {
                                    actions.setStagePath(arc.path)
                                }
                            }
                        }
                    )
                }

                // Center Disk
                centerDiskView(diameter: radii.centerR * 2.0, activeArc: activeArc, arcsEmpty: arcs.isEmpty, compact: compact)
                    .position(center)
            }
        }
    }

    @ViewBuilder
    private func centerDiskView(
        diameter: CGFloat,
        activeArc: OrbitalArcModel?,
        arcsEmpty: Bool,
        compact: Bool
    ) -> some View {
        let title = activeArc.map { $0.name.hasSuffix("/") ? String($0.name.dropLast()) : $0.name }
            ?? (arcsEmpty ? props.emptyLabel : props.rootName)
        let size = activeArc?.sizeLabel ?? props.rootSize
        let sub = activeArc?.shareLabel ?? (props.canGoUp ? props.backHint : "")

        Button {
            if props.canGoUp {
                actions.goUp()
            }
        } label: {
            ZStack {
                Circle()
                    .fill(wellBackground)
                    .shadow(color: Color.black.opacity(theme.dark ? 0.32 : 0.08), radius: 10, y: 3)
                Circle()
                    .stroke(centerHovered ? crimsonColor : theme.border, lineWidth: centerHovered ? 1.5 : 1)

                VStack(spacing: compact ? 2 : 3) {
                    if props.canGoUp && activeArc == nil {
                        Image(systemName: "arrow.uturn.backward")
                            .font(.system(size: compact ? 10 : 12, weight: .semibold))
                            .foregroundStyle(theme.textSecondary)
                    }
                    Text(verbatim: title)
                        .font(.system(size: compact ? 11 : 13, weight: .medium))
                        .foregroundStyle(theme.textSecondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text(verbatim: size)
                        .font(.system(size: compact ? 14 : 20, weight: .bold).monospacedDigit())
                        .foregroundStyle(activeArc?.isRustTarget == true ? crimsonColor : theme.textPrimary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                    if !sub.isEmpty {
                        Text(verbatim: sub)
                            .font(.system(size: compact ? 10 : 11).monospacedDigit())
                            .foregroundStyle(theme.textSecondary)
                            .lineLimit(1)
                    }
                }
                .padding(.horizontal, compact ? 8 : 12)
            }
            .frame(width: diameter, height: diameter)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: title))
    }

    private var desktopDropWell: some View {
        HStack(spacing: 10) {
            Button {
                actions.openWell()
            } label: {
                ZStack {
                    Circle()
                        .fill(wellBackground)
                        .shadow(color: Color.black.opacity(theme.dark ? 0.38 : 0.10), radius: 12, y: 4)
                    Circle()
                        .stroke(theme.border, style: StrokeStyle(lineWidth: 2.5, dash: [4, 4]))
                        .padding(3)
                    Circle()
                        .trim(from: 0, to: CGFloat(max(0, min(1, props.collectorRatio))))
                        .stroke(crimsonColor, style: StrokeStyle(lineWidth: 3.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .padding(3)

                    VStack(spacing: 2) {
                        Image(systemName: "trash")
                            .font(.system(size: 14, weight: .medium))
                            .foregroundStyle(props.collectorCount > 0 ? crimsonColor : theme.textSecondary)
                        Text(verbatim: props.collectorSize)
                            .font(.system(size: 13, weight: .bold).monospacedDigit())
                            .foregroundStyle(theme.textPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.75)
                        Text(verbatim: "\(props.wellTitle) · \(props.collectorCount)") // bern-ignore-l10n
                            .font(.system(size: 11).monospacedDigit())
                            .foregroundStyle(theme.textSecondary)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 8)
                }
                .frame(width: 108, height: 108)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: props.wellTitle))

            if props.collectorCount > 0 {
                Button {
                    actions.cleanWell()
                } label: {
                    Text(verbatim: props.cleanLabel)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(Capsule().fill(crimsonColor))
                        .shadow(color: crimsonColor.opacity(0.32), radius: 8, y: 3)
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var compactWellBar: some View {
        HStack(spacing: 10) {
            Button {
                actions.openWell()
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "trash")
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(props.collectorCount > 0 ? crimsonColor : theme.textSecondary)
                    Text(verbatim: "\(props.wellTitle) · \(props.collectorCount)") // bern-ignore-l10n
                        .font(.system(size: 13, weight: .medium).monospacedDigit())
                        .foregroundStyle(theme.textSecondary)
                    Spacer()
                    Text(verbatim: props.collectorSize)
                        .font(.system(size: 14, weight: .bold).monospacedDigit())
                        .foregroundStyle(theme.textPrimary)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 10)
                .background(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(wellBackground)
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .stroke(theme.border, lineWidth: 1)
                        )
                )
            }
            .buttonStyle(.plain)

            if props.collectorCount > 0 {
                Button {
                    actions.cleanWell()
                } label: {
                    Text(verbatim: props.cleanLabel)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(crimsonColor))
                }
                .buttonStyle(.plain)
            }
        }
    }
}
