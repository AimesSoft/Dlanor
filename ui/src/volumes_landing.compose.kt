import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Search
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

private data class LandingVol(
    val id: String,
    val name: String,
    val path: String,
    val usedLabel: String,
    val totalLabel: String,
    val freeLabel: String,
    val usedPercentLabel: String,
    val usedRatio: Double,
)

private data class LandingShortcut(
    val id: String,
    val name: String,
    val path: String,
    val displayPath: String,
)

private data class LandingData(
    val volumes: List<LandingVol>,
    val shortcuts: List<LandingShortcut>,
    val devScanned: Boolean,
    val devTotalLabel: String,
)

private fun parseLandingData(json: String): LandingData {
    return try {
        val root = JSONObject(json)
        val volsArr = root.optJSONArray("volumes")
        val vols = ArrayList<LandingVol>()
        if (volsArr != null) {
            for (i in 0 until volsArr.length()) {
                val o = volsArr.getJSONObject(i)
                vols.add(
                    LandingVol(
                        id = o.optString("id"),
                        name = o.optString("name"),
                        path = o.optString("path"),
                        usedLabel = o.optString("usedLabel"),
                        totalLabel = o.optString("totalLabel"),
                        freeLabel = o.optString("freeLabel"),
                        usedPercentLabel = o.optString("usedPercentLabel"),
                        usedRatio = o.optDouble("usedRatio", 0.0),
                    )
                )
            }
        }
        val scArr = root.optJSONArray("shortcuts")
        val shortcuts = ArrayList<LandingShortcut>()
        if (scArr != null) {
            for (i in 0 until scArr.length()) {
                val o = scArr.getJSONObject(i)
                shortcuts.add(
                    LandingShortcut(
                        id = o.optString("id"),
                        name = o.optString("name"),
                        path = o.optString("path"),
                        displayPath = o.optString("displayPath"),
                    )
                )
            }
        }
        val devObj = root.optJSONObject("devSummary")
        LandingData(
            volumes = vols,
            shortcuts = shortcuts,
            devScanned = devObj?.optBoolean("scanned", false) ?: false,
            devTotalLabel = devObj?.optString("totalLabel", "") ?: "",
        )
    } catch (_: Exception) {
        LandingData(emptyList(), emptyList(), false, "")
    }
}

@Composable
fun NativeContent(props: Props, actions: Actions, theme: Theme) {
    val data = remember(props.landingJson) { parseLandingData(props.landingJson) }
    val bgColor = if (theme.dark) Color(0xFF151619) else Color(0xFFF6F5F1)
    val cardColor = if (theme.dark) Color(0xFF1D1F24) else Color.White
    val rowColor = if (theme.dark) Color(0xFF25272D) else Color(0xFFF7F6F2)
    val steel = if (theme.dark) Color(0xFF597D99) else Color(0xFF4F6F88)
    val crimson = Color(0xFFD1384B)
    val primaryBlue = Color(0xFF1975F2)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(bgColor)
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        val primary = data.volumes.firstOrNull()
        if (primary != null) {
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = cardColor,
                border = BorderStroke(1.dp, theme.border),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        Box(
                            modifier = Modifier.size(116.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Canvas(modifier = Modifier.fillMaxSize().padding(6.dp)) {
                                drawArc(
                                    color = theme.border.copy(alpha = 0.4f),
                                    startAngle = -90f,
                                    sweepAngle = 360f,
                                    useCenter = false,
                                    style = Stroke(width = 11.dp.toPx(), cap = StrokeCap.Butt),
                                )
                                drawArc(
                                    color = steel,
                                    startAngle = -90f,
                                    sweepAngle = (primary.usedRatio.coerceIn(0.0, 1.0) * 360.0).toFloat(),
                                    useCenter = false,
                                    style = Stroke(width = 11.dp.toPx(), cap = StrokeCap.Butt),
                                )
                            }
                            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                Text(
                                    text = primary.freeLabel,
                                    fontSize = 15.sp,
                                    fontWeight = FontWeight.Bold,
                                    color = theme.textPrimary,
                                    maxLines = 1,
                                )
                                Text(
                                    text = props.freeSpaceLabel,
                                    fontSize = 10.sp,
                                    color = theme.textSecondary,
                                    maxLines = 1,
                                )
                            }
                        }

                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                text = primary.name,
                                fontSize = 18.sp,
                                fontWeight = FontWeight.Bold,
                                color = theme.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "${props.usedLabel} ${primary.usedPercentLabel}", // bern-ignore-l10n
                                fontSize = 12.sp,
                                color = theme.textSecondary,
                            )
                            Text(
                                text = "${primary.usedLabel} / ${primary.totalLabel}", // bern-ignore-l10n
                                fontSize = 12.sp,
                                color = theme.textSecondary,
                            )
                        }
                    }

                    Button(
                        onClick = { actions.setScanTargetPath(primary.path) },
                        modifier = Modifier.fillMaxWidth(),
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(containerColor = primaryBlue),
                    ) {
                        Icon(
                            imageVector = Icons.Filled.Search,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                            tint = Color.White,
                        )
                        Spacer(Modifier.size(6.dp))
                        Text("${props.scanPrefix} ${primary.name}", color = Color.White) // bern-ignore-l10n
                    }
                }
            }
        }

        if (data.shortcuts.isNotEmpty()) {
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = cardColor,
                border = BorderStroke(1.dp, theme.border),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = props.shortcutsTitle,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = theme.textPrimary,
                    )
                    for (item in data.shortcuts) {
                        Surface(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { actions.setScanTargetPath(item.path) },
                            shape = RoundedCornerShape(12.dp),
                            color = rowColor,
                            border = BorderStroke(1.dp, theme.border),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Filled.Folder,
                                    contentDescription = null,
                                    modifier = Modifier.size(18.dp),
                                    tint = theme.textSecondary,
                                )
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(item.name, fontSize = 13.sp, fontWeight = FontWeight.Medium, color = theme.textPrimary)
                                    Text(item.displayPath, fontSize = 11.sp, color = theme.textSecondary, maxLines = 1)
                                }
                                Icon(
                                    imageVector = Icons.AutoMirrored.Filled.KeyboardArrowRight,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                    tint = theme.textSecondary,
                                )
                            }
                        }
                    }
                }
            }
        }

        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .clickable { actions.quickDevClean() },
            shape = RoundedCornerShape(16.dp),
            color = crimson.copy(alpha = if (theme.dark) 0.16f else 0.08f),
            border = BorderStroke(1.dp, crimson.copy(alpha = 0.3f)),
        ) {
            Row(
                modifier = Modifier.padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(crimson),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Filled.Build,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                        tint = Color.White,
                    )
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(props.devCleanTitle, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = theme.textPrimary)
                    Text(props.devCleanSub, fontSize = 11.sp, color = theme.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(
                    text = if (data.devScanned) data.devTotalLabel else props.devCleanUnscanned,
                    style = MaterialTheme.typography.labelMedium,
                    color = crimson,
                )
            }
        }
    }
}
