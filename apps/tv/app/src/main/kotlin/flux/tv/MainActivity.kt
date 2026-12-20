package flux.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.allowRgb565
import coil3.request.crossfade
import kotlinx.coroutines.launch
import java.io.IOException

// Coil outlives the activity. Resolve the viewer when each artwork request starts.
@Volatile private lateinit var artworkSession: Session

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val session = Session.restore(applicationContext)
        if (session.signedIn) session.activate()
        artworkSession = session
        // Artwork is behind the sign-in like everything else, so it is fetched with the session.
        SingletonImageLoader.setSafe { context ->
            ImageLoader.Builder(context)
                .components { add(OkHttpNetworkFetcherFactory(callFactory = { okhttp3.Call.Factory { artworkSession.http.newCall(it) } })) }
                // Posters need no transparency: half the memory, and less to draw on a small chip.
                .allowRgb565(true)
                .crossfade(120)
                .build()
        }
        Motion.quiet = session.calm
        setContent { App(session) }
    }

    override fun onResume() {
        super.onResume()
        // A television told to do without animations is obeyed here too.
        Motion.systemOff = android.provider.Settings.Global.getFloat(contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
}

/** What stands between starting the app and the library. */
private sealed interface Gate {
    data object Server : Gate
    data object Checking : Gate
    data class Unreachable(val why: String) : Gate
    data object Code : Gate
    data class Open(val user: User) : Gate
}

sealed interface Screen {
    val key: String

    data object Browse : Screen {
        override val key = "browse"
    }

    data class Film(val id: Long) : Screen {
        override val key = "film/$id"
    }

    data class Series(val id: Long) : Screen {
        override val key = "show/$id"
    }

    /** `restart` ignores where the viewer left off. */
    data class Play(val queue: List<Playable>, val index: Int = 0, val restart: Boolean = false) : Screen {
        override val key = "play/${queue[index].videoId}"
    }
}

/** What every screen needs: the server, and a way to say the session has ended. */
class AppScope(val session: Session, val signedOut: () -> Unit) {
    /** Answers already received, so a screen shown again is there at once and refreshes underneath. */
    val cache = mutableStateMapOf<String, Any>()
}

val LocalApp = staticCompositionLocalOf<AppScope> { error("no app") }

/** Who is signed in on this television, and what they can do about it. */
class Account(
    val user: User,
    val update: (User) -> Unit,
    val signOut: () -> Unit,
    val changeServer: () -> Unit,
    val switch: (Session) -> Unit,
    val switched: Boolean,
)

@Composable
fun App(initial: Session) {
    var session by remember { mutableStateOf(initial) }
    var switched by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val switch: (Session) -> Unit = {
        switched = session.signedIn && session.server == it.server && it.signedIn
        it.activate()
        artworkSession = it
        session = it
    }
    // A new viewer gets their own navigation, focus memory and library cache.
    key(session) {
        Viewer(session, switched, switch) {
            val previous = session
            previous.forget()
            switch(previous.accounts().firstOrNull() ?: previous.guest())
            scope.launch {
                try {
                    previous.text("/auth/logout", "POST")
                } catch (_: IOException) {
                    // The local session has already been forgotten.
                }
            }
        }
    }
}

@Composable
private fun Viewer(session: Session, switched: Boolean, switch: (Session) -> Unit, signOut: () -> Unit) {
    // Someone who was signed in last time sees their library at once; the server is asked underneath.
    var gate by remember {
        val known = session.remembered.takeIf { session.signedIn }
        mutableStateOf(
            when {
                session.server == null -> Gate.Server
                known != null -> Gate.Open(known)
                else -> Gate.Checking
            },
        )
    }
    val expired = {
        session.forget()
        val other = session.accounts().firstOrNull()
        if (other != null || session.signedIn) switch(other ?: session.guest()) else gate = Gate.Code
    }
    val scope = rememberCoroutineScope()
    val glide = remember { Glide(scope) }

    CompositionLocalProvider(LocalBringIntoViewSpec provides rememberRoomyScroll(), LocalGlide provides glide) {
    // Every press passes here first, so the pace of the remote is known before anything moves.
    val paced = Modifier.onPreviewKeyEvent {
        Motion.pressed(it.nativeKeyEvent)
        false
    }
    Box(Modifier.fillMaxSize().background(Tokens.Bg).then(paced)) {
        when (val now = gate) {
            Gate.Server -> ServerScreen(session) { if (it === session) gate = Gate.Checking else switch(it) }

            Gate.Checking -> {
                LaunchedEffect(Unit) {
                    try {
                        session.user()?.let { gate = Gate.Open(it) } ?: expired()
                    } catch (e: IOException) {
                        gate = Gate.Unreachable(e.message ?: "No answer")
                    }
                }
                Waiting()
            }

            is Gate.Unreachable -> Column(
                Modifier.align(Alignment.Center).widthIn(max = 520.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Label("Flux is not answering", style = Type.Hero)
                Label("${session.server} · ${now.why}", color = Tokens.Muted)
                Action("Try again", { gate = Gate.Checking }, Modifier.focusKey("retry", first = true))
                Action("Use another server", { gate = Gate.Server })
            }

            Gate.Code -> CodeScreen(session, onSignedIn = { gate = Gate.Checking }, onChangeServer = { gate = Gate.Server })

            is Gate.Open -> {
                val app = remember { AppScope(session, expired) }
                LaunchedEffect(Unit) {
                    try {
                        // Their settings may have changed elsewhere since this television last asked.
                        session.user()?.let { gate = Gate.Open(it) } ?: expired()
                    } catch (_: IOException) {
                        // Each screen says so itself when the server does not answer.
                    }
                }
                val account = Account(now.user, { gate = Gate.Open(it) }, signOut, { gate = Gate.Server }, switch, switched)
                CompositionLocalProvider(LocalApp provides app) { Library(account) }
            }
        }
        GlideRing(glide)
    }
    }
}

/**
 * The signed-in app: a stack of screens, the remote's Back button pops it.
 * A screen opens out of whatever was pressed to reach it and closes back into it.
 * Only the screen on top is alive; the one giving way is a picture of itself.
 */
@Composable
private fun Library(account: Account) {
    val stack = remember { mutableStateListOf<Screen>(Screen.Browse) }
    val states = rememberSaveableStateHolder()
    val focus = remember { FocusMemory() }
    val glide = LocalGlide.current
    val scope = rememberCoroutineScope()
    val turn = remember { Turn(scope) }
    val origins = remember { mutableMapOf<String, Rect?>() }
    val pictures = listOf(rememberGraphicsLayer(), rememberGraphicsLayer())
    var live by remember { mutableIntStateOf(0) }
    val open: (Screen) -> Unit = {
        origins[it.key] = glide.shown()
        turn.start(opening = true, origins[it.key])
        live = 1 - live
        stack.add(it)
    }
    val back: () -> Unit = {
        if (stack.size > 1) {
            turn.start(opening = false, origins.remove(stack.removeAt(stack.lastIndex).key))
            live = 1 - live
        }
    }
    BackHandler(stack.size > 1, back)

    val top = stack.last()
    val changing = Modifier.drawWithContent {
        val now = pictures[live]
        val before = pictures[1 - live]
        now.alpha = 1f
        now.record { this@drawWithContent.drawContent() }
        val done = turn.progress.value
        if (done >= 1f) {
            drawLayer(now)
            return@drawWithContent
        }
        val whole = Rect(Offset.Zero, size)
        if (Motion.calm) {
            drawLayer(now)
            drawRect(Tokens.Bg, alpha = 1f - done)
            return@drawWithContent
        }
        // With nothing to grow from, a screen grows from just inside the edges.
        val from = turn.origin ?: Rect(Offset(size.width * 0.06f, size.height * 0.06f), Size(size.width * 0.88f, size.height * 0.88f))
        val shut = if (turn.opening) 1f - done else done
        val window = Path().apply {
            addRoundRect(RoundRect(lerp(whole, from, shut), CornerRadius(Tokens.RadiusCard.toPx() * shut)))
        }
        // The screen underneath darkens as the one above covers it.
        drawLayer(if (turn.opening) before else now)
        drawRect(Tokens.Bg, alpha = 0.7f * (1f - shut))
        // What closes fades away over the last of its way home.
        before.alpha = if (turn.opening) 1f else ((1f - done) / 0.3f).coerceAtMost(1f)
        clipPath(window) {
            // A screen is not a solid thing by itself: the app's background goes with it.
            drawRect(Tokens.Bg, alpha = if (turn.opening) 1f else before.alpha)
            drawLayer(if (turn.opening) now else before)
        }
    }
    Box(Modifier.fillMaxSize().then(changing)) {
        CompositionLocalProvider(LocalFocusMemory provides focus, LocalScreen provides top.key) {
            states.SaveableStateProvider(top.key) {
                when (top) {
                    Screen.Browse -> Browse(account, open)
                    is Screen.Film -> FilmPage(top.id, open, back)
                    is Screen.Series -> SeriesPage(top.id, open, back)
                    is Screen.Play -> Player(
                        queue = top.queue,
                        index = top.index,
                        restart = top.restart,
                        user = account.user,
                        // Another episode replaces this one, so Back returns to the show.
                        onPick = { index, restart ->
                            turn.start(opening = true, origin = null)
                            live = 1 - live
                            stack[stack.lastIndex] = Screen.Play(top.queue, index, restart)
                        },
                        onClose = back,
                    )
                }
            }
        }
    }
}

/**
 * Shows what `load` returns. The last answer for `key` is shown at once while a
 * fresh one is fetched; a refused session sends the television back to its code.
 */
@Composable
fun <T : Any> Loaded(key: String, load: suspend (Session) -> T, content: @Composable (T) -> Unit) {
    val app = LocalApp.current
    var failure by remember { mutableStateOf<String?>(null) }
    var attempt by remember { mutableIntStateOf(0) }
    LaunchedEffect(key, attempt) {
        try {
            val fresh = load(app.session)
            // The same answer again changes nothing, and so redraws nothing.
            if (app.cache[key] != fresh) app.cache[key] = fresh
            failure = null
        } catch (e: ApiError) {
            if (e.status == 401) app.signedOut() else failure = e.message
        } catch (e: IOException) {
            failure = e.message ?: "No answer from the server"
        }
    }
    @Suppress("UNCHECKED_CAST")
    val value = app.cache[key] as T?
    when {
        value != null -> content(value)
        failure != null -> Box(Modifier.fillMaxSize()) {
            Column(Modifier.align(Alignment.Center).widthIn(max = 520.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Label("That did not load", style = Type.Heading)
                Label(failure.orEmpty(), color = Tokens.Muted)
                Action("Try again", { attempt++ }, Modifier.focusKey("retry", first = true))
            }
        }
        else -> Waiting()
    }
}
