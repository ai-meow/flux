package flux.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage

private fun seasonName(number: Int) = if (number == 0) "Specials" else "Season $number"

/** Only the right pane scrolls. Right from any episode opens the season list. */
@Composable
fun EpisodeBrowser(show: ShowCard, open: (Screen) -> Unit, change: (ShowCard, suspend (Session) -> Unit) -> Unit) {
    val picture = LocalApp.current.session.artwork("show", show.id, "backdrop")
    val queue = remember(show.episodes) { episodeQueue(show, picture) }
    val seasons = remember(show.episodes) { show.episodes.sortedBy { it.number }.groupBy { it.season }.toSortedMap() }
    val next = remember(show.episodes, show.upNext) {
        show.episodes.firstOrNull { it.id == show.upNext } ?: seasons.values.firstOrNull()?.first()
    }
    var season by rememberSaveable { mutableIntStateOf(next?.season ?: 1) }
    val episodes = seasons[season].orEmpty()
    val seen = remember(episodes) { episodes.all { it.seen?.done == true } }
    var selected by rememberSaveable(season) { mutableStateOf(next?.takeIf { it.season == season }?.id) }
    val detail = remember(episodes, selected) { episodes.firstOrNull { it.id == selected } ?: episodes.firstOrNull() }
    val play: (Episode) -> Unit = { episode ->
        open(Screen.Play(queue, queue.indexOfFirst { it.videoId == episode.videoId }, restart = episode.seen?.done == true))
    }
    var picking by remember { mutableStateOf(false) }
    val target = remember { FocusRequester() }
    var returning by remember { mutableStateOf(false) }
    BackHandler(picking) { picking = false }
    LaunchedEffect(picking) {
        if (picking || returning) target.tryFocus()
        returning = picking
    }

    Row(Modifier.fillMaxSize().padding(horizontal = Edge).padding(top = 84.dp), Arrangement.spacedBy(32.dp)) {
        Column(Modifier.weight(0.43f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Heading("show", show.id, show.title, show.hasLogo)
            Label(facts(show.year?.toString(), show.network, if (show.seasons == 1) "1 season" else "${show.seasons} seasons",
                "${show.watched} of ${show.episodeCount} seen"), style = Type.Small, color = Tokens.Soft, lines = 2)
            Label(facts(show.rating?.takeIf { it > 0 }?.let { "Rated %.1f".format(it) }, show.certification,
                show.genres.take(2).joinToString(", "), if (show.ended) "Ended" else "Still running"),
                style = Type.Small, color = Tokens.Accent, lines = 1)
            if (next != null) {
                val resuming = (next.progress?.fraction ?: 0f) > 0.01f && next.seen?.done != true
                val ends = endsAt(rememberNow(), next.runtime ?: show.runtime, next.progress.takeIf { resuming })
                Action(facts("${if (resuming) "Resume" else "Play"} ${next.code}", ends), { play(next) }, Modifier.focusKey("play", first = true), Icons.Play)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Action(if (show.liked) "Liked" else "Like", { change(show.copy(liked = !show.liked)) { it.like("show", show.id, !show.liked) } },
                    Modifier.focusKey("like", first = next == null), if (show.liked) Icons.HeartFilled else Icons.Heart, selected = show.liked)
                if (episodes.isNotEmpty()) Action(if (seen) "Season seen" else "Mark season as seen", {
                    val number = season
                    val updated = show.episodes.map {
                        if (it.season == number) it.copy(progress = if (seen) null else Progress(1.0, 1.0)) else it
                    }
                    change(show.copy(episodes = updated, watched = updated.count { it.seen?.done == true })) { it.markShow(show.id, number, !seen) }
                }, icon = Icons.Check, selected = seen)
            }
            if (detail != null) Label(detail.label, Modifier.padding(top = 14.dp), style = Type.Title, lines = 2)
            (detail?.overview ?: show.overview)?.let { Label(it, color = Tokens.Soft, lines = 4) }
        }
        Column(Modifier.weight(0.57f)) {
            if (picking) {
                Label("Seasons", style = Type.Heading)
                val numbers = seasons.keys.toList()
                LazyColumn(state = rememberLazyListState(numbers.indexOf(season).coerceAtLeast(0)), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(numbers, key = { it }) { number ->
                        val group = seasons.getValue(number)
                        val watched = group.count { it.seen?.done == true }
                        val modifier = if (number == season) Modifier.focusRequester(target) else Modifier
                        Action(seasonName(number), { season = number; picking = false }, modifier.fillMaxWidth(), selected = number == season) { ink ->
                            Ring(seenOf(watched, group.size, true)!!, 22.dp, onPicture = false, ink = ink)
                            Label("$watched / ${group.size}", style = Type.Small, color = ink)
                        }
                    }
                }
            } else if (episodes.isNotEmpty()) {
                if (seasons.size > 1) Action("${seasonName(season)}    ›    Change season", { picking = true })
                else Label(seasonName(season), style = Type.Heading)
                key(season) {
                    val list = rememberLazyListState(episodes.indexOf(detail).coerceAtLeast(0))
                    LazyColumn(Modifier.onPreviewKeyEvent {
                        if (seasons.size <= 1 || it.type != KeyEventType.KeyDown || it.key != Key.DirectionRight) false
                        else true.also { picking = true }
                    }, list, contentPadding = PaddingValues(vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                        items(episodes, key = { it.id }) { episode ->
                            val modifier = if (episode == detail) Modifier.focusRequester(target) else Modifier
                            Pressable({ play(episode) }, modifier.fillMaxWidth().onFocusChanged {
                                if (it.isFocused) selected = episode.id
                            }.focusKey("episode/${episode.id}"), lift = 1.02f) {
                                EpisodeRow(episode)
                            }
                        }
                    }
                }
            }
        }
    }
}

internal val EpisodePanelWidth = 440.dp

/** The show's episodes over the right of the picture, season by season, without leaving the player. Back closes it. */
@Composable
internal fun EpisodePanel(queue: List<Playable>, index: Int, onPick: (Int) -> Unit) {
    val seasons = remember(queue) { queue.mapNotNull { it.episode }.groupBy { it.season }.toSortedMap() }
    val current = queue[index].episode
    var season by remember { mutableIntStateOf(current?.season ?: seasons.firstKey()) }
    val episodes = seasons[season].orEmpty()
    var picking by remember { mutableStateOf(false) }
    val target = remember { FocusRequester() }
    BackHandler(picking) { picking = false }
    LaunchedEffect(picking, season) { target.tryFocus() }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.align(Alignment.CenterEnd).width(EpisodePanelWidth).fillMaxHeight().background(Tokens.Panel).padding(horizontal = 20.dp)) {
            Label(if (picking) "Seasons" else "Episodes", Modifier.padding(top = 24.dp, bottom = 12.dp), style = Type.Heading)
            if (picking) {
                val numbers = seasons.keys.toList()
                LazyColumn(state = rememberLazyListState(numbers.indexOf(season).coerceAtLeast(0)), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(numbers, key = { it }) { number ->
                        val modifier = if (number == season) Modifier.focusRequester(target) else Modifier
                        Action(seasonName(number), { season = number; picking = false }, modifier.fillMaxWidth(), selected = number == season)
                    }
                }
            } else {
                if (seasons.size > 1) Action("${seasonName(season)}    ›    Change season", { picking = true }, Modifier.fillMaxWidth())
                key(season) {
                    // Opens on the episode being watched, or at the top of another season.
                    val first = episodes.indexOf(current).coerceAtLeast(0)
                    LazyColumn(state = rememberLazyListState(first), contentPadding = PaddingValues(vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                        items(episodes, key = { it.id }) { episode ->
                            val modifier = if (episode == episodes[first]) Modifier.focusRequester(target) else Modifier
                            Pressable({ onPick(queue.indexOfFirst { it.episode?.id == episode.id }) }, modifier.fillMaxWidth(), lift = 1.02f) {
                                EpisodeRow(episode, Tokens.Raised, playing = episode == current)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun EpisodeRow(episode: Episode, fill: Color = Tokens.Panel, playing: Boolean = false) {
    Row(Modifier.fillMaxWidth().background(fill).height(70.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.fillMaxHeight().width(124.dp).background(Tokens.Raised)) {
            AsyncImage(LocalApp.current.session.artwork("episode", episode.id, "still"), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Label("${episode.number}. ${episode.title ?: "Episode ${episode.number}"}", style = Type.Title, lines = 1)
            val left = episode.progress?.takeIf { episode.seen?.done != true }?.let { "${((it.duration - it.position) / 60).toInt().coerceAtLeast(1)} min left" }
            if (playing) Label("Playing now", style = Type.Small, color = Tokens.Accent, lines = 1)
            else Label(facts(runtime(episode.runtime), left), style = Type.Small, color = Tokens.Muted, lines = 1)
        }
        episode.seen?.takeUnless { playing }?.let { Box(Modifier.padding(end = 14.dp)) { Ring(it, 26.dp, onPicture = false) } }
    }
}
