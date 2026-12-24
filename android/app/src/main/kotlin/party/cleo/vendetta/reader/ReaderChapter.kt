package party.cleo.vendetta.reader

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Job
import party.cleo.vendetta.core.Chapter
import party.cleo.vendetta.core.ChapterLookup
import party.cleo.vendetta.core.CoreException
import party.cleo.vendetta.core.SourceChapter
import party.cleo.vendetta.core.SourceLink

/** A chapter that was opened, or is about to be. */
class ReaderChapter(val chapter: Chapter) {
    sealed interface State {
        data object Loading : State
        class Failed(val error: CoreException) : State
        /** No source has an obvious counterpart, so the reader picks one. */
        data object Unsure : State
        data object Ready : State
    }

    var state by mutableStateOf<State>(State.Loading)
    var pages by mutableStateOf(emptyList<ReaderPage>())
    /** How many the source sent, with the hidden ones. */
    var total = 0
    /** What the last source that was asked has. */
    var lookup by mutableStateOf<ChapterLookup?>(null)
    /** Where it comes from. Tried first when it loads again. */
    var link by mutableStateOf<SourceLink?>(null)
    var found by mutableStateOf<SourceChapter?>(null)
    /** Its website. Known a moment after it opened. */
    var address by mutableStateOf<String?>(null)
    var isFinished = false
    /** The reader said just now which one it is, so a download may be of another. */
    var isPicked = false
    /** Came into view from its last page, by going back. Seeing its end then doesn't mean it was read. */
    var isFromEnd = false
    var work: Job? = null

    val id get() = chapter.id
    val isReady get() = state == State.Ready
}
