package flux.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import kotlinx.coroutines.launch
import java.io.IOException

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val session = Session(applicationContext)
        // Artwork is behind the sign-in like everything else, so it is fetched with the session.
        SingletonImageLoader.setSafe { context ->
            ImageLoader.Builder(context)
                .components { add(OkHttpNetworkFetcherFactory(callFactory = { session.http })) }
                .crossfade(true)
                .build()
        }
        setContent { App(session) }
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

@Composable
fun App(session: Session) {
    var gate by remember { mutableStateOf(if (session.server == null) Gate.Server else Gate.Checking) }
    val scope = rememberCoroutineScope()

    Box(Modifier.fillMaxSize().background(Tokens.Bg)) {
        when (val now = gate) {
            Gate.Server -> ServerScreen(session) { gate = Gate.Checking }

            Gate.Checking -> {
                LaunchedEffect(Unit) {
                    gate = try {
                        session.user()?.let(Gate::Open) ?: Gate.Code
                    } catch (e: IOException) {
                        Gate.Unreachable(e.message ?: "No answer")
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
                val app = remember(now) { AppScope(session) { gate = Gate.Code } }
                val signOut: () -> Unit = {
                    scope.launch {
                        try {
                            session.text("/auth/logout", "POST")
                        } catch (_: IOException) {
                            // Unreachable or already refused: forgetting the session here is enough.
                        }
                        session.forget()
                        gate = Gate.Code
                    }
                }
                CompositionLocalProvider(LocalApp provides app) { Library(now.user, signOut) }
            }
        }
    }
}

/** The signed-in app: a stack of screens, the remote's Back button pops it. */
@Composable
private fun Library(user: User, signOut: () -> Unit) {
    val stack = remember { mutableStateListOf<Screen>(Screen.Browse) }
    val states = rememberSaveableStateHolder()
    val focus = remember { FocusMemory() }
    val open: (Screen) -> Unit = { stack.add(it) }
    val back: () -> Unit = { if (stack.size > 1) stack.removeAt(stack.lastIndex) }
    BackHandler(stack.size > 1, back)

    val top = stack.last()
    CompositionLocalProvider(LocalFocusMemory provides focus, LocalScreen provides top.key) {
        states.SaveableStateProvider(top.key) {
            when (top) {
                Screen.Browse -> Browse(user, open, signOut)
                is Screen.Film -> FilmPage(top.id, open)
                is Screen.Series -> SeriesPage(top.id, open)
                is Screen.Play -> Player(
                    queue = top.queue,
                    index = top.index,
                    restart = top.restart,
                    user = user,
                    // The next episode replaces this one, so Back returns to the show.
                    onNext = { stack[stack.lastIndex] = Screen.Play(top.queue, top.index + 1, restart = true) },
                    onClose = back,
                )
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
            app.cache[key] = load(app.session)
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
