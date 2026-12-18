@file:OptIn(UnstableApi::class)

package flux.tv

import android.content.Context
import androidx.annotation.OptIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.Locale

/** "fre", "fra" and "fr" are all "fr". */
fun langCode(raw: String?): String? = raw?.takeIf { it.isNotBlank() && it != "und" }?.let { Util.normalizeLanguageCode(it) }

/** "fr" → "Français": each language named in itself. */
fun langName(raw: String?): String {
    val locale = langCode(raw)?.let(Locale::forLanguageTag) ?: return "Unknown"
    return locale.getDisplayLanguage(locale).replaceFirstChar { it.titlecase(locale) }.ifEmpty { raw.orEmpty() }
}

// Saving where someone stopped must outlive the screen that asked for it.
private val saver = CoroutineScope(Dispatchers.IO + SupervisorJob())

/**
 * One film or episode being played. The file is played as it is, straight from
 * the server; only when this television cannot decode its sound, or cannot read
 * the file at all, does the server repackage it with stereo AAC. A repackaged
 * stream cannot be seeked, so each seek asks for a new one from that point.
 */
class Playback(context: Context, private val session: Session, private val videoId: Long, val media: Media, start: Double) {
    val player: ExoPlayer = ExoPlayer.Builder(context)
        .setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory { session.http.newCall(it) }))
        .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true)
        .build()

    var position by mutableDoubleStateOf(start)
        private set
    var duration by mutableDoubleStateOf(media.duration)
        private set
    var playing by mutableStateOf(true)
        private set
    var waiting by mutableStateOf(true)
        private set
    var ended by mutableStateOf(false)
        private set

    /** The first picture of the film is on screen. */
    var started by mutableStateOf(false)
        private set
    var failure by mutableStateOf<String?>(null)
        private set
    var aspect by mutableFloatStateOf(16f / 9f)
        private set
    var audio by mutableIntStateOf(media.audioDefault)
        private set

    /** Where the repackaged stream starts, in seconds; null while the file plays as it is. */
    private var repackagedFrom: Double? = null

    private val listener = object : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            waiting = state == Player.STATE_BUFFERING
            if (state == Player.STATE_ENDED) ended = true
        }

        override fun onRenderedFirstFrame() {
            started = true
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            playing = playWhenReady
        }

        override fun onVideoSizeChanged(size: VideoSize) {
            if (size.height > 0) aspect = size.width * size.pixelWidthHeightRatio / size.height
        }

        override fun onTracksChanged(tracks: Tracks) {
            if (repackagedFrom != null) return
            val sound = tracks.groups.filter { it.type == C.TRACK_TYPE_AUDIO }
            if (sound.isNotEmpty() && sound.none { it.isSupported }) repackage()
            sound.indexOfFirst { it.isSelected }.takeIf { it >= 0 }?.let { audio = it }
        }

        override fun onPlayerError(error: PlaybackException) {
            // One more chance through the server before giving up.
            if (repackagedFrom == null) repackage() else failure = error.message ?: "This file cannot be played"
        }
    }

    init {
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            // Subtitles are drawn by the app, two lines at once, from the server's cues.
            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
            // The film's own language plays, whatever the file puts first.
            .setPreferredAudioLanguage(langCode(media.audio.getOrNull(media.audioDefault)?.lang))
            .build()
        player.addListener(listener)
        player.playWhenReady = true
        load(start)
    }

    private fun load(at: Double) {
        if (repackagedFrom == null) {
            player.setMediaItem(MediaItem.fromUri(session.url("/videos/$videoId/stream")), (at * 1000).toLong())
        } else {
            repackagedFrom = at
            player.setMediaItem(MediaItem.fromUri(session.url("/videos/$videoId/remux?t=%.3f&a=$audio".format(Locale.ROOT, at))))
        }
        player.prepare()
    }

    private fun repackage() {
        repackagedFrom = position
        load(position)
    }

    /** Called a few times a second while the player is on screen. */
    fun tick() {
        if (player.playbackState == Player.STATE_IDLE) return
        position = (repackagedFrom ?: 0.0) + player.currentPosition / 1000.0
        if (repackagedFrom == null && player.duration != C.TIME_UNSET) duration = player.duration / 1000.0
    }

    fun toggle() {
        player.playWhenReady = !player.playWhenReady
        if (!player.playWhenReady) save()
    }

    fun pause() {
        player.playWhenReady = false
        save()
    }

    fun seek(to: Double) {
        position = to.coerceIn(0.0, (duration - 2).coerceAtLeast(0.0))
        if (repackagedFrom == null) player.seekTo((position * 1000).toLong()) else load(position)
    }

    /** `n` counts the file's audio tracks in order, as the server lists them. */
    fun selectAudio(n: Int) {
        audio = n
        val group = player.currentTracks.groups.filter { it.type == C.TRACK_TYPE_AUDIO }.getOrNull(n)
        when {
            repackagedFrom != null -> load(position)
            group == null || !group.isSupported -> repackage()
            else -> player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
                .setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, 0))
                .build()
        }
    }

    fun save() {
        val at = if (ended) duration else position
        if (at <= 0 || duration <= 0) return
        saver.launch {
            try {
                session.saveProgress(videoId, at, duration)
            } catch (_: IOException) {
                // The next save, a few seconds on, carries the same information.
            }
        }
    }

    fun release() {
        save()
        player.removeListener(listener)
        player.release()
    }
}

/** Text of every cue on screen at `t`. Cues are sorted by start time. */
fun textAt(cues: List<Cue>, t: Double): String {
    if (cues.isEmpty()) return ""
    var lo = 0
    var hi = cues.size
    while (lo < hi) {
        val mid = (lo + hi) / 2
        if (cues[mid].start <= t) lo = mid + 1 else hi = mid
    }
    // `lo` is the first cue starting after t; overlapping cues sit just before it.
    return (maxOf(0, lo - 4) until lo).map { cues[it] }.filter { it.end > t }.joinToString("\n") { it.text }
}
