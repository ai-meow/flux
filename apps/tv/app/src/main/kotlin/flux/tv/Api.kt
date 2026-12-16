package flux.tv

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException

/** An answer the server gave on purpose; its message is a sentence meant to be shown. */
class ApiError(val status: Int, message: String) : IOException(message)

private const val COOKIE = "flux_session"

/**
 * The server this television talks to and the session it holds there. Both
 * survive a restart; the session is the same cookie a browser would keep.
 */
class Session(context: Context) {
    private val stored = context.getSharedPreferences("flux", Context.MODE_PRIVATE)

    var server: String? = stored.getString("server", null)
        set(value) {
            field = value
            stored.edit { putString("server", value) }
        }

    private var token: String? = stored.getString("session", null)
        set(value) {
            field = value
            stored.edit { putString("session", value) }
        }

    /** Shared by the API, the artwork loader and the player, so all three are signed in. */
    val http: OkHttpClient = OkHttpClient.Builder().addInterceptor(::withSession).build()

    private fun withSession(chain: Interceptor.Chain): okhttp3.Response {
        val request = chain.request()
        val ours = server?.let { request.url.toString().startsWith(it) } == true
        val current = token
        val response = chain.proceed(
            if (ours && current != null) request.newBuilder().header("Cookie", "$COOKIE=$current").build() else request,
        )
        if (ours) {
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

    suspend fun list(path: String) = JSONArray(text(path))

    fun forget() {
        token = null
    }
}

// --- What the server sends ------------------------------------------------------

data class Progress(val position: Double, val duration: Double) {
    val fraction get() = if (duration > 0) (position / duration).toFloat().coerceIn(0f, 1f) else 0f
}

/** Something that can be played: a film, or one episode. */
data class Playable(val videoId: Long, val title: String, val detail: String? = null)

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
    val overview: String?,
    val certification: String?,
)

data class ShowCard(
    val id: Long,
    val title: String,
    val year: Int?,
    val genres: List<String>,
    val rating: Double?,
    val seasons: Int,
    val hasLogo: Boolean,
    val overview: String?,
    val episodes: List<Episode>,
    val upNext: Long?,
)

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

data class Home(val resume: List<WatchItem>, val movies: List<MovieCard>, val shows: List<ShowCard>)

data class AudioTrack(val lang: String?, val title: String?, val codec: String, val channels: Int?)

data class SubtitleTrack(val id: String, val lang: String?, val title: String?)

data class Skip(val kind: String, val start: Double, val end: Double)

data class Media(
    val duration: Double,
    val audio: List<AudioTrack>,
    val subtitles: List<SubtitleTrack>,
    val skips: List<Skip>,
    val resumeAt: Double,
)

data class Cue(val start: Double, val end: Double, val text: String)

data class User(val name: String, val mainSubtitles: String?, val secondSubtitles: String?, val subtitleSize: String)

// --- Reading it -----------------------------------------------------------------

private fun JSONObject.text(key: String) = if (isNull(key)) null else getString(key)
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
    overview = o.text("overview"),
    certification = o.text("certification"),
)

private fun episode(o: JSONObject) = Episode(
    id = o.getLong("id"),
    videoId = o.getLong("videoId"),
    season = o.getInt("season"),
    number = o.getInt("number"),
    title = o.text("title"),
    overview = o.text("overview"),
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
    overview = o.text("overview"),
    // The list of shows only counts episodes; a show's own page lists them.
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

/** Who is signed in, or null. */
suspend fun Session.user(): User? = json("/auth/state").optJSONObject("user")?.let { user ->
    val subtitles = user.optJSONObject("prefs")?.optJSONObject("subtitles")
    User(
        name = user.getString("name"),
        mainSubtitles = subtitles?.text("main"),
        secondSubtitles = subtitles?.text("second"),
        subtitleSize = subtitles?.text("size") ?: "M",
    )
}

suspend fun Session.home() = json("/home").let {
    Home(it.optJSONArray("continue").each(::watchItem), it.optJSONArray("recentMovies").each(::movie), it.optJSONArray("recentShows").each(::show))
}

suspend fun Session.movies() = list("/movies").each(::movie)
suspend fun Session.shows() = list("/shows").each(::show)
suspend fun Session.movie(id: Long) = movie(json("/movies/$id"))
suspend fun Session.show(id: Long) = show(json("/shows/$id"))

suspend fun Session.media(videoId: Long) = json("/videos/$videoId/media").let { o ->
    Media(
        duration = o.getJSONObject("playback").optDouble("duration", 0.0),
        audio = o.optJSONArray("audio").each { AudioTrack(it.text("lang"), it.text("title"), it.optString("codec"), it.int("channels")) },
        subtitles = o.optJSONArray("subtitles").each { if (it.optBoolean("text")) SubtitleTrack(it.getString("id"), it.text("lang"), it.text("title")) else null }
            .filterNotNull(),
        skips = o.optJSONArray("skips").each { Skip(it.getString("kind"), it.getDouble("start"), it.getDouble("end")) },
        resumeAt = o.optDouble("resumeAt", 0.0),
    )
}

suspend fun Session.cues(videoId: Long, track: String) =
    list("/videos/$videoId/subtitles/$track").each { Cue(it.getDouble("s"), it.getDouble("e"), it.getString("t")) }

suspend fun Session.saveProgress(videoId: Long, position: Double, duration: Double) {
    text("/videos/$videoId/progress", "PUT", JSONObject().put("position", position).put("duration", duration))
}

fun Session.artwork(owner: String, id: Long, kind: String) = url("/images/$owner/$id/$kind")
