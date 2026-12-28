package party.cleo.vendetta.series

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import party.cleo.vendetta.app.AppModel
import party.cleo.vendetta.app.app
import party.cleo.vendetta.app.logErrors
import party.cleo.vendetta.app.showErrors
import party.cleo.vendetta.core.SourceLink

/** What a series is read with, the preferred one first. */
class SourceLinks(private val tracker: String, private var series: String, private val app: AppModel) {
    var all by mutableStateOf(emptyList<SourceLink>())
        private set

    /** `of` once its page says what everything else on this device calls it. */
    fun reload(of: String = series) {
        series = of
        all = app.core.logErrors { sourceLinks(tracker, series) }.orEmpty()
    }
    /** One that is linked already becomes the preferred one. */
    fun link(link: SourceLink) {
        app.core.showErrors { linkSource(tracker, series, link) }
        sourceFound()
    }
    /** One was linked by itself. */
    fun sourceFound() {
        app.linksChanged()
        reload()
    }
    fun unlink(link: SourceLink) {
        app.core.showErrors { unlinkSource(tracker, series, link) }
        sourceFound()
    }
}
