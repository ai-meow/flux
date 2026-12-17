package flux.tv

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import java.io.IOException

/** The languages offered for subtitles, as in the web app's settings. */
/** The names of the settings share a column, so their choices line up. */
private val NAME = 104.dp

private val LANGUAGES = listOf("fr", "en", "ko", "it", "es", "de", "ja")

/**
 * What a viewer sets from the sofa: their subtitles, which follow the account
 * to every device, and which server and account this television uses.
 */
@Composable
fun Settings(account: Account) {
    val app = LocalApp.current
    val scope = rememberCoroutineScope()
    var user by remember { mutableStateOf(account.user) }
    var problem by remember { mutableStateOf<String?>(null) }
    // Shown at once, then saved; a refusal puts back what the account really holds.
    val save = { changed: User ->
        user = changed
        scope.launch {
            try {
                app.session.saveSubtitles(changed.mainSubtitles, changed.secondSubtitles, changed.subtitleSize)?.let(account.update)
                problem = null
            } catch (e: IOException) {
                user = account.user
                problem = "That was not saved. ${e.message.orEmpty()}"
            }
        }
        Unit
    }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Edge, end = Edge, top = 18.dp, bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(22.dp)) {
        item("subtitles") {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Label("Subtitles", style = Type.Heading)
                Label("Used on every film that has these languages, on all your devices.", color = Tokens.Muted, style = Type.Small)
                Languages("Main line", "main", user.mainSubtitles, first = true) { save(user.copy(mainSubtitles = it)) }
                Languages("Second line", "second", user.secondSubtitles) { save(user.copy(secondSubtitles = it)) }
                Line("Size") {
                    listOf("S" to "Small", "M" to "Medium", "L" to "Large").forEach { (size, name) ->
                        Action(name, { save(user.copy(subtitleSize = size)) }, Modifier.focusKey("size/$size"), selected = user.subtitleSize == size)
                    }
                }
                problem?.let { Label(it, color = Tokens.Danger) }
            }
        }
        item("television") {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Label("This television", style = Type.Heading)
                var keyboard by remember { mutableStateOf(app.session.keyboard) }
                Line("Keyboard") {
                    listOf(null to "As the television's language", "azerty" to "AZERTY", "qwerty" to "QWERTY").forEach { (layout, name) ->
                        Action(
                            name,
                            {
                                keyboard = layout
                                app.session.keyboard = layout
                            },
                            Modifier.focusKey("keyboard/$layout"),
                            selected = keyboard == layout,
                        )
                    }
                }
                Label("Signed in as ${user.name} on ${app.session.server.orEmpty()} · Flux ${BuildConfig.VERSION_NAME}", color = Tokens.Muted, style = Type.Small)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Action("Sign out", account.signOut, Modifier.focusKey("sign-out"))
                    Action("Use another server", account.changeServer, Modifier.focusKey("server"))
                }
            }
        }
    }
}

@Composable
private fun Line(name: String, content: @Composable () -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        Label(name, Modifier.width(NAME), color = Tokens.Soft)
        content()
    }
}

@Composable
private fun Languages(name: String, key: String, chosen: String?, first: Boolean = false, choose: (String?) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        Label(name, Modifier.width(NAME), color = Tokens.Soft)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            item("off") { Action("Off", { choose(null) }, Modifier.focusKey("$key/off", first), selected = chosen == null) }
            items(LANGUAGES, key = { it }) { code -> Action(langName(code), { choose(code) }, Modifier.focusKey("$key/$code"), selected = chosen == code) }
        }
    }
}
