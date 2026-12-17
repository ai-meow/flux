package flux.tv

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.unit.dp
import java.text.Normalizer

/** Build once with the library response, so a jump never scans the posters. */
class Wall<T>(cards: List<T>, title: (T) -> String) {
    val starts = mutableMapOf<Char, Int>()
    val items = buildList {
        cards.groupBy {
            val name = Normalizer.normalize(title(it).trimStart(), Normalizer.Form.NFD)
            name.firstOrNull()?.uppercaseChar()?.takeIf { c -> c in 'A'..'Z' } ?: '#'
        }.toSortedMap().forEach { (letter, group) ->
            starts[letter] = size
            addAll(group)
        }
    }
}

@Composable
fun Alphabet(starts: Map<Char, Int>, current: Int, enter: Boolean, entered: () -> Unit, jump: (Int) -> Unit) {
    val letters = remember(starts) { starts.keys.toList() }
    val selected = starts.entries.lastOrNull { it.value <= current }?.key
    val list = rememberLazyListState()
    val target = remember { FocusRequester() }
    LaunchedEffect(selected, enter) {
        if (selected == null) return@LaunchedEffect
        val index = letters.indexOf(selected)
        if (list.layoutInfo.visibleItemsInfo.none { it.index == index }) list.scrollToItem(index)
        if (enter) {
            target.tryFocus()
            entered()
        }
    }
    LazyColumn(Modifier.width(58.dp), list, contentPadding = PaddingValues(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        items(letters, key = { it.toString() }) { letter ->
            val go = { jump(starts.getValue(letter)) }
            val modifier = if (letter == selected) Modifier.focusRequester(target) else Modifier
            Action(letter.toString(), go, modifier.onPreviewKeyEvent {
                it.type == KeyEventType.KeyDown && it.key == Key.DirectionRight && true.also { go() }
            }, selected = letter == selected)
        }
    }
}
