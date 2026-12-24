package party.cleo.vendetta.series

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.attempt
import party.cleo.vendetta.app.quietly
import party.cleo.vendetta.core.SourceLink

/** What a series is read with, the preferred one first. */
class SourceLinks(private val tracker: String, private val series: String, private val app: AppModel) {
    var all by mutableStateOf(emptyList<SourceLink>())
        private set

    init { reload() }

    fun reload() { all = app.core.quietly { sourceLinks(tracker, series) }.orEmpty() }
    /** One that is linked already becomes the preferred one. */
    fun link(link: SourceLink) {
        app.core.attempt { linkSource(tracker, series, link) }
        app.linksChanged()
        reload()
    }
    fun unlink(link: SourceLink) {
        app.core.attempt { unlinkSource(tracker, series, link) }
        app.linksChanged()
        reload()
    }
}
