package flux.tv

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.URLEncoder
import java.util.Locale

/** An answer the server gave on purpose; its message is a sentence meant to be shown. */
class ApiError(val status: Int, message: String) : IOException(message)

private const val COOKIE = "flux_session"

/**
 * The server this television talks to and the session it holds there. Both
 * survive a restart; the session is the same cookie a browser would keep.
 */
class Session private constructor(
    internal val stored: SharedPreferences,
    val server: String?,
    @Volatile private var token: String?,
    private var profile: String?,
) {
    companion object {
        fun restore(context: Context): Session {
            val stored = context.getSharedPreferences("flux", Context.MODE_PRIVATE)
            return Session(stored, stored.getString("server", null), stored.getString("session", null), stored.getString("user", null))
        }
    }

    /** Pairing and server probes never borrow a signed-in viewer's cookie. */
    fun guest(address: String? = server) = Session(stored, address, null, null)

    private val accountsKey get() = "accounts/$server"

    fun accounts(): List<Session> = stored.getStringSet(accountsKey, null).orEmpty().mapNotNull { id ->
        val key = "$accountsKey/$id"
        val saved = stored.getString(key, null) ?: return@mapNotNull null
        Session(stored, server, saved, stored.getString("$key/user", null)).takeIf { it.remembered != null }
    }.sortedBy { it.remembered?.name }

    /** The original keys still open the last viewer immediately on upgrade. */
    fun activate() {
        val id = remembered?.id?.toString()
        stored.edit {
            putString("server", server)
            putString("session", token)
            putString("user", profile)
            if (id != null && signedIn) {
                putStringSet(accountsKey, stored.getStringSet(accountsKey, null).orEmpty() + id)
                putString("$accountsKey/$id", token)
                putString("$accountsKey/$id/user", profile)
            }
        }
    }

    /** The letters of the search keyboard: "azerty", "qwerty", or nothing to follow the television's language. */
    var keyboard: String? = stored.getString("keyboard", null)
        set(value) {
            field = value
            stored.edit { putString("keyboard", value) }
        }

    /** No bounce and no travel, for viewers who would rather things simply change. */
    var calm: Boolean = stored.getBoolean("calm", false)
        set(value) {
            field = value
            stored.edit { putBoolean("calm", value) }
        }

    /** The last signed-in user as the server described them, so the app can open before it has asked again. */
    var remembered: User? = profile?.let(::rememberedUser)
        private set

    val signedIn get() = token != null

    /**
     * Shared by the API, the artwork loader and the player, so all three are signed in.
     * Built on first use, which is never on the main thread.
     */
    val http: OkHttpClient by lazy { OkHttpClient.Builder().addInterceptor(::withSession).build() }

    private val base by lazy { server?.toHttpUrlOrNull()?.toString()?.trimEnd('/') }

    private fun withSession(chain: Interceptor.Chain): okhttp3.Response {
        val request = chain.request()
        val ours = base?.let { request.url.toString().startsWith("$it/") } == true
        val current = token
        val response = chain.proceed(
            if (ours && current != null) request.newBuilder().header("Cookie", "$COOKIE=$current").build() else request,
        )
        if (ours && request.url.toString() == "$base/api/auth/connect/claim") {
            response.headers("Set-Cookie")
                .map { it.substringBefore(';').trim() }
                .firstOrNull { it.startsWith("$COOKIE=") }
                ?.let { token = it.removePrefix("$COOKIE=").ifEmpty { null } }
        }
        return response
    }

    fun url(path: String) = "${server.orEmpty()}/api$path"

    suspend fun text(path: String, method: String = "GET", body: JSONObject? = null): String =
        withContext(Dispatchers.IO) {
            val payload = body?.toString()?.toRequestBody("application/json".toMediaType())
                ?: if (method == "GET") null else ByteArray(0).toRequestBody()
            http.newCall(Request.Builder().url(url(path)).method(method, payload).build()).execute().use { response ->
                val text = response.body.string()
                if (!response.isSuccessful) throw ApiError(response.code, text.take(200))
                text
            }
        }

    suspend fun json(path: String, method: String = "GET", body: JSONObject? = null) = JSONObject(text(path, method, body))

    /** Fetches `path` and reads the answer away from the main thread: a whole library is a lot of JSON. */
    suspend fun <T> read(path: String, parse: (String) -> T): T = text(path).let { withContext(Dispatchers.Default) { parse(it) } }

    fun remember(account: JSONObject) {
        profile = account.toString()
        remembered = user(account)
        activate()
    }

    fun forget() {
        val id = remembered?.id?.toString() ?: return
        stored.edit {
            putStringSet(accountsKey, stored.getStringSet(accountsKey, null).orEmpty() - id)
            remove("$accountsKey/$id")
            remove("$accountsKey/$id/user")
        }
    }
}

