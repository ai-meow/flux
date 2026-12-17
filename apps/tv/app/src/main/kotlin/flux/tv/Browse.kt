package flux.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import android.content.ActivityNotFoundException
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.layout.RowScope
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.Locale

/** Kept clear of the screen's edges, which some televisions cut off. */
val Edge = 48.dp

private const val COLUMNS = 8

private enum class Tab(val title: String) { Home("Home"), Films("Films"), Shows("Shows"), Search("Search"), Settings("Settings") }

/** The way in: what to resume and what is new, the whole library by kind, and a search. */
@Composable
fun Browse(account: Account, open: (Screen) -> Unit) {
    var tab by rememberSaveable { mutableStateOf(if (account.switched) Tab.Settings else Tab.Home) }
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Edge).padding(top = 24.dp, bottom = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Label("Flux", Modifier.padding(end = 18.dp), style = Type.Heading, color = Tokens.Accent)
            Tab.entries.forEach {
                if (it == Tab.Settings) {
                    Spacer(Modifier.weight(1f))
                    TimeOfDay(Modifier.padding(end = 10.dp))
                }
                val icon = when (it) {
                    Tab.Search -> Icons.Search
                    Tab.Settings -> Icons.Settings
                    else -> null
                }
                // The way to the settings carries the name of whoever is signed in.
                Action(if (it == Tab.Settings) account.user.name else it.title, { tab = it }, icon = icon, selected = it == tab)
            }
        }
        // Each tab remembers its own place for the remote.
        CompositionLocalProvider(LocalScreen provides "${LocalScreen.current}/$tab") {
            when (tab) {
                Tab.Home -> Loaded("home", { it.home() }) { HomeRows(it, open) }
                Tab.Films -> Loaded("movies", { it.movies() }) { wall -> PosterGrid(wall.items, emptyList(), open, starts = wall.starts) }
                Tab.Shows -> Loaded("shows", { it.shows() }) { wall -> PosterGrid(emptyList(), wall.items, open, starts = wall.starts) }
                Tab.Search -> Search(open)
                Tab.Settings -> Settings(account)
            }
        }
    }
}

