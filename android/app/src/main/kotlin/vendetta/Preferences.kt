package vendetta

import android.app.Application
import androidx.preference.EditTextPreference
import androidx.preference.ListPreference
import androidx.preference.MultiSelectListPreference
import androidx.preference.Preference
import androidx.preference.PreferenceGroup
import androidx.preference.PreferenceManager
import androidx.preference.TwoStatePreference
import androidx.preference.children
import eu.kanade.tachiyomi.source.ConfigurableSource
import eu.kanade.tachiyomi.source.Source
import uy.kohesive.injekt.Injekt
import uy.kohesive.injekt.api.get

// A source's preferences, for `Requests`, in Android's own classes. They keep their values themselves.

internal fun preferences(source: Source): List<Preference> {
    val app = Injekt.get<Application>()
    val manager = PreferenceManager(app).apply { sharedPreferencesName = "source_${source.id}" }
    val screen = manager.createPreferenceScreen(app)
    // Only what belongs to the manager's own screen counts as shown.
    manager.setPreferences(screen)
    (source as ConfigurableSource).setupPreferenceScreen(screen)
    return screen.settings().toList()
}

/** Groups only have a heading for the settings in them. */
private fun PreferenceGroup.settings(): Sequence<Preference> = children.flatMap { if (it is PreferenceGroup) it.settings() else sequenceOf(it) }

internal val Preference.current: Any?
    get() = when (this) {
        is TwoStatePreference -> isChecked
        is EditTextPreference -> text
        is ListPreference -> value
        is MultiSelectListPreference -> values
        else -> null
    }

@Suppress("UNCHECKED_CAST")
internal fun Preference.save(new: Any) {
    when (this) {
        is TwoStatePreference -> isChecked = new as Boolean
        is EditTextPreference -> text = new as String
        is ListPreference -> value = new as String
        is MultiSelectListPreference -> values = new as Set<String>
    }
}
