package flux.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage

/** The wide picture behind a film or show, darkened where the words go. */
@Composable
private fun Backdrop(owner: String, id: Long, heavy: Boolean = false) {
    val app = LocalApp.current
    AsyncImage(app.session.artwork(owner, id, "backdrop"), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
    val side = if (heavy) 0.88f else 0.25f
    Box(Modifier.fillMaxSize().background(Brush.horizontalGradient(listOf(Tokens.Bg.copy(alpha = 0.96f), Tokens.Bg.copy(alpha = 0.8f), Tokens.Bg.copy(alpha = side)))))
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color.Transparent, Tokens.Bg.copy(alpha = 0.9f)), startY = 500f)))
}

/** The title as the artwork draws it, or set in type when there is no such artwork. */
@Composable
private fun Heading(owner: String, id: Long, title: String, hasLogo: Boolean) {
    val app = LocalApp.current
    if (hasLogo) {
        AsyncImage(
            app.session.artwork(owner, id, "logo"),
            title,
            Modifier.width(360.dp).height(110.dp),
            alignment = Alignment.BottomStart,
            contentScale = ContentScale.Fit,
        )
    } else {
        Label(title, style = Type.Hero, lines = 2)
    }
}

private fun facts(vararg parts: String?) = parts.filterNot { it.isNullOrBlank() }.joinToString("  ·  ")

@Composable
fun FilmPage(id: Long, open: (Screen) -> Unit) {
    Loaded("film/$id", { it.movie(id) }) { film ->
        Box(Modifier.fillMaxSize()) {
            Backdrop("movie", id)
            Column(
                Modifier.align(Alignment.BottomStart).padding(start = Edge, bottom = 56.dp).widthIn(max = 540.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Heading("movie", id, film.title, film.hasLogo)
                Label(
                    facts(film.year?.toString(), runtime(film.runtime), film.certification, film.genres.take(3).joinToString(", "), film.imdb?.let { "IMDb %.1f".format(it) }),
                    style = Type.Small,
                    color = Tokens.Soft,
                )
                film.overview?.let { Label(it, color = Tokens.Soft, lines = 4) }
                val playable = listOf(Playable(film.videoId, film.title))
                val left = film.progress?.takeIf { it.fraction > 0.01f && it.fraction < 0.97f }
                Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Action(
                        if (left != null) "Resume at ${clock(left.position)}" else "Play",
                        { open(Screen.Play(playable)) },
                        Modifier.focusKey("play", first = true),
                        Icons.Play,
                    )
                    if (left != null) Action("Start over", { open(Screen.Play(playable, restart = true)) }, icon = Icons.RotateCcw)
                }
            }
        }
    }
}

@Composable
fun SeriesPage(id: Long, open: (Screen) -> Unit) {
    val app = LocalApp.current
    Loaded("show/$id", { it.show(id) }) { show ->
        val queue = episodeQueue(show)
        val play: (Episode) -> Unit = { episode -> open(Screen.Play(queue, queue.indexOfFirst { it.videoId == episode.videoId }.coerceAtLeast(0))) }
        val seasons = show.episodes.map { it.season }.distinct().sorted()
        val next = show.episodes.firstOrNull { it.id == show.upNext } ?: show.episodes.minWithOrNull(compareBy({ it.season }, { it.number }))
        var season by rememberSaveable { mutableIntStateOf(next?.season ?: seasons.firstOrNull() ?: 1) }

        Box(Modifier.fillMaxSize()) {
            Backdrop("show", id, heavy = true)
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = Edge, end = Edge, top = 44.dp, bottom = 48.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                item("about") {
                    Column(Modifier.widthIn(max = 560.dp).padding(bottom = 10.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Heading("show", id, show.title, show.hasLogo)
                        Label(
                            facts(
                                show.year?.toString(),
                                if (show.seasons == 1) "1 season" else "${show.seasons} seasons",
                                show.genres.take(3).joinToString(", "),
                                show.rating?.takeIf { it > 0 }?.let { "%.1f".format(it) },
                            ),
                            style = Type.Small,
                            color = Tokens.Soft,
                        )
                        show.overview?.let { Label(it, color = Tokens.Soft, lines = 3) }
                        if (next != null) {
                            val resuming = (next.progress?.fraction ?: 0f) > 0.01f
                            Row {
                                Action("${if (resuming) "Resume" else "Play"} ${next.code}", { play(next) }, Modifier.focusKey("play", first = true), Icons.Play)
                            }
                        }
                    }
                }
                if (seasons.size > 1) {
                    item("seasons") {
                        LazyRow(Modifier.padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            items(seasons, key = { it }) { Action(if (it == 0) "Specials" else "Season $it", { season = it }, selected = it == season) }
                        }
                    }
                }
                items(show.episodes.filter { it.season == season }.sortedBy { it.number }, key = { it.id }) { episode ->
                    Pressable({ play(episode) }, Modifier.fillMaxWidth(0.72f).focusKey("episode/${episode.id}"), lift = 1.02f) {
                        Row(Modifier.background(Tokens.Panel.copy(alpha = 0.92f)).height(96.dp)) {
                            Box(Modifier.fillMaxHeight().aspectRatio(16f / 9f).background(Tokens.Raised)) {
                                AsyncImage(app.session.artwork("episode", episode.id, "still"), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                                ProgressLine(episode.progress)
                            }
                            Column(Modifier.weight(1f).padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                Label(facts("${episode.number}. ${episode.title ?: "Episode ${episode.number}"}", runtime(episode.runtime)), style = Type.Title, lines = 1)
                                episode.overview?.let { Label(it, style = Type.Small, color = Tokens.Muted, lines = 2) }
                            }
                        }
                    }
                }
            }
        }
    }
}
