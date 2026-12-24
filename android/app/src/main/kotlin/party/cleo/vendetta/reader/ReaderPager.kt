package party.cleo.vendetta.reader

/** The place between two chapters. One side is null where nothing has been opened yet. */
data class ReaderTurn(val before: String?, val after: String?) {
    /** Whether this is the same place, now that more chapters are open. */
    fun became(other: ReaderTurn) = before != null && before == other.before || after != null && after == other.after
}

/** What shows the pages. The model tells it where to go, and it tells the model where it is. */
interface ReaderPager {
    /** [offset] is how far down the page the middle of the screen should be; 0 shows its top. */
    fun go(page: ReaderPage, offset: Double)
    fun turn(step: Int)
    /** A page has another size than was thought. */
    fun measured(page: ReaderPage)
}
