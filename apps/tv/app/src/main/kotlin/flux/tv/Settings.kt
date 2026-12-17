package flux.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.io.IOException
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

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
    val saves = remember { Mutex() }
    var switching by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf<String?>(null) }
    var user by remember { mutableStateOf(account.user) }
    var problem by remember { mutableStateOf<String?>(null) }
    // Shown at once, then saved; a refusal puts back what the account really holds.
    val save = { changed: User ->
        user = changed
        scope.launch {
            saves.withLock {
                try {
                    app.session.saveSubtitles(changed.mainSubtitles, changed.secondSubtitles, changed.subtitleSize)?.let(account.update)
                    problem = null
                } catch (e: IOException) {
                    if (user == changed) user = app.session.remembered ?: account.user
                    problem = "That was not saved. ${e.message.orEmpty()}"
                }
            }
        }
        Unit
    }

    if (switching) {
        CompositionLocalProvider(LocalScreen provides "accounts") { Accounts(account) { switching = false } }
        return
    }
    val sizes = mapOf("S" to "Small", "M" to "Medium", "L" to "Large")
    val field = editing
    if (field != null) {
        BackHandler { editing = null }
        val choices = if (field == "Size") {
            sizes.map { (size, name) -> Choice(name, size == user.subtitleSize) { save(user.copy(subtitleSize = size)); editing = null } }
        } else {
            val main = field == "Main line"
            val selected = if (main) user.mainSubtitles else user.secondSubtitles
            (listOf(null) + LANGUAGES).map { code ->
                Choice(code?.let(::langName) ?: "Off", code == selected) {
                    save(if (main) user.copy(mainSubtitles = code) else user.copy(secondSubtitles = code))
                    editing = null
                }
            }
        }
        Choices(field, choices)
        return
    }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Edge, end = Edge, top = 18.dp, bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(22.dp)) {
        item("subtitles") {
            Row(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Label("Subtitles", style = Type.Heading)
                    Label("Saved for ${user.name} on every device", color = Tokens.Muted, style = Type.Small, lines = 1)
                    listOf("Main line" to user.mainSubtitles?.let(::langName), "Second line" to user.secondSubtitles?.let(::langName),
                        "Size" to sizes[user.subtitleSize]).forEach { (name, value) ->
                        Line(name) {
                            Action("${value ?: "Off"}    ›", { editing = name }, Modifier.width(190.dp).focusKey(name))
                        }
                    }
                    problem?.let { Label(it, color = Tokens.Danger) }
                }
                Column(Modifier.weight(1.1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.fillMaxWidth().height(186.dp).background(Tokens.Panel, RoundedCornerShape(Tokens.RadiusCard)), contentAlignment = Alignment.Center) {
                        if (user.mainSubtitles == null && user.secondSubtitles == null) Label("Subtitles off", color = Tokens.Muted)
                        else Subtitles({ sample(user.mainSubtitles) }, { sample(user.secondSubtitles) }, user.subtitleSize, raised = false)
                    }
                    Label("Subtitle preview · ${sizes[user.subtitleSize]}", style = Type.Small, color = Tokens.Muted)
                }
            }
        }
        item("television") {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Label("This television", style = Type.Heading)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Action("Switch account", { switching = true }, Modifier.focusKey("switch", first = true))
                    Action("Sign out", account.signOut, Modifier.focusKey("sign-out"))
                    Action("Use another server", account.changeServer, Modifier.focusKey("server"))
                }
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
                var calm by remember { mutableStateOf(app.session.calm) }
                Line("Motion") {
                    listOf(false to "Full", true to "Reduced").forEach { (quiet, name) ->
                        Action(
                            name,
                            {
                                calm = quiet
                                app.session.calm = quiet
                                Motion.quiet = quiet
                            },
                            Modifier.focusKey("calm/$quiet"),
                            selected = calm == quiet,
                        )
                    }
                }
                Label("Signed in as ${user.name} on ${app.session.server.orEmpty()} · Flux ${BuildConfig.VERSION_NAME}", color = Tokens.Muted, style = Type.Small)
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

private fun sample(code: String?) = when (code) {
    "en" -> "The Dude abides."
    "fr" -> "Le Dude est toujours là."
    "ko" -> "듀드는 여전해."
    "it" -> "Il Drugo resiste."
    "es" -> "El Nota sigue aquí."
    "de" -> "Der Dude bleibt."
    "ja" -> "デュードは健在だ。"
    null -> ""
    else -> langName(code)
}
