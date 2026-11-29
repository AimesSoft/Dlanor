import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import org.json.JSONArray
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

private data class StageItem(
    val id: String,
    val name: String,
    val path: String,
    val sizeBytes: Long,
    val sizeLabel: String,
    val share: Double,
    val shareLabel: String,
    val colorLight: String,
    val colorDark: String,
    val tileLight: String,
    val tileDark: String,
    val isDir: Boolean,
    val isRustTarget: Boolean,
    val isAggregate: Boolean,
    val inCollector: Boolean,
)

private data class ComposeRect(
    val left: Float,
    val top: Float,
    val width: Float,
    val height: Float,
)

private fun parseStageItems(json: String): List<StageItem> {
    return try {
        val arr = JSONArray(json)
        val list = ArrayList<StageItem>(arr.length())
        for (i in 0 until arr.length()) {
            val obj = arr.getJSONObject(i)
            list.add(
                StageItem(
                    id = obj.optString("id"),
                    name = obj.optString("name"),
                    path = obj.optString("path"),
                    sizeBytes = obj.optLong("sizeBytes", 0L),
                    sizeLabel = obj.optString("sizeLabel"),
                    share = obj.optDouble("share", 0.0),
                    shareLabel = obj.optString("shareLabel"),
                    colorLight = obj.optString("colorLight", "#4F6F88"),
                    colorDark = obj.optString("colorDark", "#486880"),
                    tileLight = obj.optString("tileLight", "#DCE5EE"),
                    tileDark = obj.optString("tileDark", "#222E3B"),
                    isDir = obj.optBoolean("isDir", false),
                    isRustTarget = obj.optBoolean("isRustTarget", false),
                    isAggregate = obj.optBoolean("isAggregate", false),
                    inCollector = obj.optBoolean("inCollector", false),
                )
            )
        }
        list
    } catch (_: Exception) {
        emptyList()
    }
}

private fun worstRatio(row: List<Double>, shortSide: Double): Double {
    if (row.isEmpty() || shortSide <= 0.0) return Double.POSITIVE_INFINITY
    val sum = row.sum()
    val maxV = row.maxOrNull() ?: 0.0
    val minV = row.minOrNull() ?: 0.0
    if (sum <= 0.0 || minV <= 0.0) return Double.POSITIVE_INFINITY
    val s2 = sum * sum
    val w2 = shortSide * shortSide
    return max((w2 * maxV) / s2, s2 / (w2 * minV))
}

private fun squarify(items: List<StageItem>, totalW: Float, totalH: Float, gap: Float): List<Pair<StageItem, ComposeRect>> {
    if (items.isEmpty() || totalW <= 8f || totalH <= 8f) return emptyList()
    val totalBytes = items.sumOf { it.sizeBytes.toDouble() }
    if (totalBytes <= 0.0) return emptyList()
    val totalArea = totalW.toDouble() * totalH.toDouble()
    val queue = items.map { it to max(1.0, (it.sizeBytes.toDouble() / totalBytes) * totalArea) }.toMutableList()
    val out = ArrayList<Pair<StageItem, ComposeRect>>()
    var rx = 0.0
    var ry = 0.0
    var rw = totalW.toDouble()
    var rh = totalH.toDouble()
    while (queue.isNotEmpty() && rw > 1.0 && rh > 1.0) {
        val shortSide = min(rw, rh)
        val row = mutableListOf(queue.removeAt(0))
        while (queue.isNotEmpty()) {
            val cand = row.map { it.second } + queue[0].second
            if (worstRatio(cand, shortSide) <= worstRatio(row.map { it.second }, shortSide)) {
                row.add(queue.removeAt(0))
            } else {
                break
            }
        }
        val rowSum = row.sumOf { it.second }
        if (rw >= rh) {
            val stripW = min(rw, rowSum / rh)
            var cy = ry
            for (i in row.indices) {
                val (item, area) = row[i]
                val h = if (i + 1 == row.size) max(0.0, ry + rh - cy) else min(ry + rh - cy, area / max(stripW, 1e-6))
                val l = (rx + gap * 0.5).toFloat()
                val t = (cy + gap * 0.5).toFloat()
                val w = max(0f, (stripW - gap).toFloat())
                val hh = max(0f, (h - gap).toFloat())
                if (w > 1f && hh > 1f) out.add(item to ComposeRect(l, t, w, hh))
                cy += h
            }
            rx += stripW
            rw = max(0.0, rw - stripW)
        } else {
            val stripH = min(rh, rowSum / rw)
            var cx = rx
            for (i in row.indices) {
                val (item, area) = row[i]
                val w = if (i + 1 == row.size) max(0.0, rx + rw - cx) else min(rx + rw - cx, area / max(stripH, 1e-6))
                val l = (cx + gap * 0.5).toFloat()
                val t = (ry + gap * 0.5).toFloat()
                val ww = max(0f, (w - gap).toFloat())
                val hh = max(0f, (stripH - gap).toFloat())
                if (ww > 1f && hh > 1f) out.add(item to ComposeRect(l, t, ww, hh))
                cx += w
            }
            ry += stripH
            rh = max(0.0, rh - stripH)
        }
    }
    return out
}