@Composable
private fun HomeRows(home: Home, open: (Screen) -> Unit) {
    val app = LocalApp.current
    val scope = rememberCoroutineScope()
    val resume: (WatchItem) -> Unit = { item ->
        if (item.movie) {
            open(Screen.Play(listOf(Playable(item.videoId, item.title))))
        } else {
            // An episode plays on into the ones after it, so the show's list is needed first.
            scope.launch {
                val queue = try {
                    episodeQueue(app.session.show(item.id))
                } catch (_: IOException) {
                    null
                }
                val index = queue?.indexOfFirst { it.videoId == item.videoId } ?: -1
                open(if (queue != null && index >= 0) Screen.Play(queue, index) else Screen.Play(listOf(Playable(item.videoId, item.title, item.detail))))
            }
        }
    }
    // The remote starts on the first card of the first row.
    val firstRow = if (home.resume.isNotEmpty()) "resume" else home.rows.firstOrNull()?.id
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 10.dp, bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (home.resume.isNotEmpty()) {
            item("resume", contentType = "resume") {
                Shelf("Continue watching") {
                    items(home.resume, key = { it.videoId }, contentType = { "resume" }) { item ->
                        Pressable({ resume(item) }, Modifier.width(478.dp).focusKey("resume/${item.videoId}", first = home.resume.first() == item), lift = 1.025f) {
                            Row(Modifier.fillMaxWidth().background(Tokens.Panel), verticalAlignment = Alignment.CenterVertically) {
                                Box(Modifier.width(174.dp).height(96.dp)) {
                                    AsyncImage(app.session.server + item.image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                    ProgressLine(item.progress)
                                }
                                Column(Modifier.padding(horizontal = 16.dp)) {
                                    Label(item.title, style = Type.Heading, lines = 1)
                                    Label(item.detail, style = Type.Small, color = Tokens.Muted, lines = 1)
                                    Row(Modifier.padding(top = 5.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                                        Icon(Icons.Play, Tokens.Accent, 16.dp)
                                        val action = if (item.progress != null) "Resume" else if (item.movie) "Play" else "Play next episode"
                                        Label(action, style = Type.Title, color = Tokens.Accent)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        items(home.rows, key = { it.id }, contentType = { "shelf" }) { row ->
            val leads = row.id == firstRow
            Shelf(row.title) {
                // The row's name is part of each key: the same film can sit in two rows.
                items(row.films, key = { it.id }, contentType = { "poster" }) { film ->
                    FilmPoster(film, leads && row.films.first() == film, Modifier.width(111.dp), open, row.id)
                }
                items(row.shows, key = { it.id }, contentType = { "poster" }) { show ->
                    ShowPoster(show, leads && row.shows.first() == show, Modifier.width(111.dp), open, row.id)
                }
            }
        }
    }
}

/** A titled row that scrolls sideways. */
@Composable
private fun Shelf(title: String, content: LazyListScope.() -> Unit) {
    Column {
        Label(title, Modifier.padding(horizontal = Edge), style = Type.Heading)
        // The padding leaves room for the focused card to grow without being cut.
        LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), content = content)
    }
}

/** Left at a row's start opens the index on a wall. Search keeps its wrapping rows. */
@Composable
private fun PosterGrid(films: List<MovieCard>, shows: List<ShowCard>, open: (Screen) -> Unit, columns: Int = COLUMNS, start: Dp = Edge, starts: Map<Char, Int> = emptyMap()) {
    val focus = LocalFocusManager.current
    // Posters carry no words, so the one under the remote is named above the wall.
    var spot by remember { mutableStateOf<Spot?>(null) }
    val grid = rememberLazyGridState()
    var current by remember { mutableIntStateOf(0) }
    var enter by remember { mutableStateOf(false) }
    var jump by remember { mutableStateOf<Int?>(null) }
    val target = remember { FocusRequester() }
    LaunchedEffect(jump) {
        val index = jump ?: return@LaunchedEffect
        grid.scrollToItem(index)
        target.tryFocus()
        jump = null
    }
    val last = films.size + shows.size - 1
    val wrap = { index: Int, name: Spot ->
        val modifier = if (jump == index) Modifier.focusRequester(target) else Modifier
        modifier.onFocusChanged {
            if (it.isFocused) {
                spot = name
                current = index
            }
        }.onPreviewKeyEvent { event ->
            when {
                event.type != KeyEventType.KeyDown -> false
                event.key == Key.DirectionRight && index % columns == columns - 1 && index < last -> focus.moveFocus(FocusDirection.Next)
                event.key == Key.DirectionLeft && index % columns == 0 && starts.isNotEmpty() -> true.also { enter = true }
                event.key == Key.DirectionLeft && index % columns == 0 && index > 0 -> focus.moveFocus(FocusDirection.Previous)
                else -> false
            }
        }
    }
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.padding(start = start, end = Edge).padding(top = 10.dp).height(54.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            val named = spot
            if (named == null) {
                Label(count(films.size, shows.size), style = Type.Heading, color = Tokens.Muted, lines = 1)
            } else {
                Label(named.title, style = Type.Heading, lines = 1)
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    if (named.scores.isNotEmpty()) Label(named.scores, style = Type.Small, color = Tokens.Accent, lines = 1)
                    Label(named.facts, style = Type.Small, color = Tokens.Soft, lines = 1)
                }
            }
        }
        Row {
            if (starts.isNotEmpty()) {
                Spacer(Modifier.width(Edge))
                Alphabet(starts, current, enter, { enter = false }) { jump = it }
            }
            LazyVerticalGrid(
                GridCells.Fixed(columns),
                Modifier.fillMaxSize(),
                state = grid,
                contentPadding = PaddingValues(start = if (starts.isEmpty()) start else 8.dp, end = Edge, top = 12.dp, bottom = 40.dp),
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                itemsIndexed(films, key = { _, film -> "film/${film.id}" }, contentType = { _, _ -> "poster" }) { index, film ->
                    FilmPoster(film, index == 0, wrap(index, film.spot()), open)
                }
                itemsIndexed(shows, key = { _, show -> "show/${show.id}" }, contentType = { _, _ -> "poster" }) { index, show ->
                    ShowPoster(show, films.isEmpty() && index == 0, wrap(films.size + index, show.spot()), open)
                }
            }
        }
    }
}

/** What the line above a wall of posters says about the one in focus. */
private data class Spot(val title: String, val scores: String, val facts: String)

private fun MovieCard.spot() = Spot(
    title,
    scores.joinToString("  ·  "),
    facts(year?.toString(), runtime(runtime), genres.take(2).joinToString(", "), resolution?.let(::resolution), sound),
)

private fun ShowCard.spot() = Spot(
    title,
    rating?.let { "%.1f".format(Locale.ROOT, it) }.orEmpty(),
    facts(
        year?.toString(),
        if (seasons == 1) "1 season" else "$seasons seasons",
        genres.take(2).joinToString(", "),
        network,
        if (started || watched > 0) "$watched of $episodeCount seen" else "$episodeCount episodes",
    ),
)

private fun count(films: Int, shows: Int) = listOfNotNull(
    films.takeIf { it > 0 }?.let { if (it == 1) "1 film" else "$it films" },
    shows.takeIf { it > 0 }?.let { if (it == 1) "1 show" else "$it shows" },
).joinToString(" · ")

@Composable
private fun FilmPoster(film: MovieCard, first: Boolean, modifier: Modifier, open: (Screen) -> Unit, row: String = "") {
    Poster("movie", film.id, film.title, film.seen, film.liked, first, modifier, row) { open(Screen.Film(film.id)) }
}

@Composable
private fun ShowPoster(show: ShowCard, first: Boolean, modifier: Modifier, open: (Screen) -> Unit, row: String = "") {
    Poster("show", show.id, show.title, show.seen, show.liked, first, modifier, row) { open(Screen.Series(show.id)) }
}

/** A film or show as its poster, with where the viewer stands in its corners. */
@Composable
private fun Poster(owner: String, id: Long, title: String, seen: Seen?, liked: Boolean, first: Boolean, modifier: Modifier, row: String, onClick: () -> Unit) {
    val app = LocalApp.current
    // The title is only set in type when there is no picture to carry it.
    var bare by remember { mutableStateOf(false) }
    Pressable(onClick, modifier.focusKey("$row/$owner/$id", first), Tokens.RadiusControl) {
        Box(Modifier.fillMaxWidth().aspectRatio(2f / 3f).background(Tokens.Panel)) {
            if (bare) Label(title, Modifier.align(Alignment.Center).padding(10.dp), style = Type.Small.copy(textAlign = TextAlign.Center), color = Tokens.Muted, lines = 4)
            AsyncImage(app.session.artwork(owner, id, "poster"), title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, onError = { bare = true })
            Marks(seen, liked)
        }
    }
}

/**
 * One box for titles, people and genres, with the answers beside it as it is typed.
 * The letters are the app's own, so they never cover the answers; a key listens
 * instead where the television can, and names from the library finish what was typed.
 */
@Composable
private fun Search(open: (Screen) -> Unit) {
    val app = LocalApp.current
    var typed by rememberSaveable { mutableStateOf("") }
    var found by remember { mutableStateOf<Pair<List<MovieCard>, List<ShowCard>>?>(null) }
    var names by remember { mutableStateOf(emptyList<String>()) }
    var problem by remember { mutableStateOf<String?>(null) }
    val asked = typed.trim()
    LaunchedEffect(asked) {
        if (asked.length < 2) {
            found = null
            names = emptyList()
            return@LaunchedEffect
        }
        // Wait for a pause in the typing: every letter on a remote takes a moment.
        delay(250)
        try {
            names = app.session.suggest(asked).filterNot { it.equals(asked, ignoreCase = true) }
            found = app.session.search(asked)
            problem = null
        } catch (e: IOException) {
            problem = e.message ?: "No answer from the server"
        }
    }

    // Speaking is handed to the television's own recogniser, when it has one.
    val context = LocalContext.current
    val speech = remember { Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM) }
    val listens = remember { speech.resolveActivity(context.packageManager) != null }
    val heard = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let { typed = it.lowercase() }
    }
    val listen = {
        try {
            heard.launch(speech)
        } catch (_: ActivityNotFoundException) {
            problem = "This television cannot listen"
        }
    }

    // A real keyboard, or a phone standing in for the remote, types straight in.
    val hardware = Modifier.onPreviewKeyEvent { event ->
        val letter = event.nativeKeyEvent.unicodeChar.toChar()
        when {
            event.type != KeyEventType.KeyDown -> false
            event.key == Key.Backspace -> true.also { typed = typed.dropLast(1) }
            letter.isLetterOrDigit() || (letter == ' ' && typed.isNotEmpty()) -> true.also { typed += letter.lowercase() }
            else -> false
        }
    }
    Row(Modifier.fillMaxSize().then(hardware)) {
        Column(Modifier.padding(start = Edge, top = 12.dp).width(KEYBOARD), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val shape = RoundedCornerShape(Tokens.RadiusControl)
            Row(
                Modifier.fillMaxWidth().background(Tokens.Panel, shape).border(2.dp, Tokens.LineStrong, shape).padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (typed.isEmpty()) {
                    Label("A title, an actor, a genre", style = Type.Title, color = Tokens.Muted, lines = 1)
                } else {
                    // The end of a long entry is the part being typed.
                    Label(typed.takeLast(30), style = Type.Title, lines = 1)
                    Box(Modifier.padding(start = 2.dp).width(2.dp).height(20.dp).background(Tokens.Accent))
                }
            }
            Keyboard(
                layout = app.session.keyboard ?: if (LocalConfiguration.current.locales[0].language == "fr") "azerty" else "qwerty",
                type = { typed += it },
                delete = { typed = typed.dropLast(1) },
                clear = { typed = "" },
                listen = listen.takeIf { listens },
            )
            problem?.let { Label(it, style = Type.Small, color = Tokens.Danger, lines = 3) }
        }
        Column(Modifier.weight(1f)) {
            if (names.isNotEmpty()) {
                LazyRow(contentPadding = PaddingValues(start = 28.dp, end = Edge, top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(names, key = { it }) { name -> Action(name, { typed = name.lowercase() }) }
                }
            }
            val answer = found
            when {
                answer == null -> Unit
                answer.first.isEmpty() && answer.second.isEmpty() -> Label("Nothing matches “$asked”", Modifier.padding(start = 28.dp, top = 24.dp), color = Tokens.Muted)
                else -> PosterGrid(answer.first, answer.second, open, columns = 4, start = 28.dp)
            }
        }
    }
}

private val KEYBOARD = 338.dp
private const val ACROSS = 10
private val LAYOUTS = mapOf(
    "azerty" to listOf("1234567890", "azertyuiop", "qsdfghjklm", "wxcvbn"),
    "qwerty" to listOf("1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"),
)

/** Digits and letters laid out as on the keyboards of the viewer's language, to walk with the remote. */
@Composable
private fun Keyboard(layout: String, type: (String) -> Unit, delete: () -> Unit, clear: () -> Unit, listen: (() -> Unit)?) {
    val rows = LAYOUTS.getValue(layout)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        rows.forEachIndexed { index, row ->
            val spare = (ACROSS - row.length).toFloat()
            val last = index == rows.lastIndex
            KeyRow { start, end ->
                // A shorter row sits in the middle, as on a keyboard; the last one ends with the key that deletes.
                if (spare > 0 && !last) Spacer(Modifier.weight(spare / 2))
                row.forEach { key ->
                    val edge = (if (key == row.first()) start else Modifier).then(if (key == row.last() && !last) end else Modifier)
                    Keycap(Modifier.weight(1f).then(edge).focusKey("key/$key", first = index == 1 && key == row.first()), key.toString()) { type(key.toString()) }
                }
                if (last) Keycap(Modifier.weight(spare).then(end).focusKey("key/delete"), icon = Icons.Delete, onClick = delete) else if (spare > 0) Spacer(Modifier.weight(spare / 2))
            }
        }
        KeyRow { start, end ->
            if (listen != null) Keycap(Modifier.weight(2f).then(start).focusKey("key/speak"), icon = Icons.Mic, onClick = listen)
            Keycap(Modifier.weight(5f).then(if (listen == null) start else Modifier).focusKey("key/space"), "space") { type(" ") }
            Keycap(Modifier.weight(3f).then(end).focusKey("key/clear"), "clear", onClick = clear)
        }
    }
}

/**
 * A row of keys. Left on its first key goes round to its last, given `start` and `end`
 * to mark them; right on the last is left alone, since the answers are that way.
 */
@Composable
private fun KeyRow(keys: @Composable RowScope.(start: Modifier, end: Modifier) -> Unit) {
    val last = remember { FocusRequester() }
    val start = Modifier.onPreviewKeyEvent { event ->
        event.type == KeyEventType.KeyDown && event.key == Key.DirectionLeft && last.requestFocus()
    }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { keys(start, Modifier.focusRequester(last)) }
}

@Composable
private fun Keycap(modifier: Modifier, text: String? = null, icon: ImageVector? = null, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val ink = if (focused) Tokens.Bg else Tokens.Text
    Box(
        modifier
            .height(38.dp)
            .clip(RoundedCornerShape(Tokens.RadiusControl))
            .background(if (focused) Tokens.Accent else Tokens.Raised)
            .clickable(interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) Icon(icon, ink, 20.dp)
        if (text != null) Label(text, style = if (text.length == 1) Type.Title else Type.Small, color = ink, lines = 1)
    }
}

/** Every episode of a show in order, as things to play one after the other. */
fun episodeQueue(show: ShowCard) = show.episodes.sortedWith(compareBy({ it.season }, { it.number })).map { Playable(it.videoId, show.title, it.label) }