// --- What the server sends ------------------------------------------------------

data class Progress(val position: Double, val duration: Double) {
    val fraction get() = if (duration > 0) (position / duration).toFloat().coerceIn(0f, 1f) else 0f
}

/** Something that can be played: a film, or one episode. */
/** `picture` is shown while the film gets ready, so the screen is never an empty black. */
/** `episode` is what the player lists and announces: the show's other episodes are the rest of the queue. */
data class Playable(val videoId: Long, val title: String, val detail: String? = null, val picture: String? = null, val episode: Episode? = null)

data class MovieCard(
    val id: Long,
    val videoId: Long,
    val title: String,
    val year: Int?,
    val runtime: Int?,
    val genres: List<String>,
    val imdb: Double?,
    val hasLogo: Boolean,
    val progress: Progress?,
    val liked: Boolean,
    val resolution: String?,
    val sound: String?,
    val scores: List<String>,
    // Only on a film's own page.
    val overview: String?,
    val certification: String?,
    val originalTitle: String?,
    val studio: String?,
    val directors: List<String>,
    val cast: List<String>,
) {
    val seen get() = progress?.let { Seen(it.fraction, it.fraction >= MOVIE_SEEN) }?.takeIf { it.fraction > 0.01f }
}

/** Match the server, allowing for closing credits on short episodes. */
private const val MOVIE_SEEN = 0.95f
private const val EPISODE_SEEN = 0.90f

/** Where someone stands with a film, an episode, a season or a show. `left` counts episodes. */
data class Seen(val fraction: Float, val done: Boolean, val left: Int? = null)

fun seenOf(watched: Int, total: Int, started: Boolean) = when {
    total > 0 && watched >= total -> Seen(1f, true)
    watched > 0 || started -> Seen(watched.toFloat() / total.coerceAtLeast(1), false, total - watched)
    else -> null
}

data class ShowCard(
    val id: Long,
    val title: String,
    val year: Int?,
    val genres: List<String>,
    val rating: Double?,
    val seasons: Int,
    val hasLogo: Boolean,
    val network: String?,
    val ended: Boolean,
    val episodeCount: Int,
    val watched: Int,
    val started: Boolean,
    val liked: Boolean,
    // Only on a show's own page.
    val overview: String?,
    val certification: String?,
    val runtime: Int?,
    val episodes: List<Episode>,
    val upNext: Long?,
) {
    val seen get() = seenOf(watched, episodeCount, started)
}

data class Episode(
    val id: Long,
    val videoId: Long,
    val season: Int,
    val number: Int,
    val title: String?,
    val overview: String?,
    val runtime: Int?,
    val progress: Progress?,
) {
    val seen get() = progress?.let { Seen(it.fraction, it.fraction >= EPISODE_SEEN) }?.takeIf { it.fraction > 0.01f }
    val code get() = "S%02d E%02d".format(season, number)
    val label get() = if (title != null) "$code · $title" else code
}

/** A film or episode to resume, on the home screen. */
data class WatchItem(
    val movie: Boolean,
    val id: Long,
    val videoId: Long,
    val title: String,
    val detail: String,
    val image: String,
    val progress: Progress?,
)

/** One row of the home screen, as the server composed it: films or shows, never both. */
data class Shelf(val id: String, val title: String, val films: List<MovieCard>, val shows: List<ShowCard>)

data class Home(val resume: List<WatchItem>, val rows: List<Shelf>)

/** `spoken` is the language heard, as two letters: the film's own when the track does not say. */
data class AudioTrack(val lang: String?, val title: String?, val codec: String, val channels: Int?, val spoken: String?)

data class SubtitleTrack(val id: String, val lang: String?, val title: String?)

data class Skip(val kind: String, val start: Double, val end: Double)

data class Media(
    val duration: Double,
    val audio: List<AudioTrack>,
    /** The track in the film's own language, the first one when none says it is. */
    val audioDefault: Int,
    val subtitles: List<SubtitleTrack>,
    val skips: List<Skip>,
    val resumeAt: Double,
)

data class Cue(val start: Double, val end: Double, val text: String)

data class User(val id: Long, val name: String, val mainSubtitles: String?, val secondSubtitles: String?, val subtitleSize: String)

// --- Reading it -----------------------------------------------------------------

private fun JSONObject.text(key: String) = if (isNull(key)) null else getString(key)

