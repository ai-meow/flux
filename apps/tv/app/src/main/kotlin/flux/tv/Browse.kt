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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.Locale

/** Kept clear of the screen's edges, which some televisions cut off. */
val Edge = 48.dp

private const val COLUMNS = 7

private enum class Tab(val title: String) { Home("Home"), Films("Films"), Shows("Shows"), Search("Search"), Settings("Settings") }

/** The way in: what to resume and what is new, the whole library by kind, and a search. */
@Composable
fun Browse(account: Account, open: (Screen) -> Unit) {
    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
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
                Tab.Films -> Loaded("movies", { it.movies() }) { films -> PosterGrid(films, emptyList(), open) }
                Tab.Shows -> Loaded("shows", { it.shows() }) { shows -> PosterGrid(emptyList(), shows, open) }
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
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 10.dp, bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
        if (home.resume.isNotEmpty()) {
            item("resume", contentType = "resume") {
                Shelf("Continue watching") {
                    items(home.resume, key = { it.videoId }, contentType = { "resume" }) { item ->
                        Pressable({ resume(item) }, Modifier.width(212.dp).focusKey("resume/${item.videoId}", first = home.resume.first() == item)) {
                            Column {
                                Box(Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Tokens.Panel)) {
                                    AsyncImage(app.session.server + item.image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                    ProgressLine(item.progress)
                                }
                                Column(Modifier.fillMaxWidth().background(Tokens.Panel).padding(horizontal = 12.dp, vertical = 9.dp)) {
                                    Label(item.title, style = Type.Title, lines = 1)
                                    Label(item.detail, style = Type.Small, color = Tokens.Muted, lines = 1)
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
                    FilmPoster(film, leads && row.films.first() == film, Modifier.width(120.dp), open, row.id)
                }
                items(row.shows, key = { it.id }, contentType = { "poster" }) { show ->
                    ShowPoster(show, leads && row.shows.first() == show, Modifier.width(120.dp), open, row.id)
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

/**
 * Films then shows, as a wall of posters. Right at the end of a row goes on to
 * the start of the next one, and left at its start back to the end of the one
 * before, so the wall reads like a page.
 */
@Composable
private fun PosterGrid(films: List<MovieCard>, shows: List<ShowCard>, open: (Screen) -> Unit, columns: Int = COLUMNS, start: Dp = Edge) {
    val focus = LocalFocusManager.current
    // Posters carry no words, so the one under the remote is named above the wall.
    var spot by remember { mutableStateOf<Spot?>(null) }
    val show = { it: Spot -> Modifier.onFocusChanged { state -> if (state.isFocused) spot = it } }
    val last = films.size + shows.size - 1
    val wrap = { index: Int ->
        Modifier.onPreviewKeyEvent { event ->
            when {
                event.type != KeyEventType.KeyDown -> false
                event.key == Key.DirectionRight && index % columns == columns - 1 && index < last -> focus.moveFocus(FocusDirection.Next)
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
        LazyVerticalGrid(
            GridCells.Fixed(columns),
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = start, end = Edge, top = 12.dp, bottom = 40.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            itemsIndexed(films, key = { _, film -> "film/${film.id}" }, contentType = { _, _ -> "poster" }) { index, film ->
                FilmPoster(film, index == 0, wrap(index).then(show(film.spot())), open)
            }
            itemsIndexed(shows, key = { _, show -> "show/${show.id}" }, contentType = { _, _ -> "poster" }) { index, show ->
                ShowPoster(show, films.isEmpty() && index == 0, wrap(films.size + index).then(show(show.spot())), open)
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
 * Under the box come names from the library that finish what was typed; the column
 * is kept narrow enough to stay clear of the keyboard, which opens in the middle.
 */
@Composable
private fun Search(open: (Screen) -> Unit) {
    val app = LocalApp.current
    val typed = rememberTextFieldState()
    var found by remember { mutableStateOf<Pair<List<MovieCard>, List<ShowCard>>?>(null) }
    var names by remember { mutableStateOf(emptyList<String>()) }
    var problem by remember { mutableStateOf<String?>(null) }
    val asked = typed.text.toString().trim()
    LaunchedEffect(asked) {
        if (asked.length < 2) {
            found = null
            names = emptyList()
            return@LaunchedEffect
        }
        // Wait for a pause in the typing: every letter on a remote takes a moment.
        delay(350)
        try {
            names = app.session.suggest(asked).filterNot { it.equals(asked, ignoreCase = true) }
            found = app.session.search(asked)
            problem = null
        } catch (e: IOException) {
            problem = e.message ?: "No answer from the server"
        }
    }

    Row(Modifier.fillMaxSize()) {
        Column(Modifier.padding(start = Edge, top = 12.dp).width(222.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val interaction = remember { MutableInteractionSource() }
            val focused by interaction.collectIsFocusedAsState()
            val shape = RoundedCornerShape(Tokens.RadiusControl)
            BasicTextField(
                state = typed,
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Tokens.Panel, shape)
                    .border(2.dp, if (focused) Tokens.Accent else Tokens.LineStrong, shape)
                    .padding(horizontal = 14.dp, vertical = 11.dp)
                    .focusKey("field", first = true),
                textStyle = Type.Title.copy(color = Tokens.Text),
                lineLimits = TextFieldLineLimits.SingleLine,
                cursorBrush = SolidColor(Tokens.Accent),
                interactionSource = interaction,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search, autoCorrectEnabled = false),
                decorator = { field ->
                    Box {
                        if (typed.text.isEmpty()) Label("A title, an actor, a genre", style = Type.Title, color = Tokens.Muted, lines = 1)
                        field()
                    }
                },
            )
            problem?.let { Label(it, style = Type.Small, color = Tokens.Danger, lines = 3) }
            names.forEach { name -> Action(name, { typed.setTextAndPlaceCursorAtEnd(name) }, Modifier.fillMaxWidth()) }
        }
        val answer = found
        when {
            answer == null -> Unit
            answer.first.isEmpty() && answer.second.isEmpty() -> Label("Nothing matches “$asked”", Modifier.padding(start = 28.dp, top = 24.dp), color = Tokens.Muted)
            else -> PosterGrid(answer.first, answer.second, open, columns = 5, start = 28.dp)
        }
    }
}

/** Every episode of a show in order, as things to play one after the other. */
fun episodeQueue(show: ShowCard) = show.episodes.sortedWith(compareBy({ it.season }, { it.number })).map { Playable(it.videoId, show.title, it.label) }
