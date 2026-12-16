package flux.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import kotlinx.coroutines.launch
import java.io.IOException

/** Kept clear of the screen's edges, which some televisions cut off. */
val Edge = 48.dp

private enum class Tab(val title: String) { Home("Home"), Films("Films"), Shows("Shows") }

/** The way in: what to resume and what is new, then the whole library by kind. */
@Composable
fun Browse(user: User, open: (Screen) -> Unit, signOut: () -> Unit) {
    var tab by rememberSaveable { mutableStateOf(Tab.Home) }
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Edge).padding(top = 24.dp, bottom = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Label("Flux", Modifier.padding(end = 18.dp), style = Type.Heading, color = Tokens.Accent)
            Tab.entries.forEach { Action(it.title, { tab = it }, selected = it == tab) }
            Spacer(Modifier.weight(1f))
            Label(user.name, style = Type.Small, color = Tokens.Muted)
            Action("Sign out", signOut)
        }
        when (tab) {
            Tab.Home -> Loaded("home", { it.home() }) { HomeRows(it, open) }
            Tab.Films -> Loaded("movies", { it.movies() }) { films ->
                PosterGrid(films, { it.id }) { film -> Poster("movie", film.id, film.title, film.progress, "film/${film.id}", films.first() == film) { open(Screen.Film(film.id)) } }
            }
            Tab.Shows -> Loaded("shows", { it.shows() }) { shows ->
                PosterGrid(shows, { it.id }) { show -> Poster("show", show.id, show.title, null, "show/${show.id}", shows.first() == show) { open(Screen.Series(show.id)) } }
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
    val firstRow = when {
        home.resume.isNotEmpty() -> "resume"
        home.movies.isNotEmpty() -> "movies"
        else -> "shows"
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 10.dp, bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
        if (home.resume.isNotEmpty()) {
            item("resume") {
                Shelf("Continue watching") {
                    items(home.resume, key = { it.videoId }) { item ->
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
        if (home.movies.isNotEmpty()) {
            item("movies") {
                Shelf("New films") {
                    items(home.movies, key = { it.id }) { film ->
                        Poster("movie", film.id, film.title, film.progress, "film/${film.id}", firstRow == "movies" && home.movies.first() == film, Modifier.width(120.dp)) {
                            open(Screen.Film(film.id))
                        }
                    }
                }
            }
        }
        if (home.shows.isNotEmpty()) {
            item("shows") {
                Shelf("New shows") {
                    items(home.shows, key = { it.id }) { show ->
                        Poster("show", show.id, show.title, null, "show/${show.id}", firstRow == "shows" && home.shows.first() == show, Modifier.width(120.dp)) {
                            open(Screen.Series(show.id))
                        }
                    }
                }
            }
        }
    }
}

/** A titled row that scrolls sideways. */
@Composable
private fun Shelf(title: String, content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
    Column {
        Label(title, Modifier.padding(horizontal = Edge), style = Type.Heading)
        // The padding leaves room for the focused card to grow without being cut.
        LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), content = content)
    }
}

@Composable
private fun <T> PosterGrid(all: List<T>, id: (T) -> Long, card: @Composable (T) -> Unit) {
    LazyVerticalGrid(
        GridCells.Fixed(7),
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = Edge, end = Edge, top = 16.dp, bottom = 40.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        items(all, key = id) { card(it) }
    }
}

/** A film or show as its poster. The title sits under the picture for when there is none. */
@Composable
fun Poster(
    owner: String,
    id: Long,
    title: String,
    progress: Progress?,
    focusKey: String,
    first: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val app = LocalApp.current
    Pressable(onClick, modifier.focusKey(focusKey, first), RoundedCornerShape(Tokens.RadiusControl)) {
        Box(Modifier.fillMaxWidth().aspectRatio(2f / 3f).background(Tokens.Panel)) {
            Label(title, Modifier.align(Alignment.Center).padding(10.dp), style = Type.Small.copy(textAlign = TextAlign.Center), color = Tokens.Muted, lines = 4)
            AsyncImage(app.session.artwork(owner, id, "poster"), title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            ProgressLine(progress)
        }
    }
}

/** Every episode of a show in order, as things to play one after the other. */
fun episodeQueue(show: ShowCard) = show.episodes.sortedWith(compareBy({ it.season }, { it.number })).map { Playable(it.videoId, show.title, it.label) }