/** Synopses come with blank lines and stray spaces; on a television they are one paragraph. */
private fun String.clean() = trim().replace(Regex("\\s+"), " ")
private fun JSONObject.int(key: String) = if (isNull(key)) null else getInt(key)
private fun JSONObject.number(key: String) = if (isNull(key)) null else getDouble(key)
private fun JSONObject.strings(key: String) = optJSONArray(key)?.let { a -> List(a.length(), a::getString) }.orEmpty()
private fun <T> JSONArray?.each(read: (JSONObject) -> T) = this?.let { a -> List(a.length()) { read(a.getJSONObject(it)) } }.orEmpty()

private fun JSONObject.progress() = optJSONObject("progress")?.let { Progress(it.getDouble("position"), it.getDouble("duration")) }

private fun movie(o: JSONObject) = MovieCard(
    id = o.getLong("id"),
    videoId = o.getLong("videoId"),
    title = o.getString("title"),
    year = o.int("year"),
    runtime = o.int("runtime"),
    genres = o.strings("genres"),
    imdb = o.optJSONObject("ratings")?.number("imdb"),
    hasLogo = o.optBoolean("hasLogo"),
    progress = o.progress(),
    liked = o.optBoolean("liked"),
    resolution = o.text("resolution"),
    sound = o.text("audioCodec")?.let { codec -> listOfNotNull(codec, o.number("audioChannels")?.let { "%.1f".format(Locale.ROOT, it) }).joinToString(" ") },
    scores = o.optJSONObject("ratings").let { r ->
        listOfNotNull(
            r?.number("imdb")?.let { "IMDb %.1f".format(Locale.ROOT, it) },
            r?.number("rottenTomatoes")?.let { "Rotten Tomatoes %d %%".format(it.toInt()) },
            r?.number("metacritic")?.let { "Metacritic %d".format(it.toInt()) },
        )
    },
    overview = o.text("overview")?.clean(),
    certification = o.text("certification"),
    originalTitle = o.text("originalTitle"),
    studio = o.text("studio"),
    directors = o.optJSONArray("crew").each { if (it.text("role") == "Director") it.getString("name") else null }.filterNotNull(),
    cast = o.optJSONArray("cast").each { it.getString("name") },
)

private fun episode(o: JSONObject) = Episode(
    id = o.getLong("id"),
    videoId = o.getLong("videoId"),
    season = o.getInt("season"),
    number = o.getInt("number"),
    title = o.text("title"),
    overview = o.text("overview")?.clean(),
    runtime = o.int("runtime"),
    progress = o.progress(),
)

private fun show(o: JSONObject) = ShowCard(
    id = o.getLong("id"),
    title = o.getString("title"),
    year = o.int("year"),
    genres = o.strings("genres"),
    rating = o.number("rating"),
    seasons = o.optInt("seasons"),
    hasLogo = o.optBoolean("hasLogo"),
    network = o.text("network"),
    ended = o.optBoolean("ended"),
    // The list of shows only counts episodes; a show's own page lists them.
    episodeCount = (o.opt("episodes") as? JSONArray)?.length() ?: o.optInt("episodes"),
    watched = o.optInt("watched"),
    started = o.optBoolean("started"),
    liked = o.optBoolean("liked"),
    overview = o.text("overview")?.clean(),
    certification = o.text("certification"),
    runtime = o.int("runtime"),
    episodes = (o.opt("episodes") as? JSONArray).each(::episode),
    upNext = if (o.isNull("upNext")) null else o.getLong("upNext"),
)

private fun watchItem(o: JSONObject) = WatchItem(
    movie = o.getString("kind") == "movie",
    id = o.getLong("id"),
    videoId = o.getLong("videoId"),
    title = o.getString("title"),
    detail = o.getString("detail"),
    image = o.getString("image"),
    progress = o.progress(),
)

private fun user(user: JSONObject): User {
    val subtitles = user.optJSONObject("prefs")?.optJSONObject("subtitles")
    return User(
        id = user.getLong("id"),
        name = user.getString("name"),
        mainSubtitles = subtitles?.text("main"),
        secondSubtitles = subtitles?.text("second"),
        subtitleSize = subtitles?.text("size") ?: "M",
    )
}

private fun rememberedUser(stored: String) = try {
    user(JSONObject(stored))
} catch (_: org.json.JSONException) {
    null
}

/** Who is signed in, or null. */
suspend fun Session.user(): User? = json("/auth/state").optJSONObject("user")?.also(::remember)?.let(::user)