private data class OrbitalArcItem(
    val id: String,
    val name: String,
    val path: String,
    val sizeLabel: String,
    val shareLabel: String,
    val depth: Int,
    val startDeg: Double,
    val endDeg: Double,
    val colorLight: String,
    val colorDark: String,
    val isDir: Boolean,
    val isRustTarget: Boolean,
    val inCollector: Boolean,
)

private fun parseColorHex(hex: String): Color {
    val clean = hex.removePrefix("#")
    if (clean.length != 6) return Color.Gray
    val v = clean.toLongOrNull(16) ?: return Color.Gray
    val r = ((v shr 16) and 0xFF).toInt()
    val g = ((v shr 8) and 0xFF).toInt()
    val b = (v and 0xFF).toInt()
    return Color(r, g, b)
}

private fun parseArcs(json: String): List<OrbitalArcItem> {
    return try {
        val arr = JSONArray(json)
        val list = ArrayList<OrbitalArcItem>(arr.length())
        for (i in 0 until arr.length()) {
            val obj = arr.getJSONObject(i)
            list.add(
                OrbitalArcItem(
                    id = obj.optString("id"),
                    name = obj.optString("name"),
                    path = obj.optString("path"),
                    sizeLabel = obj.optString("sizeLabel"),
                    shareLabel = obj.optString("shareLabel"),
                    depth = obj.optInt("depth", 1),
                    startDeg = obj.optDouble("startDeg", 0.0),
                    endDeg = obj.optDouble("endDeg", 0.0),
                    colorLight = obj.optString("colorLight", "#4F6F88"),
                    colorDark = obj.optString("colorDark", "#486880"),
                    isDir = obj.optBoolean("isDir", false),
                    isRustTarget = obj.optBoolean("isRustTarget", false),
                    inCollector = obj.optBoolean("inCollector", false),
                )
            )
        }
        list
    } catch (_: Exception) {
        emptyList()
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val arcs = remember(props.arcsJson) { parseArcs(props.arcsJson) }
    val stageItems = remember(props.stageItemsJson) { parseStageItems(props.stageItemsJson) }
    val bgColor = if (theme.dark) Color(0xFF151619) else Color(0xFFF6F5F2)
    val cardColor = if (theme.dark) Color(0xFF1D1F24) else Color.White
    val crimson = Color(0xFFD1384B)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(bgColor)
            .padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (props.vizModeId == 1L) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(276.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = cardColor,
                    border = BorderStroke(1.dp, theme.border),
                ) {
                    Column(
                        modifier = Modifier.padding(10.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(props.compositionTitle, fontSize = 12.sp, color = theme.textSecondary)
                            Text("${props.rootName} · ${props.rootSize}", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = theme.textPrimary) // bern-ignore-l10n
                        }
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(10.dp)
                                .clip(RoundedCornerShape(5.dp)),
                        ) {
                            for (item in stageItems.take(8)) {
                                val weight = item.share.toFloat().coerceAtLeast(0.02f)
                                val segColor = parseColorHex(if (theme.dark) item.colorDark else item.colorLight)
                                Box(
                                    modifier = Modifier
                                        .weight(weight)
                                        .height(10.dp)
                                        .background(segColor)
                                )
                            }
                        }
                    }
                }
                for (item in stageItems.take(16)) {
                    val barColor = parseColorHex(if (theme.dark) item.colorDark else item.colorLight)
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = item.path.isNotEmpty()) {
                                if (item.isDir) actions.setNavigatePath(item.path) else actions.setStagePath(item.path)
                            },
                        shape = RoundedCornerShape(8.dp),
                        color = cardColor,
                        border = BorderStroke(1.dp, theme.border),
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Box(modifier = Modifier.size(8.dp).clip(CircleShape).background(barColor))
                                Text(
                                    text = item.name,
                                    fontSize = 13.sp,
                                    color = theme.textPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                                Text(
                                    text = "${item.sizeLabel} · ${item.shareLabel}", // bern-ignore-l10n
                                    fontSize = 12.sp,
                                    color = theme.textSecondary,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(8.dp)
                                    .clip(RoundedCornerShape(4.dp))
                                    .background(theme.border.copy(alpha = 0.25f)),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth(item.share.toFloat().coerceIn(0.02f, 1f))
                                        .height(8.dp)
                                        .clip(RoundedCornerShape(4.dp))
                                        .background(barColor)
                                )
                            }
                        }
                    }
                }
            }
        } else if (props.vizModeId == 2L) {
            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(276.dp),
            ) {
                val rects = remember(stageItems, maxWidth, maxHeight) {
                    squarify(stageItems.take(14), maxWidth.value, maxHeight.value, 4f)
                }
                for ((item, rect) in rects) {
                    val fillColor = parseColorHex(if (theme.dark) item.tileDark else item.tileLight)
                    val fgColor = if (item.isRustTarget) Color.White else theme.textPrimary
                    Surface(
                        modifier = Modifier
                            .offset(x = rect.left.dp, y = rect.top.dp)
                            .width(rect.width.dp)
                            .height(rect.height.dp)
                            .clickable(enabled = item.path.isNotEmpty()) {
                                if (item.isDir) actions.setNavigatePath(item.path) else actions.setStagePath(item.path)
                            },
                        shape = RoundedCornerShape(6.dp),
                        color = fillColor,
                        border = if (item.inCollector) BorderStroke(1.5.dp, crimson) else null,
                    ) {
                        if (rect.width >= 44f && rect.height >= 26f) {
                            Column(modifier = Modifier.padding(6.dp)) {
                                Text(
                                    text = item.name,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = fgColor,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (rect.width >= 68f && rect.height >= 44f) {
                                    Text(
                                        text = item.sizeLabel,
                                        fontSize = 11.sp,
                                        color = fgColor,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        } else {
            BoxWithConstraints(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(276.dp),
                contentAlignment = Alignment.Center,
            ) {
                val sidePx = min(constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
                val maxR = sidePx * 0.46f
                val centerR = maxR * 0.33f
                val ringW1 = maxR * 0.22f
                val ringW2 = maxR * 0.19f
                val ringW3 = maxR * 0.16f
                val gap = 4f
                val r1Mid = centerR + gap + ringW1 * 0.5f
                val r2Mid = centerR + gap + ringW1 + gap + ringW2 * 0.5f
                val r3Mid = centerR + gap + ringW1 + gap + ringW2 + gap + ringW3 * 0.5f

                Canvas(
                    modifier = Modifier
                        .fillMaxSize()
                        .pointerInput(arcs, props.canGoUp) {
                            detectTapGestures { offset ->
                                val cx = size.width / 2f
                                val cy = size.height / 2f
                                val dx = offset.x - cx
                                val dy = offset.y - cy
                                val dist = hypot(dx, dy)
                                if (dist <= centerR) {
                                    if (props.canGoUp) actions.goUp()
                                    return@detectTapGestures
                                }
                                val depth = when {
                                    dist >= centerR + gap && dist <= centerR + gap + ringW1 -> 1
                                    dist > centerR + gap + ringW1 && dist <= centerR + gap * 2 + ringW1 + ringW2 -> 2
                                    dist > centerR + gap * 2 + ringW1 + ringW2 && dist <= maxR + 6f -> 3
                                    else -> 0
                                }
                                if (depth == 0) return@detectTapGestures
                                var deg = atan2(dy.toDouble(), dx.toDouble()) * 180.0 / PI + 90.0
                                if (deg < 0) deg += 360.0
                                if (deg >= 360.0) deg -= 360.0
                                val hit = arcs.firstOrNull {
                                    it.depth == depth && deg >= it.startDeg && deg <= it.endDeg
                                }
                                if (hit != null && hit.path.isNotEmpty()) {
                                    if (hit.isDir) {
                                        actions.setNavigatePath(hit.path)
                                    } else {
                                        actions.setStagePath(hit.path)
                                    }
                                }
                            }
                        }
                ) {
                    val cx = size.width / 2f
                    val cy = size.height / 2f
                    for (arc in arcs) {
                        val (rMid, strokeW) = when (arc.depth) {
                            1 -> r1Mid to ringW1
                            2 -> r2Mid to ringW2
                            else -> r3Mid to ringW3
                        }
                        val sweep = (arc.endDeg - arc.startDeg).toFloat().coerceAtMost(359.9f)
                        if (sweep <= 0.3f) continue
                        val color = parseColorHex(if (theme.dark) arc.colorDark else arc.colorLight)
                        drawArc(
                            color = color,
                            startAngle = (arc.startDeg - 90.0).toFloat(),
                            sweepAngle = sweep,
                            useCenter = false,
                            topLeft = Offset(cx - rMid, cy - rMid),
                            size = Size(rMid * 2f, rMid * 2f),
                            style = Stroke(width = strokeW, cap = StrokeCap.Butt),
                        )
                    }
                }

                Surface(
                    modifier = Modifier
                        .size(96.dp)
                        .clip(CircleShape)
                        .clickable(enabled = props.canGoUp) { actions.goUp() },
                    shape = CircleShape,
                    color = cardColor,
                    border = BorderStroke(1.dp, theme.border),
                    shadowElevation = 2.dp,
                ) {
                    Column(
                        modifier = Modifier.padding(8.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        if (props.canGoUp) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Filled.ArrowBack,
                                contentDescription = props.backHint,
                                modifier = Modifier.size(14.dp),
                                tint = theme.textSecondary,
                            )
                        }
                        Text(
                            text = if (arcs.isEmpty()) props.emptyLabel else props.rootName,
                            fontSize = 11.sp,
                            color = theme.textSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = props.rootSize,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                            color = theme.textPrimary,
                            maxLines = 1,
                        )
                    }
                }
            }
        }

        // Compact Drop Well bar
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Surface(
                modifier = Modifier
                    .weight(1f)
                    .clickable { actions.openWell() },
                shape = RoundedCornerShape(12.dp),
                color = cardColor,
                border = BorderStroke(1.dp, theme.border),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Filled.Delete,
                        contentDescription = props.wellTitle,
                        modifier = Modifier.size(18.dp),
                        tint = if (props.collectorCount > 0) crimson else theme.textSecondary,
                    )
                    Text(
                        text = "${props.wellTitle} · ${props.collectorCount}", // bern-ignore-l10n
                        style = MaterialTheme.typography.bodyMedium,
                        color = theme.textSecondary,
                    )
                    Spacer(Modifier.weight(1f))
                    Text(
                        text = props.collectorSize,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Bold,
                        color = theme.textPrimary,
                    )
                }
            }
            if (props.collectorCount > 0) {
                Button(
                    onClick = actions.cleanWell,
                    colors = ButtonDefaults.buttonColors(containerColor = crimson),
                    shape = RoundedCornerShape(12.dp),
                ) {
                    Text(props.cleanLabel, color = Color.White)
                }
            }
        }
    }
}
