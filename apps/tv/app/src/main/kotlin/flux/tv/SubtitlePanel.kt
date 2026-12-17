package flux.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import java.util.Locale

/** Integer tenths match the web step without accumulating rounding errors. */
class SubtitleLine(private val session: Session, video: Long, line: String, initial: String?) {
    private val key = "offset/${session.server}/$video/$line"
    var track by mutableStateOf(initial)
    var tenths by mutableIntStateOf(session.stored.getInt(key, 0))
        private set

    fun adjust(value: Int) {
        tenths = value
        session.stored.edit { if (value == 0) remove(key) else putInt(key, value) }
    }

    fun at(cues: List<Cue>, position: Double) = textAt(cues, position - tenths / 10.0)
}

private fun SubtitleTrack.label() = facts(langName(lang), title)

@Composable
fun SubtitlePanel(tracks: List<SubtitleTrack>, main: SubtitleLine, second: SubtitleLine, modifier: Modifier) {
    var choosing by remember { mutableStateOf(false) }
    var active by remember { mutableStateOf(main) }
    BackHandler(choosing) { choosing = false }
    if (choosing) {
        val choices = listOf(Choice("Off", active.track == null) { active.track = null; choosing = false }) +
            tracks.map { track -> Choice(track.label(), track.id == active.track) { active.track = track.id; choosing = false } }
        Choices(if (active == main) "Main line" else "Second line", choices)
        return
    }
    val target = remember { FocusRequester() }
    LaunchedEffect(Unit) { target.tryFocus() }
    Column(modifier.width(350.dp).fillMaxHeight().background(Tokens.Panel).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Label("Subtitles", style = Type.Heading)
        listOf("Main line" to main, "Second line" to second).forEach { (name, line) ->
            Label(name, style = Type.Title)
            val track = tracks.firstOrNull { it.id == line.track }
            val focus = if (line == active) Modifier.focusRequester(target) else Modifier
            Action(track?.label() ?: "Off", { active = line; choosing = true }, focus.fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Action("−", { line.adjust(line.tenths - 1) })
                val value = if (line.tenths == 0) "0.0 s" else "%+.1f s".format(Locale.ROOT, line.tenths / 10.0)
                Label(value, Modifier.weight(1f), style = Type.Title, color = Tokens.Accent, lines = 1)
                Action("+", { line.adjust(line.tenths + 1) })
                Action("Reset", { line.adjust(0) })
            }
            Label(when {
                line.tenths > 0 -> "Shown later"
                line.tenths < 0 -> "Shown earlier"
                else -> "Original timing"
            }, style = Type.Small, color = Tokens.Muted)
        }
    }
}