private fun movies(text: String) = JSONArray(text).each(::movie)
private fun shows(text: String) = JSONArray(text).each(::show)

suspend fun Session.home() = read("/home") { text ->
    JSONObject(text).let {
        Home(
            it.optJSONArray("continue").each(::watchItem),
            it.optJSONArray("rows").each { row ->
                val films = row.getString("kind") == "movies"
                val items = row.optJSONArray("items")
                Shelf(row.getString("id"), row.getString("title"), if (films) items.each(::movie) else emptyList(), if (films) emptyList() else items.each(::show))
            }.ifEmpty {
                // A server older than this app sends its two rows of new arrivals under their own names.
                listOf(
                    Shelf("new-films", "New films", it.optJSONArray("recentMovies").each(::movie), emptyList()),
                    Shelf("new-shows", "New shows", emptyList(), it.optJSONArray("recentShows").each(::show)),
                ).filter { row -> row.films.isNotEmpty() || row.shows.isNotEmpty() }
            },
        )
    }
}

suspend fun Session.movies() = read("/movies") { Wall(movies(it), MovieCard::title) }
suspend fun Session.shows() = read("/shows") { Wall(shows(it), ShowCard::title) }
suspend fun Session.movie(id: Long) = read("/movies/$id") { movie(JSONObject(it)) }
suspend fun Session.show(id: Long) = read("/shows/$id") { show(JSONObject(it)) }

/** Films and shows matching what was typed: titles, people, genres. */
suspend fun Session.search(typed: String): Pair<List<MovieCard>, List<ShowCard>> {
    val q = URLEncoder.encode(typed, "UTF-8")
    return read("/movies?q=$q", ::movies) to read("/shows?q=$q", ::shows)
}

/** Names from the library that finish what was typed. An older server has none to offer. */
suspend fun Session.suggest(typed: String): List<String> = try {
    read("/suggest?q=${URLEncoder.encode(typed, "UTF-8")}") { text -> JSONArray(text).let { names -> List(names.length(), names::getString) } }
} catch (_: IOException) {
    emptyList()
}

suspend fun Session.like(owner: String, id: Long, liked: Boolean) {
    text("/${owner}s/$id/like", "PUT", JSONObject().put("liked", liked))
}

suspend fun Session.markVideo(videoId: Long, watched: Boolean) {
    text("/videos/$videoId/watched", "PUT", JSONObject().put("watched", watched))
}

/** Saves the subtitle choices to the account, beside whatever else it holds, and says who the user now is. */
suspend fun Session.saveSubtitles(main: String?, second: String?, size: String): User? {
    val account = json("/auth/state").optJSONObject("user") ?: return null
    val prefs = account.optJSONObject("prefs") ?: JSONObject()
    prefs.put("subtitles", JSONObject().put("main", main ?: JSONObject.NULL).put("second", second ?: JSONObject.NULL).put("size", size))
    text("/me/prefs", "PUT", prefs)
    remember(account.put("prefs", prefs))
    return user(account)
}

/** A whole show, or one of its seasons. */
suspend fun Session.markShow(id: Long, season: Int?, watched: Boolean) {
    text("/shows/$id/watched", "PUT", JSONObject().put("watched", watched).put("season", season ?: JSONObject.NULL))
}

suspend fun Session.media(videoId: Long) = json("/videos/$videoId/media").let { o ->
    Media(
        duration = o.getJSONObject("playback").optDouble("duration", 0.0),
        audio = o.optJSONArray("audio").each { AudioTrack(it.text("lang"), it.text("title"), it.optString("codec"), it.int("channels"), it.text("spoken")) },
        audioDefault = o.optInt("audioDefault", 0),
        subtitles = o.optJSONArray("subtitles").each { if (it.optBoolean("text")) SubtitleTrack(it.getString("id"), it.text("lang"), it.text("title")) else null }
            .filterNotNull(),
        skips = o.optJSONArray("skips").each { Skip(it.getString("kind"), it.getDouble("start"), it.getDouble("end")) },
        resumeAt = o.optDouble("resumeAt", 0.0),
    )
}

suspend fun Session.cues(videoId: Long, track: String) =
    read("/videos/$videoId/subtitles/$track") { text -> JSONArray(text).each { Cue(it.getDouble("s"), it.getDouble("e"), it.getString("t")) } }

suspend fun Session.saveProgress(videoId: Long, position: Double, duration: Double) {
    text("/videos/$videoId/progress", "PUT", JSONObject().put("position", position).put("duration", duration))
}

fun Session.artwork(owner: String, id: Long, kind: String) = url("/images/$owner/$id/$kind")
