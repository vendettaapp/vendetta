// Made by scripts/texts.ts from texts/*.toml. Don't edit it.
// swiftlint:disable all

/// Every text of the app, in its language. The names are the same on Android and in the core.
nonisolated enum T {
    enum app {
        /// English
        static var languageName: String { Texts.get(0) }
        /// Vendetta can't open its library
        static var vendettaCantOpenItsLibrary: String { Texts.get(1) }
    }
    enum librarySort {
        /// Last Changed
        static var updated: String { Texts.get(2) }
        /// Last Read
        static var read: String { Texts.get(3) }
        /// Date Added
        static var added: String { Texts.get(4) }
        /// Newest Chapter
        static var released: String { Texts.get(5) }
        /// Most Unread
        static var unread: String { Texts.get(6) }
        /// Title
        static var title: String { Texts.get(7) }
        /// Score
        static var score: String { Texts.get(8) }
    }
    enum chapterFilter {
        /// All
        static var all: String { Texts.get(9) }
        /// Unread
        static var unread: String { Texts.get(10) }
        /// Bookmarked
        static var bookmarked: String { Texts.get(11) }
        /// Downloaded
        static var downloaded: String { Texts.get(12) }
    }
    enum library {
        /// Type
        static var type: String { Texts.get(13) }
        /// Publication
        static var publication: String { Texts.get(14) }
        /// No Category
        static var noCategory: String { Texts.get(15) }
        /// No Source
        static var noSource: String { Texts.get(16) }
        /// Other
        static var other: String { Texts.get(17) }
        /// Progress
        static var progress: String { Texts.get(18) }
        /// New Chapters
        static var newChapters: String { Texts.get(19) }
        /// Caught Up
        static var caughtUp: String { Texts.get(20) }
        /// Not Started
        static var notStarted: String { Texts.get(21) }
        /// Categories
        static var categories: String { Texts.get(22) }
        /// Genres
        static var genres: String { Texts.get(23) }
        /// Reading Source
        static var readingSource: String { Texts.get(24) }
        /// More Than One Place
        static var moreThanOnePlace: String { Texts.get(25) }
        /// Saved In
        static var savedIn: String { Texts.get(26) }
        /// More
        static var more: String { Texts.get(27) }
        /// Has Downloads
        static var hasDownloads: String { Texts.get(28) }
        /// Has a Source
        static var hasASource: String { Texts.get(29) }
        /// Has Several Sources
        static var hasSeveralSources: String { Texts.get(30) }
        /// Has a Score
        static var hasAScore: String { Texts.get(31) }
        /// Score
        static var score: String { Texts.get(32) }
        /// Status
        static var status: String { Texts.get(33) }
        /// All
        static var all: String { Texts.get(34) }
        /// Start Reading
        static var startReading: String { Texts.get(35) }
        /// Reading
        static var reading: String { Texts.get(36) }
        /// Rereading
        static var rereading: String { Texts.get(37) }
        /// Completed
        static var completed: String { Texts.get(38) }
        /// On hold
        static var onHold: String { Texts.get(39) }
        /// Dropped
        static var dropped: String { Texts.get(40) }
        /// Plan to read
        static var planToRead: String { Texts.get(41) }
        /// This tracker has no login
        static var thisTrackerHasNoLogin: String { Texts.get(42) }
        /// Continue: {chapter}, page {page}
        static func continuePage(chapter: some CustomStringConvertible, page: some CustomStringConvertible) -> String { Texts.get(43, nil as Int?, ["chapter": chapter.description, "page": page.description]) }
        /// Continue: {chapter}
        static func continueChapter(chapter: some CustomStringConvertible) -> String { Texts.get(44, nil as Int?, ["chapter": chapter.description]) }
        /// Page {page} of {pages}
        static func pageOf(page: some CustomStringConvertible, pages: some CustomStringConvertible) -> String { Texts.get(45, nil as Int?, ["page": page.description, "pages": pages.description]) }
        /// Ch. {chapter} · {count} new
        static func withNew(_ count: some BinaryInteger, chapter: some CustomStringConvertible) -> String { Texts.get(46, count, ["count": Texts.number(count), "chapter": chapter.description]) }
        /// Ch. {chapter}
        static func chapterShort(chapter: some CustomStringConvertible) -> String { Texts.get(47, nil as Int?, ["chapter": chapter.description]) }
        /// Your {tracker} library
        static func yoursOn(tracker: some CustomStringConvertible) -> String { Texts.get(48, nil as Int?, ["tracker": tracker.description]) }
        /// {count} changes waiting to be sent
        static func changesWaiting(_ count: some BinaryInteger) -> String { Texts.get(49, count, ["count": Texts.number(count)]) }
        /// Search All of {tracker}
        static func searchAll(tracker: some CustomStringConvertible) -> String { Texts.get(50, nil as Int?, ["tracker": tracker.description]) }
        /// Remove {title} from your library?
        static func removeQuestion(title: some CustomStringConvertible) -> String { Texts.get(51, nil as Int?, ["title": title.description]) }
        /// This also deletes your progress, score, notes and list entries for it on {tracker}.
        static func removeText(tracker: some CustomStringConvertible) -> String { Texts.get(52, nil as Int?, ["tracker": tracker.description]) }
        /// Chapters read adds up the last chapter number of each series.
        static var statisticsText: String { Texts.get(53) }
        /// Only counts series that match your filters.
        static var statisticsPartial: String { Texts.get(54) }
        /// Chapter {number}
        static func chapter(number: some CustomStringConvertible) -> String { Texts.get(55, nil as Int?, ["number": number.description]) }
        /// Chapter {number} of {total}
        static func chapterOf(number: some CustomStringConvertible, total: some CustomStringConvertible) -> String { Texts.get(56, nil as Int?, ["number": number.description, "total": total.description]) }
        /// Not started · latest is {number}
        static func notStartedLatest(number: some CustomStringConvertible) -> String { Texts.get(57, nil as Int?, ["number": number.description]) }
        /// {count} unread
        static func unread(_ count: some BinaryInteger) -> String { Texts.get(58, count, ["count": Texts.number(count)]) }
        /// of {total}
        static func ofTotal(total: some CustomStringConvertible) -> String { Texts.get(59, nil as Int?, ["total": total.description]) }
        /// Username or Email
        static var usernameOrEmail: String { Texts.get(60) }
        /// Token
        static var token: String { Texts.get(61) }
        /// Password
        static var password: String { Texts.get(62) }
        /// Get a Token
        static var getAToken: String { Texts.get(63) }
        /// Create an Account
        static var createAnAccount: String { Texts.get(64) }
        /// Sign In
        static var signIn: String { Texts.get(65) }
        /// Account
        static var account: String { Texts.get(66) }
        /// Sign Out
        static var signOut: String { Texts.get(67) }
        /// Sign in to see what you're reading, and to save your progress and scores.
        static var signInToSeeWhat: String { Texts.get(68) }
        /// Library
        static var library: String { Texts.get(69) }
        /// History
        static var history: String { Texts.get(70) }
        /// Search your library
        static var searchYourLibrary: String { Texts.get(71) }
        /// You're signed out. Changes stay on this device.
        static var youreSignedOutChangesStay: String { Texts.get(72) }
        /// No matches
        static var noMatches: String { Texts.get(73) }
        /// Nothing here yet
        static var nothingHereYet: String { Texts.get(74) }
        /// Try another title or filter.
        static var tryAnotherTitleOrFilter: String { Texts.get(75) }
        /// Series you track appear here.
        static var seriesYouTrackAppearHere: String { Texts.get(76) }
        /// Select None
        static var selectNone: String { Texts.get(77) }
        /// Select All
        static var selectAll: String { Texts.get(78) }
        /// Filter
        static var filter: String { Texts.get(79) }
        /// Select
        static var select: String { Texts.get(80) }
        /// Open at Random
        static var openAtRandom: String { Texts.get(81) }
        /// Sort By
        static var sortBy: String { Texts.get(82) }
        /// Sort by
        static var sortBy2: String { Texts.get(83) }
        /// Reverse Order
        static var reverseOrder: String { Texts.get(84) }
        /// Group By
        static var groupBy: String { Texts.get(85) }
        /// Statistics
        static var statistics: String { Texts.get(86) }
        /// Categories…
        static var categories2: String { Texts.get(87) }
        /// Remove…
        static var remove: String { Texts.get(88) }
        /// Delete This Shelf
        static var deleteThisShelf: String { Texts.get(89) }
        /// Series
        static var series: String { Texts.get(90) }
        /// Chapters read
        static var chaptersRead: String { Texts.get(91) }
        /// Unread in Reading
        static var unreadInReading: String { Texts.get(92) }
        /// Average score
        static var averageScore: String { Texts.get(93) }
        /// Scored
        static var scored: String { Texts.get(94) }
        /// Waiting to be sent
        static var waitingToBeSent: String { Texts.get(95) }
        /// Add to Library
        static var addToLibrary: String { Texts.get(96) }
        /// Sign In to Track
        static var signInToTrack: String { Texts.get(97) }
        /// Chapter
        static var chapter2: String { Texts.get(98) }
        /// Edits progress
        static var editsProgress: String { Texts.get(99) }
        /// No score
        static var noScore: String { Texts.get(100) }
        /// Last chapter read
        static var lastChapterRead: String { Texts.get(101) }
        /// Volume
        static var volume: String { Texts.get(102) }
        /// None
        static var none: String { Texts.get(103) }
        /// Remove from Library
        static var removeFromLibrary: String { Texts.get(104) }
        /// This also deletes your progress, score, notes and list entries for it on the tracker.
        static var thisAlsoDeletesYourProgress: String { Texts.get(105) }
    }
    enum signIn {
        /// This isn't a token
        static var thisIsntAToken: String { Texts.get(106) }
        /// The name or the password is wrong
        static var theNameOrThePasswordIs: String { Texts.get(107) }
        /// Signing in failed: unexpected answer
        static var signingInFailedUnexpectedAnswer: String { Texts.get(108) }
        /// You make a token on {tracker} and paste it here. It stays on this device.
        static func tokenExplained(tracker: some CustomStringConvertible) -> String { Texts.get(109, nil as Int?, ["tracker": tracker.description]) }
        /// This goes straight to {tracker}. Your password isn't kept.
        static func passwordExplained(tracker: some CustomStringConvertible) -> String { Texts.get(110, nil as Int?, ["tracker": tracker.description]) }
        /// Sign In to {tracker}
        static func title(tracker: some CustomStringConvertible) -> String { Texts.get(111, nil as Int?, ["tracker": tracker.description]) }
        /// Sign out of {tracker}?
        static func outQuestion(tracker: some CustomStringConvertible) -> String { Texts.get(112, nil as Int?, ["tracker": tracker.description]) }
        /// Your library stays on {tracker}.
        static func libraryStays(tracker: some CustomStringConvertible) -> String { Texts.get(113, nil as Int?, ["tracker": tracker.description]) }
        /// {count} changes not yet on {tracker} will be lost.
        static func changesLost(_ count: some BinaryInteger, tracker: some CustomStringConvertible) -> String { Texts.get(114, count, ["count": Texts.number(count), "tracker": tracker.description]) }
    }
    enum backup {
        /// This isn't a Vendetta backup
        static var thisIsntAVendettaBackup: String { Texts.get(115) }
        /// This backup is too large
        static var thisBackupIsTooLarge: String { Texts.get(116) }
        /// This backup is from a newer version of Vendetta. Update the app first
        static var thisBackupIsFromANewer: String { Texts.get(117) }
        /// This backup is damaged: {reason}
        static func damaged(reason: some CustomStringConvertible) -> String { Texts.get(118, nil as Int?, ["reason": reason.description]) }
        /// The signing key of {name} changed since the backup
        static func changedKey(name: some CustomStringConvertible) -> String { Texts.get(119, nil as Int?, ["name": name.description]) }
        /// From {date}: {contents}.
        static func describe(contents: some CustomStringConvertible, date: some CustomStringConvertible) -> String { Texts.get(120, nil as Int?, ["contents": contents.description, "date": date.description]) }
        /// The backup was restored, except for:
        static var restoredExcept: String { Texts.get(121) }
        /// Restore…
        static var restore: String { Texts.get(122) }
        /// Export…
        static var export: String { Texts.get(123) }
        /// Back Up Now
        static var backUpNow: String { Texts.get(124) }
        /// On This Device
        static var onThisDevice: String { Texts.get(125) }
        /// Export a Backup…
        static var exportABackup: String { Texts.get(126) }
        /// Restoring…
        static var restoring: String { Texts.get(127) }
        /// Restore a Backup…
        static var restoreABackup: String { Texts.get(128) }
        /// Library, categories, history, bookmarks, sources and settings. It has no logins or passwords, but does say what you read. Restoring adds what a backup has to what is here and takes over its settings.
        static var libraryCategoriesHistoryBookmarksSources: String { Texts.get(129) }
        /// Import from Another App…
        static var importFromAnotherApp: String { Texts.get(130) }
        /// Sign in to a tracker to bring a library from Mihon, Aidoku or Paperback.
        static var signInToATracker: String { Texts.get(131) }
        /// Takes the series, progress, history and categories from a backup of Mihon and its forks, Aidoku or Paperback. You see what was found before anything changes.
        static var takesTheSeriesProgressHistory: String { Texts.get(132) }
        /// The backup was saved.
        static var theBackupWasSaved: String { Texts.get(133) }
        /// Restore this backup?
        static var restoreThisBackup: String { Texts.get(134) }
        /// Restore
        static var restore2: String { Texts.get(135) }
        /// Backup
        static var backup: String { Texts.get(136) }
        /// Copies Go To
        static var copiesGoTo: String { Texts.get(137) }
        /// Stop Copying
        static var stopCopying: String { Texts.get(138) }
        /// Copy to a Folder…
        static var copyToAFolder: String { Texts.get(139) }
        /// iCloud Drive, for example. Then they are still there when the app or the phone is gone.
        static var icloudDriveForExampleThen: String { Texts.get(140) }
        /// That is a file. Open the folder that the copies should go to, then tap Open.
        static var thatIsAFileOpen: String { Texts.get(141) }
        /// The backup was restored.
        static var theBackupWasRestored: String { Texts.get(142) }
        /// It also has sections with code of their own for {names}. Code can load anything from that site, so only go on if you trust whoever made this backup.
        static func hasScripts(names: some CustomStringConvertible) -> String { Texts.get(143, nil as Int?, ["names": names.description]) }
    }
    enum readerButton {
        /// Chapters
        static var chapters: String { Texts.get(144) }
        /// Pages
        static var pages: String { Texts.get(145) }
        /// Automatic Reading
        static var automatic: String { Texts.get(146) }
        /// Reader Settings
        static var settings: String { Texts.get(147) }
        /// Reading Mode
        static var mode: String { Texts.get(148) }
        /// Orientation
        static var rotation: String { Texts.get(149) }
        /// Crop Borders
        static var crop: String { Texts.get(150) }
        /// Source
        static var source: String { Texts.get(151) }
        /// Bookmark
        static var bookmark: String { Texts.get(152) }
        /// Comments
        static var comments: String { Texts.get(153) }
        /// Share
        static var share: String { Texts.get(154) }
        /// Each button can only be there once.
        static var eachButtonCanOnlyBeThere: String { Texts.get(155) }
        /// There is only room for {count} buttons.
        static func noRoom(_ count: some BinaryInteger) -> String { Texts.get(156, count, ["count": Texts.number(count)]) }
        /// There is room for {count} buttons. Remove one to add another.
        static func room(_ count: some BinaryInteger) -> String { Texts.get(157, count, ["count": Texts.number(count)]) }
        /// Stop Automatic Reading
        static var stopAutomaticReading: String { Texts.get(158) }
        /// At the Bottom
        static var atTheBottom: String { Texts.get(159) }
        /// What isn't here is in the menu at the top of the reader.
        static var whatIsntHereIsIn: String { Texts.get(160) }
        /// In the Menu
        static var inTheMenu: String { Texts.get(161) }
        /// Reset Reader Buttons
        static var resetReaderButtons: String { Texts.get(162) }
        /// Reader Buttons
        static var readerButtons: String { Texts.get(163) }
    }
    enum filters {
        /// Yes
        static var yes: String { Texts.get(164) }
        /// No
        static var no: String { Texts.get(165) }
        /// Any
        static var any: String { Texts.get(166) }
        /// Default
        static var `default`: String { Texts.get(167) }
        /// Ongoing
        static var ongoing: String { Texts.get(168) }
        /// Completed
        static var completed: String { Texts.get(169) }
        /// Licensed
        static var licensed: String { Texts.get(170) }
        /// Publishing Finished
        static var finished: String { Texts.get(171) }
        /// Cancelled
        static var cancelled: String { Texts.get(172) }
        /// On hiatus
        static var onHiatus: String { Texts.get(173) }
        /// Not {name}
        static func not(name: some CustomStringConvertible) -> String { Texts.get(174, nil as Int?, ["name": name.description]) }
        /// {count} included
        static func included(_ count: some BinaryInteger) -> String { Texts.get(175, count, ["count": Texts.number(count)]) }
        /// {count} excluded
        static func excluded(_ count: some BinaryInteger) -> String { Texts.get(176, count, ["count": Texts.number(count)]) }
        /// {name} from
        static func from(name: some CustomStringConvertible) -> String { Texts.get(177, nil as Int?, ["name": name.description]) }
        /// {name} to
        static func to(name: some CustomStringConvertible) -> String { Texts.get(178, nil as Int?, ["name": name.description]) }
        /// Filters
        static var filters: String { Texts.get(179) }
        /// Save Search
        static var saveSearch: String { Texts.get(180) }
        /// Save This Search…
        static var saveThisSearch: String { Texts.get(181) }
        /// Saved searches
        static var savedSearches: String { Texts.get(182) }
        /// Save as Shelf…
        static var saveAsShelf: String { Texts.get(183) }
        /// It stands next to your categories, and holds whatever matches. Hold it there to delete it.
        static var itStandsNextToYour: String { Texts.get(184) }
        /// New Shelf
        static var newShelf: String { Texts.get(185) }
        /// Apply
        static var apply: String { Texts.get(186) }
        /// Included
        static var included2: String { Texts.get(187) }
        /// Excluded
        static var excluded2: String { Texts.get(188) }
    }
    enum chapters {
        /// Chapters
        static var chapters: String { Texts.get(189) }
        /// No Source Yet
        static var noSourceYet: String { Texts.get(190) }
        /// About
        static var about: String { Texts.get(191) }
        /// Oneshot
        static var oneshot: String { Texts.get(192) }
        /// This tracker has no chapter lists. Link a source at the top, and its chapters show here.
        static var noSourceText: String { Texts.get(193) }
        /// Vol. {volume}, Chapter {number}
        static func volumeChapter(number: some CustomStringConvertible, volume: some CustomStringConvertible) -> String { Texts.get(194, nil as Int?, ["number": number.description, "volume": volume.description]) }
        /// Chapter {number}
        static func chapter(number: some CustomStringConvertible) -> String { Texts.get(195, nil as Int?, ["number": number.description]) }
        /// Volume {number}
        static func volume(number: some CustomStringConvertible) -> String { Texts.get(196, nil as Int?, ["number": number.description]) }
        /// Your progress goes back from chapter {from} to {to}.
        static func goesBack(from: some CustomStringConvertible, to: some CustomStringConvertible) -> String { Texts.get(197, nil as Int?, ["from": from.description, "to": to.description]) }
        /// Read
        static var readIt: String { Texts.get(198) }
        /// Read
        static var isRead: String { Texts.get(199) }
        /// Download
        static var downloadIt: String { Texts.get(200) }
        /// Link Source
        static var linkASource: String { Texts.get(201) }
        /// Oldest
        static var oldest: String { Texts.get(202) }
        /// Newest
        static var newest: String { Texts.get(203) }
        /// No chapters
        static var noChapters: String { Texts.get(204) }
        /// Nothing is out in this language yet.
        static var nothingIsOutInThis: String { Texts.get(205) }
        /// Only hidden groups
        static var onlyHiddenGroups: String { Texts.get(206) }
        /// All chapters are from groups you hid.
        static var allChaptersAreFromGroups: String { Texts.get(207) }
        /// All read
        static var allRead: String { Texts.get(208) }
        /// No bookmarks
        static var noBookmarks: String { Texts.get(209) }
        /// No downloads
        static var noDownloads: String { Texts.get(210) }
        /// Select up to Here
        static var selectUpToHere: String { Texts.get(211) }
        /// Read Privately
        static var readPrivately: String { Texts.get(212) }
        /// Details
        static var details: String { Texts.get(213) }
        /// Comments
        static var comments: String { Texts.get(214) }
        /// Remove Bookmark
        static var removeBookmark: String { Texts.get(215) }
        /// Bookmark
        static var bookmark: String { Texts.get(216) }
        /// Mark as Read
        static var markAsRead: String { Texts.get(217) }
        /// Mark Older as Read
        static var markOlderAsRead: String { Texts.get(218) }
        /// Mark as Unread
        static var markAsUnread: String { Texts.get(219) }
        /// Remove Download
        static var removeDownload: String { Texts.get(220) }
        /// Select
        static var select: String { Texts.get(221) }
        /// Language
        static var language: String { Texts.get(222) }
        /// Reverses the order
        static var reversesTheOrder: String { Texts.get(223) }
        /// Chapter options
        static var chapterOptions: String { Texts.get(224) }
        /// Always Keep Ready
        static var alwaysKeepReady: String { Texts.get(225) }
        /// Mark Read
        static var markRead: String { Texts.get(226) }
        /// Mark Unread
        static var markUnread: String { Texts.get(227) }
        /// Bookmarked
        static var bookmarked: String { Texts.get(228) }
        /// Next
        static var next: String { Texts.get(229) }
        /// Then chapters open here.
        static var thenChaptersOpenHere: String { Texts.get(230) }
        /// Last chapter you read
        static var lastChapterYouRead: String { Texts.get(231) }
        /// Mark as Read up to Here
        static var markAsReadUpTo: String { Texts.get(232) }
        /// This also adds the series to your library.
        static var thisAlsoAddsTheSeries: String { Texts.get(233) }
        /// Releases
        static var releases: String { Texts.get(234) }
        /// Unknown group
        static var unknownGroup: String { Texts.get(235) }
        /// Official
        static var official: String { Texts.get(236) }
    }
    enum comments {
        /// This is no place for comments
        static var thisIsNoPlaceForComments: String { Texts.get(237) }
        /// Comments
        static var comments: String { Texts.get(238) }
        /// Comments are turned off.
        static var commentsAreTurnedOff: String { Texts.get(239) }
        /// Choose Series…
        static var chooseSeries: String { Texts.get(240) }
        /// Look for It…
        static var lookForIt: String { Texts.get(241) }
        /// Wrong Series?
        static var wrongSeries: String { Texts.get(242) }
        /// Write a Comment
        static var writeAComment: String { Texts.get(243) }
        /// It isn't clear which series on {name} this is.
        static func unsure(name: some CustomStringConvertible) -> String { Texts.get(244, nil as Int?, ["name": name.description]) }
        /// {name} doesn't seem to have this series.
        static func missingSeries(name: some CustomStringConvertible) -> String { Texts.get(245, nil as Int?, ["name": name.description]) }
        /// {name} doesn't have this chapter.
        static func noChapter(name: some CustomStringConvertible) -> String { Texts.get(246, nil as Int?, ["name": name.description]) }
        /// {name} doesn't have this series.
        static func noSeries(name: some CustomStringConvertible) -> String { Texts.get(247, nil as Int?, ["name": name.description]) }
        /// No comments on {name} yet.
        static func noneYet(name: some CustomStringConvertible) -> String { Texts.get(248, nil as Int?, ["name": name.description]) }
        /// Comments on {name}
        static func onProvider(name: some CustomStringConvertible) -> String { Texts.get(249, nil as Int?, ["name": name.description]) }
        /// {count} comments on {name}
        static func countOnProvider(_ count: some BinaryInteger, name: some CustomStringConvertible) -> String { Texts.get(250, count, ["count": Texts.number(count), "name": name.description]) }
        /// {count} more answers
        static func moreAnswers(_ count: some BinaryInteger) -> String { Texts.get(251, count, ["count": Texts.number(count)]) }
        /// {count} likes
        static func likes(_ count: some BinaryInteger) -> String { Texts.get(252, count, ["count": Texts.number(count)]) }
        /// Looking on {name}…
        static func lookingOn(name: some CustomStringConvertible) -> String { Texts.get(253, nil as Int?, ["name": name.description]) }
        /// Copy Text
        static var copyText: String { Texts.get(254) }
        /// Picture
        static var picture: String { Texts.get(255) }
        /// Look for It Again
        static var lookForItAgain: String { Texts.get(256) }
        /// On Series
        static var onSeries: String { Texts.get(257) }
        /// On Chapters
        static var onChapters: String { Texts.get(258) }
        /// They show whichever tracker you use. Swipe one to remove it.
        static var theyShowOnEveryTracker: String { Texts.get(259) }
        /// Best
        static var best: String { Texts.get(260) }
        /// Newest
        static var newest: String { Texts.get(261) }
        /// {count} agree
        static func agree(_ count: some BinaryInteger) -> String { Texts.get(262, count, ["count": Texts.number(count)]) }
        /// {count} disagree
        static func disagree(_ count: some BinaryInteger) -> String { Texts.get(263, count, ["count": Texts.number(count)]) }
        /// {count} answers
        static func answers(_ count: some BinaryInteger) -> String { Texts.get(264, count, ["count": Texts.number(count)]) }
    }
    enum covers {
        /// That picture isn't kept anymore
        static var thatPictureIsntKeptAnymore: String { Texts.get(265) }
        /// Your Picture
        static var yourPicture: String { Texts.get(266) }
        /// Share or Save
        static var shareOrSave: String { Texts.get(267) }
        /// Cover
        static var cover: String { Texts.get(268) }
        /// Use as Cover
        static var useAsCover: String { Texts.get(269) }
        /// In Use
        static var inUse: String { Texts.get(270) }
        /// Back to the Usual Cover
        static var backToTheUsualCover: String { Texts.get(271) }
    }
    enum downloads {
        /// Next Chapter
        static var nextChapter: String { Texts.get(272) }
        /// Next 5
        static var next5: String { Texts.get(273) }
        /// Next 10
        static var next10: String { Texts.get(274) }
        /// The Only One Left
        static var theOnlyOneLeft: String { Texts.get(275) }
        /// You're offline. These are your downloads.
        static var youreOfflineTheseAreYourDownloads: String { Texts.get(276) }
        /// No source is linked
        static var noSourceIsLinked: String { Texts.get(277) }
        /// The sources don't have this chapter, or it isn't clear which one it is
        static var theSourcesDontHaveThisChapter: String { Texts.get(278) }
        /// The source sent something that isn't a picture
        static var theSourceSentSomethingThatIsnt: String { Texts.get(279) }
        /// All {count} Unread
        static func allUnread(_ count: some BinaryInteger) -> String { Texts.get(280, count, ["count": Texts.number(count)]) }
        /// All {count}
        static func allCount(_ count: some BinaryInteger) -> String { Texts.get(281, count, ["count": Texts.number(count)]) }
        /// {chapter} · {number} of {total}
        static func progress(chapter: some CustomStringConvertible, number: some CustomStringConvertible, total: some CustomStringConvertible) -> String { Texts.get(282, nil as Int?, ["chapter": chapter.description, "number": number.description, "total": total.description]) }
        /// Downloading, {done} of {count} pages
        static func downloadingPages(_ count: some BinaryInteger, done: some CustomStringConvertible) -> String { Texts.get(283, count, ["count": Texts.number(count), "done": done.description]) }
        /// Waiting for Wi-Fi
        static var waitingForWiFi: String { Texts.get(284) }
        /// Downloading
        static var downloading: String { Texts.get(285) }
        /// Getting ready
        static var gettingReady: String { Texts.get(286) }
        /// Downloaded
        static var downloaded: String { Texts.get(287) }
        /// Waiting to download
        static var waitingToDownload: String { Texts.get(288) }
        /// Couldn't be downloaded
        static var couldntBeDownloaded: String { Texts.get(289) }
        /// Downloads
        static var downloads: String { Texts.get(290) }
        /// No downloads
        static var noDownloads: String { Texts.get(291) }
        /// Hold a chapter in a series' list to download it.
        static var holdAChapterInA: String { Texts.get(292) }
        /// Resume
        static var resume: String { Texts.get(293) }
        /// Pause
        static var pause: String { Texts.get(294) }
        /// Cancel All
        static var cancelAll: String { Texts.get(295) }
        /// Cancel all downloads?
        static var cancelAllDownloads: String { Texts.get(296) }
        /// Cancel Downloads
        static var cancelDownloads: String { Texts.get(297) }
        /// What is already here stays.
        static var whatIsAlreadyHereStays: String { Texts.get(298) }
        /// Download Next
        static var downloadNext: String { Texts.get(299) }
        /// Open Series
        static var openSeries: String { Texts.get(300) }
        /// Paused
        static var paused: String { Texts.get(301) }
        /// Waiting
        static var waiting: String { Texts.get(302) }
        /// On This Device
        static var onThisDevice: String { Texts.get(303) }
        /// Delete All Downloads
        static var deleteAllDownloads: String { Texts.get(304) }
        /// Delete all downloads?
        static var deleteAllDownloads2: String { Texts.get(305) }
        /// Delete All
        static var deleteAll: String { Texts.get(306) }
        /// The source sent something that isn't a picture.
        static var theSourceSentSomethingThat: String { Texts.get(307) }
        /// Remove Downloads
        static var removeDownloads: String { Texts.get(308) }
    }
    enum everything {
        /// Sources
        static var sources: String { Texts.get(309) }
        /// All your reading sources in one place, with a library on this device that also shows what your trackers have.
        static var allYourReadingSourcesInOne: String { Texts.get(310) }
        /// Home
        static var home: String { Texts.get(311) }
        /// This Device
        static var thisDevice: String { Texts.get(312) }
        /// This source isn't installed anymore
        static var thisSourceIsntInstalledAnymore: String { Texts.get(313) }
        /// This series isn't from a reading source
        static var thisSeriesIsntFromAReading: String { Texts.get(314) }
        /// All Sources
        static var allSources: String { Texts.get(315) }
        /// Source
        static var source: String { Texts.get(316) }
        /// New Chapters
        static var newChapters: String { Texts.get(317) }
        /// Continue Reading
        static var continueReading: String { Texts.get(318) }
        /// Add sources to search and read them all from here.
        static var addSourcesToSearchAndRead: String { Texts.get(319) }
        /// A tracker finds new series and keeps your library safe with an account. You can also go without one, and only use sources.
        static var aTrackerFindsNewSeriesAnd: String { Texts.get(320) }
        /// No Sources Yet
        static var noSourcesYet: String { Texts.get(321) }
        /// Welcome to Vendetta
        static var welcomeToVendetta: String { Texts.get(322) }
        /// Add Sources
        static var addSources: String { Texts.get(323) }
        /// Add a Tracker
        static var addATracker: String { Texts.get(324) }
        /// Popular
        static var popular: String { Texts.get(325) }
        /// Latest
        static var latest: String { Texts.get(326) }
        /// Search and Filter
        static var searchAndFilter: String { Texts.get(327) }
        /// It took too long to answer
        static var itTookTooLongToAnswer: String { Texts.get(328) }
        /// Open Page
        static var openPage: String { Texts.get(329) }
        /// Share
        static var share: String { Texts.get(330) }
        /// Status
        static var status: String { Texts.get(331) }
        /// Light
        static var light: String { Texts.get(332) }
        /// Dark
        static var dark: String { Texts.get(333) }
        /// Black
        static var black: String { Texts.get(334) }
        /// The filters of {source} didn't load. {reason}
        static func filtersFailed(reason: some CustomStringConvertible, source: some CustomStringConvertible) -> String { Texts.get(335, nil as Int?, ["reason": reason.description, "source": source.description]) }
        /// Couldn't search {sources}
        static func couldntSearch(sources: some CustomStringConvertible) -> String { Texts.get(336, nil as Int?, ["sources": sources.description]) }
        /// Multilingual
        static var multilingual: String { Texts.get(337) }
        /// Search all sources
        static var searchAllSources: String { Texts.get(338) }
        /// There are no sources yet. Add some in Settings › Reading Sources.
        static var noSourcesNote: String { Texts.get(339) }
    }
    enum dates {
        /// Next chapter expected around {weekday}
        static func expectedOnWeekday(weekday: some CustomStringConvertible) -> String { Texts.get(340, nil as Int?, ["weekday": weekday.description]) }
        /// Next chapter expected around {day} {month}
        static func expectedOnDate(day: some CustomStringConvertible, month: some CustomStringConvertible) -> String { Texts.get(341, nil as Int?, ["day": day.description, "month": month.description]) }
        /// Thursday
        static var thursday: String { Texts.get(342) }
        /// Friday
        static var friday: String { Texts.get(343) }
        /// Saturday
        static var saturday: String { Texts.get(344) }
        /// Sunday
        static var sunday: String { Texts.get(345) }
        /// Monday
        static var monday: String { Texts.get(346) }
        /// Tuesday
        static var tuesday: String { Texts.get(347) }
        /// Wednesday
        static var wednesday: String { Texts.get(348) }
        /// January
        static var january: String { Texts.get(349) }
        /// February
        static var february: String { Texts.get(350) }
        /// March
        static var march: String { Texts.get(351) }
        /// April
        static var april: String { Texts.get(352) }
        /// May
        static var may: String { Texts.get(353) }
        /// June
        static var june: String { Texts.get(354) }
        /// July
        static var july: String { Texts.get(355) }
        /// August
        static var august: String { Texts.get(356) }
        /// September
        static var september: String { Texts.get(357) }
        /// October
        static var october: String { Texts.get(358) }
        /// November
        static var november: String { Texts.get(359) }
        /// December
        static var december: String { Texts.get(360) }
        /// Next chapter expected any day now
        static var nextChapterExpectedAnyDayNow: String { Texts.get(361) }
        /// Next chapter expected around tomorrow
        static var nextChapterExpectedAroundTomorrow: String { Texts.get(362) }
    }
    enum sources {
        /// Off
        static var isOff: String { Texts.get(363) }
        /// Repositories need an address that starts with https://
        static var repositoriesNeedAnAddressThatStarts: String { Texts.get(364) }
        /// The file is too large
        static var theFileIsTooLarge: String { Texts.get(365) }
        /// This source isn't installed
        static var thisSourceIsntInstalled: String { Texts.get(366) }
        /// No repository offers this source
        static var noRepositoryOffersThisSource: String { Texts.get(367) }
        /// The repository sent another source than it promised
        static var theRepositorySentAnotherSourceThan: String { Texts.get(368) }
        /// This repository only has the older kind of index. Vendetta needs one that also offers an index.pb
        static var thisRepositoryOnlyHasTheOlder: String { Texts.get(369) }
        /// This repository has no sources that Vendetta can run
        static var thisRepositoryHasNoSourcesThat: String { Texts.get(370) }
        /// This isn't a source repository. Its address usually ends with index.pb
        static var thisIsntASourceRepositoryIts: String { Texts.get(371) }
        /// This link belongs to a server. Link the series again
        static var thisLinkBelongsToAServer: String { Texts.get(372) }
        /// This version of Vendetta can't run sources itself
        static var thisVersionOfVendettaCantRun: String { Texts.get(373) }
        /// Connect a Suwayomi server first
        static var connectASuwayomiServerFirst: String { Texts.get(374) }
        /// This isn't a server address. It looks like 192.168.1.10:4567
        static var thisIsntAServerAddressIt: String { Texts.get(375) }
        /// The server refused the user name or password
        static var theServerRefusedTheUserName: String { Texts.get(376) }
        /// The server wants a user name and password
        static var theServerWantsAUserName: String { Texts.get(377) }
        /// There is no Suwayomi server at this address
        static var thereIsNoSuwayomiServerAt: String { Texts.get(378) }
        /// The server sent an empty answer
        static var theServerSentAnEmptyAnswer: String { Texts.get(379) }
        /// The source's settings changed. Open them again
        static var theSourcesSettingsChangedOpenThem: String { Texts.get(380) }
        /// This link belongs to another kind of server
        static var thisLinkBelongsToAnotherKind: String { Texts.get(381) }
        /// The source failed without saying why
        static var theSourceFailedWithoutSayingWhy: String { Texts.get(382) }
        /// {name} changed its key, so its updates are on hold. If you know why, remove it and add it again
        static func changedKey(name: some CustomStringConvertible) -> String { Texts.get(383, nil as Int?, ["name": name.description]) }
        /// The part that runs sources didn't start: {reason}
        static func didntStart(reason: some CustomStringConvertible) -> String { Texts.get(384, nil as Int?, ["reason": reason.description]) }
        /// {count} hidden
        static func hiddenCount(_ count: some BinaryInteger) -> String { Texts.get(385, count, ["count": Texts.number(count)]) }
        /// {count} for adults only are hidden. “Show Mature Content” in the general settings shows them.
        static func adultsOnly(_ count: some BinaryInteger) -> String { Texts.get(386, count, ["count": Texts.number(count)]) }
        /// {language} · Server
        static func onServer(language: some CustomStringConvertible) -> String { Texts.get(387, nil as Int?, ["language": language.description]) }
        /// Vendetta comes without any. Sources are programs by other people that run inside Vendetta, so only add repositories you trust.
        static var runInside: String { Texts.get(388) }
        /// Vendetta comes without any. Sources are programs by other people that run on your server, so only add repositories you trust.
        static var runOnServer: String { Texts.get(389) }
        /// The part that runs sources stopped working. Restart Vendetta.
        static var thePartThatRunsSources: String { Texts.get(390) }
        /// The app is incomplete.
        static var theAppIsIncomplete: String { Texts.get(391) }
        /// Get Sources
        static var getSources: String { Texts.get(392) }
        /// Source Repositories
        static var sourceRepositories: String { Texts.get(393) }
        /// Add a repository, then get sources from it.
        static var addARepositoryThenGet: String { Texts.get(394) }
        /// Move Series
        static var moveSeries: String { Texts.get(395) }
        /// Links everything you read with one source to another.
        static var linksEverythingYouReadWith: String { Texts.get(396) }
        /// Source Updates
        static var sourceUpdates: String { Texts.get(397) }
        /// Look for Updates Daily
        static var lookForUpdatesDaily: String { Texts.get(398) }
        /// Install Them Automatically
        static var installThemAutomatically: String { Texts.get(399) }
        /// Suwayomi Server
        static var suwayomiServer: String { Texts.get(400) }
        /// Reading Sources
        static var readingSources: String { Texts.get(401) }
        /// Server
        static var server: String { Texts.get(402) }
        /// Address
        static var address: String { Texts.get(403) }
        /// User
        static var user: String { Texts.get(404) }
        /// Disconnect
        static var disconnect: String { Texts.get(405) }
        /// Disconnect the server?
        static var disconnectTheServer: String { Texts.get(406) }
        /// Linked series stay linked for when you connect it again.
        static var linkedSeriesStayLinkedFor: String { Texts.get(407) }
        /// Sources
        static var sources: String { Texts.get(408) }
        /// Languages
        static var languages: String { Texts.get(409) }
        /// Pinned
        static var pinned: String { Texts.get(410) }
        /// Unpin
        static var unpin: String { Texts.get(411) }
        /// Pin
        static var pin: String { Texts.get(412) }
        /// Turn On
        static var turnOn: String { Texts.get(413) }
        /// Turn Off
        static var turnOff: String { Texts.get(414) }
        /// User name
        static var userName: String { Texts.get(415) }
        /// User name, if it has one
        static var userNameIfItHas: String { Texts.get(416) }
        /// Password
        static var password: String { Texts.get(417) }
        /// Connecting…
        static var connecting: String { Texts.get(418) }
        /// Connect
        static var connect: String { Texts.get(419) }
        /// Suwayomi is a free program for your computer or home server. It runs Mihon's sources, and Vendetta reads through it.
        static var suwayomiIsAFreeProgram: String { Texts.get(420) }
        /// Get Suwayomi
        static var getSuwayomi: String { Texts.get(421) }
        /// None
        static var none: String { Texts.get(422) }
        /// Updates
        static var updates: String { Texts.get(423) }
        /// Update All
        static var updateAll: String { Texts.get(424) }
        /// Installed
        static var installed: String { Texts.get(425) }
        /// Available
        static var available: String { Texts.get(426) }
        /// Add a source repository
        static var addASourceRepository: String { Texts.get(427) }
        /// Vendetta comes without any. Sources are made by others, so only add repositories you trust.
        static var vendettaComesWithoutAnySources: String { Texts.get(428) }
        /// Search sources
        static var searchSources: String { Texts.get(429) }
        /// Series linked to it can't be read until it is back.
        static var seriesLinkedToItCant: String { Texts.get(430) }
        /// No longer offered
        static var noLongerOffered: String { Texts.get(431) }
        /// Update
        static var update: String { Texts.get(432) }
        /// Install
        static var install: String { Texts.get(433) }
        /// Add Repository…
        static var addRepository: String { Texts.get(434) }
        /// Add Repository
        static var addRepository2: String { Texts.get(435) }
        /// Enter the address of the repository's index.
        static var enterTheAddressOfThe: String { Texts.get(436) }
        /// Not Working
        static var problems: String { Texts.get(437) }
        /// These failed the last time they were used, or are gone while series still use them.
        static var problemsText: String { Texts.get(438) }
        /// Used by {count} series
        static func neededBy(_ count: some BinaryInteger) -> String { Texts.get(439, count, ["count": Texts.number(count)]) }
        /// Dismiss
        static var dismiss: String { Texts.get(440) }
    }
    enum `import` {
        /// This is a backup of Vendetta itself. Restore it instead
        static var thisIsABackupOfVendetta: String { Texts.get(441) }
        /// This isn't a backup of Vendetta, Mihon, Aidoku or Paperback
        static var thisIsntABackupOfVendetta: String { Texts.get(442) }
        /// This backup is too large
        static var thisBackupIsTooLarge: String { Texts.get(443) }
        /// There are no series in this {app} backup
        static func noSeries(app: some CustomStringConvertible) -> String { Texts.get(444, nil as Int?, ["app": app.description]) }
        /// Import from {app}
        static func fromApp(app: some CustomStringConvertible) -> String { Texts.get(445, nil as Int?, ["app": app.description]) }
        /// They are added to your {tracker} account too. Progress never goes back.
        static func toAccount(tracker: some CustomStringConvertible) -> String { Texts.get(446, nil as Int?, ["tracker": tracker.description]) }
        /// To read them here, get the sources {names}.
        static func getSources(names: some CustomStringConvertible) -> String { Texts.get(447, nil as Int?, ["names": names.description]) }
        /// Imported {series} and {chapters}.
        static func done(chapters: some CustomStringConvertible, series: some CustomStringConvertible) -> String { Texts.get(448, nil as Int?, ["chapters": chapters.description, "series": series.description]) }
        /// Import {count} series?
        static func question(_ count: some BinaryInteger) -> String { Texts.get(449, count, ["count": Texts.number(count)]) }
        /// Import
        static var `import`: String { Texts.get(450) }
        /// Progress never goes back.
        static var progressNeverGoesBack: String { Texts.get(451) }
    }
    enum historyPeriod {
        /// Last Hour
        static var hour: String { Texts.get(452) }
        /// Last 24 Hours
        static var day: String { Texts.get(453) }
        /// Last 7 Days
        static var week: String { Texts.get(454) }
        /// Everything
        static var all: String { Texts.get(455) }
    }
    enum plugins {
        /// The plugin file is damaged: its checksum doesn't match
        static var thePluginFileIsDamagedIts: String { Texts.get(456) }
        /// The plugin contains an unsafe path
        static var thePluginContainsAnUnsafePath: String { Texts.get(457) }
        /// The plugin is too large
        static var thePluginIsTooLarge: String { Texts.get(458) }
        /// The plugin has no manifest.json
        static var thePluginHasNoManifestJson: String { Texts.get(459) }
        /// The plugin isn't the one that the repository describes
        static var thePluginIsntTheOneThat: String { Texts.get(460) }
        /// The plugin has no plugin.js
        static var thePluginHasNoPluginJs: String { Texts.get(461) }
        /// This one is part of the app
        static var thisOneIsPartOfThe: String { Texts.get(462) }
        /// This repository needs a newer version of Vendetta
        static var thisRepositoryNeedsANewerVersion: String { Texts.get(463) }
        /// This isn't a Vendetta repository
        static var thisIsntAVendettaRepository: String { Texts.get(464) }
        /// This repository is already added
        static var thisRepositoryIsAlreadyAdded: String { Texts.get(465) }
        /// Remove the tracker first to install it from another repository
        static var removeTheTrackerFirstToInstall: String { Texts.get(466) }
        /// This repository was removed
        static var thisRepositoryWasRemoved: String { Texts.get(467) }
        /// This repository's signing key changed. Approve it first
        static var thisRepositorysSigningKeyChangedApprove: String { Texts.get(468) }
        /// The file is too large
        static var theFileIsTooLarge: String { Texts.get(469) }
        /// This isn't a web address
        static var thisIsntAWebAddress: String { Texts.get(470) }
        /// Repositories need an https address
        static var repositoriesNeedAnHttpsAddress: String { Texts.get(471) }
        /// Repositories need https addresses
        static var repositoriesNeedHttpsAddresses: String { Texts.get(472) }
        /// The repository's signing key is damaged
        static var theRepositorysSigningKeyIsDamaged: String { Texts.get(473) }
        /// The plugin isn't signed by this repository's publisher
        static var thePluginIsntSignedByThis: String { Texts.get(474) }
    }
    enum settingsScreen {
        /// General
        static var general: String { Texts.get(475) }
        /// Appearance
        static var appearance: String { Texts.get(476) }
        /// Library and Chapters
        static var library: String { Texts.get(477) }
        /// Reader
        static var reader: String { Texts.get(478) }
        /// Reading Sources
        static var sources: String { Texts.get(479) }
        /// Comments
        static var comments: String { Texts.get(480) }
        /// Downloads
        static var downloads: String { Texts.get(481) }
        /// Notifications
        static var notifications: String { Texts.get(482) }
        /// Privacy
        static var privacy: String { Texts.get(483) }
        /// Backup
        static var backup: String { Texts.get(484) }
        /// Storage
        static var storage: String { Texts.get(485) }
        /// About
        static var about: String { Texts.get(486) }
        /// Tracker
        static var tracker: String { Texts.get(487) }
    }
    enum settingsMenu {
        /// Get Sources
        static var getSources: String { Texts.get(488) }
        /// Source Repositories
        static var sourceRepositories: String { Texts.get(489) }
        /// Sources
        static var sources: String { Texts.get(490) }
        /// Languages
        static var languages: String { Texts.get(491) }
        /// Settings of a Source
        static var settingsOfASource: String { Texts.get(492) }
        /// Move Series
        static var moveSeries: String { Texts.get(493) }
        /// Source Updates
        static var sourceUpdates: String { Texts.get(494) }
        /// Files
        static var files: String { Texts.get(495) }
        /// Komga
        static var komga: String { Texts.get(496) }
        /// Suwayomi Server
        static var suwayomiServer: String { Texts.get(497) }
        /// Show Comments From
        static var showCommentsFrom: String { Texts.get(498) }
        /// Back Up Now
        static var backUpNow: String { Texts.get(499) }
        /// Export a Backup
        static var exportABackup: String { Texts.get(500) }
        /// Restore a Backup
        static var restoreABackup: String { Texts.get(501) }
        /// Copy to a Folder
        static var copyToAFolder: String { Texts.get(502) }
        /// Import from Another App
        static var importFromAnotherApp: String { Texts.get(503) }
        /// Chapter Pages
        static var chapterPages: String { Texts.get(504) }
        /// Covers
        static var covers: String { Texts.get(505) }
        /// Lists and Series
        static var listsAndSeries: String { Texts.get(506) }
        /// Keep Pages Up To
        static var keepPagesUpTo: String { Texts.get(507) }
        /// Clear Website Data
        static var clearWebsiteData: String { Texts.get(508) }
        /// Version
        static var version: String { Texts.get(509) }
        /// Licences
        static var licences: String { Texts.get(510) }
        /// Update Trackers
        static var updateTrackers: String { Texts.get(511) }
        /// Log
        static var log: String { Texts.get(512) }
        /// Reset All Settings
        static var resetAllSettings: String { Texts.get(513) }
        /// Tap one for what is only its own: account, theme, tabs, pages, categories and progress.
        static var tapOneForItsOwn: String { Texts.get(514) }
        /// For All Trackers
        static var forAllTrackers: String { Texts.get(515) }
    }
    enum page {
        /// Releasing
        static var releasing: String { Texts.get(516) }
        /// Completed
        static var completed: String { Texts.get(517) }
        /// On Hiatus
        static var onHiatus: String { Texts.get(518) }
        /// Cancelled
        static var cancelled: String { Texts.get(519) }
        /// Upcoming
        static var upcoming: String { Texts.get(520) }
        /// Positive
        static var positive: String { Texts.get(521) }
        /// Mixed
        static var mixed: String { Texts.get(522) }
        /// Negative
        static var negative: String { Texts.get(523) }
        /// Notice
        static var notice: String { Texts.get(524) }
        /// Buttons
        static var buttons: String { Texts.get(525) }
        /// Links
        static var links: String { Texts.get(526) }
        /// Banner
        static var banner: String { Texts.get(527) }
        /// People
        static var people: String { Texts.get(528) }
        /// Comments
        static var comments: String { Texts.get(529) }
        /// Articles
        static var articles: String { Texts.get(530) }
        /// Reviews
        static var reviews: String { Texts.get(531) }
        /// Numbers
        static var numbers: String { Texts.get(532) }
        /// Series
        static var series: String { Texts.get(533) }
        /// Edit Page
        static var editPage: String { Texts.get(534) }
        /// Loading…
        static var loading: String { Texts.get(535) }
        /// Show More
        static var showMore: String { Texts.get(536) }
        /// Search
        static var search: String { Texts.get(537) }
        /// See all
        static var seeAll: String { Texts.get(538) }
        /// Shows all
        static var showsAll: String { Texts.get(539) }
        /// Loading
        static var loading2: String { Texts.get(540) }
        /// Trying…
        static var trying: String { Texts.get(541) }
        /// Try again
        static var tryAgain: String { Texts.get(542) }
    }
    enum news {
        /// New Chapter
        static var newChapter: String { Texts.get(543) }
        /// In a series that you're reading
        static var inASeriesThatYoureReading: String { Texts.get(544) }
        /// Chapter {number} is out
        static func chapterOut(number: some CustomStringConvertible) -> String { Texts.get(545, nil as Int?, ["number": number.description]) }
        /// Chapters {first} and {last} are out
        static func twoOut(first: some CustomStringConvertible, last: some CustomStringConvertible) -> String { Texts.get(546, nil as Int?, ["first": first.description, "last": last.description]) }
        /// Chapters {first} to {last} are out
        static func manyOut(first: some CustomStringConvertible, last: some CustomStringConvertible) -> String { Texts.get(547, nil as Int?, ["first": first.description, "last": last.description]) }
    }
    enum startTab {
        /// First Tab
        static var first: String { Texts.get(548) }
        /// Library
        static var library: String { Texts.get(549) }
        /// Search
        static var search: String { Texts.get(550) }
    }
    enum corners {
        /// Automatic
        static var tracker: String { Texts.get(551) }
        /// Square
        static var square: String { Texts.get(552) }
        /// Slight
        static var small: String { Texts.get(553) }
        /// Rounded
        static var large: String { Texts.get(554) }
    }
    enum chapterTitles {
        /// Shown
        static var shown: String { Texts.get(555) }
        /// Hidden Until Read
        static var unread: String { Texts.get(556) }
        /// Hidden
        static var hidden: String { Texts.get(557) }
    }
    enum marginUse {
        /// Always
        static var always: String { Texts.get(558) }
        /// Only Upright
        static var upright: String { Texts.get(559) }
        /// Only Sideways
        static var sideways: String { Texts.get(560) }
    }
    enum backupEvery {
        /// Never
        static var never: String { Texts.get(561) }
        /// Every Day
        static var day: String { Texts.get(562) }
        /// Every Week
        static var week: String { Texts.get(563) }
    }
    enum afterReading {
        /// Keep It
        static var keep: String { Texts.get(564) }
        /// Delete It
        static var remove: String { Texts.get(565) }
        /// Keep the Last One
        static var keep1: String { Texts.get(566) }
        /// Keep the Last 3
        static var keep3: String { Texts.get(567) }
        /// Keep the Last 5
        static var keep5: String { Texts.get(568) }
    }
    enum unreadMark {
        /// Number
        static var number: String { Texts.get(569) }
        /// Dot
        static var dot: String { Texts.get(570) }
        /// Off
        static var off: String { Texts.get(571) }
    }
    enum libraryGrouping {
        /// Nothing
        static var off: String { Texts.get(572) }
        /// Status
        static var status: String { Texts.get(573) }
        /// Category
        static var category: String { Texts.get(574) }
        /// Type
        static var type: String { Texts.get(575) }
        /// Reading Source
        static var source: String { Texts.get(576) }
    }
    enum volumeKeys {
        /// Turn Pages
        static var on: String { Texts.get(577) }
        /// Turn Pages, Reversed
        static var reversed: String { Texts.get(578) }
        /// Volume
        static var off: String { Texts.get(579) }
    }
    enum stopAfter {
        /// Never
        static var never: String { Texts.get(580) }
        /// 15 Minutes
        static var quarter: String { Texts.get(581) }
        /// 30 Minutes
        static var half: String { Texts.get(582) }
        /// 1 Hour
        static var hour: String { Texts.get(583) }
        /// 2 Hours
        static var twoHours: String { Texts.get(584) }
    }
    enum appIcon {
        /// Default (Vendetta)
        static var v: String { Texts.get(585) }
        /// Mihon-Like (ふくしゅう)
        static var fu: String { Texts.get(586) }
        /// Aidoku-Like (復讐)
        static var fuku: String { Texts.get(587) }
    }
    enum dateStyle {
        /// Time Ago
        static var relative: String { Texts.get(588) }
        /// Date
        static var date: String { Texts.get(589) }
    }
    enum readerMode {
        /// Automatic
        static var automatic: String { Texts.get(590) }
        /// Right to Left
        static var rightToLeft: String { Texts.get(591) }
        /// Left to Right
        static var leftToRight: String { Texts.get(592) }
        /// Top to Bottom
        static var vertical: String { Texts.get(593) }
        /// Long Strip
        static var strip: String { Texts.get(594) }
        /// Long Strip with Gaps
        static var stripWithGaps: String { Texts.get(595) }
    }
    enum tapZones {
        /// Automatic
        static var automatic: String { Texts.get(596) }
        /// Left and Right
        static var sides: String { Texts.get(597) }
        /// L Shape
        static var lshape: String { Texts.get(598) }
        /// Kindle
        static var kindle: String { Texts.get(599) }
        /// Edges
        static var edges: String { Texts.get(600) }
        /// Off
        static var off: String { Texts.get(601) }
    }
    enum tapSize {
        /// Small
        static var small: String { Texts.get(602) }
        /// Medium
        static var medium: String { Texts.get(603) }
        /// Large
        static var large: String { Texts.get(604) }
    }
    enum tapSwap {
        /// Off
        static var none: String { Texts.get(605) }
        /// Left and Right
        static var horizontal: String { Texts.get(606) }
        /// Top and Bottom
        static var vertical: String { Texts.get(607) }
        /// Both
        static var both: String { Texts.get(608) }
    }
    enum pageFit {
        /// Whole Page
        static var screen: String { Texts.get(609) }
        /// Fill Width
        static var width: String { Texts.get(610) }
        /// Fill Height
        static var height: String { Texts.get(611) }
        /// Original Size
        static var original: String { Texts.get(612) }
    }
    enum pageStart {
        /// Where Reading Starts
        static var automatic: String { Texts.get(613) }
        /// Left
        static var left: String { Texts.get(614) }
        /// Center
        static var center: String { Texts.get(615) }
        /// Right
        static var right: String { Texts.get(616) }
    }
    enum widePages {
        /// Show Whole
        static var whole: String { Texts.get(617) }
        /// Fill Height
        static var zoom: String { Texts.get(618) }
        /// Split in Two
        static var split: String { Texts.get(619) }
        /// Rotate
        static var rotate: String { Texts.get(620) }
    }
    enum twoPages {
        /// Never
        static var never: String { Texts.get(621) }
        /// In Landscape
        static var landscape: String { Texts.get(622) }
        /// Always
        static var always: String { Texts.get(623) }
    }
    enum readerBackdrop {
        /// Black
        static var black: String { Texts.get(624) }
        /// Gray
        static var gray: String { Texts.get(625) }
        /// White
        static var white: String { Texts.get(626) }
        /// Automatic
        static var system: String { Texts.get(627) }
        /// Match the Page
        static var page: String { Texts.get(628) }
    }
    enum readerRotation {
        /// Follow the Device
        static var free: String { Texts.get(629) }
        /// Portrait
        static var portrait: String { Texts.get(630) }
        /// Landscape
        static var landscape: String { Texts.get(631) }
    }
    enum settings {
        /// Green goes on, orange goes back, and the rest shows the controls.
        static var greenGoesOnOrangeGoesBack: String { Texts.get(632) }
        /// Pages
        static var pages: String { Texts.get(633) }
        /// Size
        static var size: String { Texts.get(634) }
        /// Start At
        static var startAt: String { Texts.get(635) }
        /// Wide Pages
        static var widePages: String { Texts.get(636) }
        /// Swap the Halves
        static var swapTheHalves: String { Texts.get(637) }
        /// Two Pages
        static var twoPages: String { Texts.get(638) }
        /// First Page Alone
        static var firstPageAlone: String { Texts.get(639) }
        /// Crop Borders
        static var cropBorders: String { Texts.get(640) }
        /// Swipe Down to Close
        static var swipeDownToClose: String { Texts.get(641) }
        /// Taps on Pages
        static var tapsOnPages: String { Texts.get(642) }
        /// Taps
        static var taps: String { Texts.get(643) }
        /// Tap Zones
        static var tapZones: String { Texts.get(644) }
        /// Size of the Zones
        static var sizeOfTheZones: String { Texts.get(645) }
        /// Swap Sides
        static var swapSides: String { Texts.get(646) }
        /// Strips
        static var strips: String { Texts.get(647) }
        /// Side Margins
        static var sideMargins: String { Texts.get(648) }
        /// Use Them
        static var useThem: String { Texts.get(649) }
        /// Gaps Between Pages
        static var gapsBetweenPages: String { Texts.get(650) }
        /// Shorten Empty Stretches
        static var shortenEmptyStretches: String { Texts.get(651) }
        /// Taps on Strips
        static var tapsOnStrips: String { Texts.get(652) }
        /// Tap Scrolls
        static var tapScrolls: String { Texts.get(653) }
        /// Automatic Reading
        static var automaticReading: String { Texts.get(654) }
        /// Turn Pages After
        static var turnPagesAfter: String { Texts.get(655) }
        /// Scrolling Speed
        static var scrollingSpeed: String { Texts.get(656) }
        /// Stop After
        static var stopAfter: String { Texts.get(657) }
        /// Screen
        static var screen: String { Texts.get(658) }
        /// Background
        static var background: String { Texts.get(659) }
        /// Orientation
        static var orientation: String { Texts.get(660) }
        /// Page Number
        static var pageNumber: String { Texts.get(661) }
        /// Clock and Battery
        static var clockAndBattery: String { Texts.get(662) }
        /// Keep Screen On
        static var keepScreenOn: String { Texts.get(663) }
        /// Hide Controls When Moving
        static var hideControlsWhenMoving: String { Texts.get(664) }
        /// Double Tap to Zoom
        static var doubleTapToZoom: String { Texts.get(665) }
        /// Animate Taps
        static var animateTaps: String { Texts.get(666) }
        /// Volume Keys
        static var volumeKeys: String { Texts.get(667) }
        /// Colours
        static var colours: String { Texts.get(668) }
        /// Dim
        static var dim: String { Texts.get(669) }
        /// Warmth
        static var warmth: String { Texts.get(670) }
        /// Contrast
        static var contrast: String { Texts.get(671) }
        /// Black and White
        static var blackAndWhite: String { Texts.get(672) }
        /// Invert
        static var invert: String { Texts.get(673) }
        /// Quality
        static var quality: String { Texts.get(674) }
        /// Very large pages are made smaller to save memory. Full resolution leaves them as they are.
        static var veryLargePagesAreMadeSmaller: String { Texts.get(675) }
        /// Sharpen
        static var sharpen: String { Texts.get(676) }
        /// Full Resolution
        static var fullResolution: String { Texts.get(677) }
        /// Chapters
        static var chapters: String { Texts.get(678) }
        /// Without breaks, chapters run into each other unless one is missing.
        static var withoutBreaksChaptersRunIntoEach: String { Texts.get(679) }
        /// Load Ahead on Mobile Data
        static var loadAheadOnMobileData: String { Texts.get(680) }
        /// Load Next Chapter Early
        static var loadNextChapterEarly: String { Texts.get(681) }
        /// Always Show Chapter Breaks
        static var alwaysShowChapterBreaks: String { Texts.get(682) }
        /// Skip Read Chapters
        static var skipReadChapters: String { Texts.get(683) }
        /// Only for this series. What you don't change here stays as it is for all series.
        static var onlyForThisSeriesWhatYou: String { Texts.get(684) }
        /// For all series, except where one has its own. Automatic goes by what the tracker says about a series.
        static var forAllSeriesExceptWhereOne: String { Texts.get(685) }
        /// Reading Mode
        static var readingMode: String { Texts.get(686) }
        /// Reader Buttons
        static var readerButtons: String { Texts.get(687) }
        /// Hidden Pages
        static var hiddenPages: String { Texts.get(688) }
        /// Reset Settings of This Series
        static var resetThisSeries: String { Texts.get(689) }
        /// Reset Settings of All Series
        static var resetAllSeries: String { Texts.get(690) }
        /// Reset settings of all series?
        static var resetAllSeries2: String { Texts.get(691) }
        /// Those with settings of their own then use the ones on this page.
        static var thoseWithSettingsOfTheirOwn: String { Texts.get(692) }
        /// Reset
        static var reset: String { Texts.get(693) }
        /// Reset Reader Settings
        static var resetReaderSettings: String { Texts.get(694) }
        /// Chapters download in the background, one after another.
        static var chaptersDownloadInTheBackgroundOne: String { Texts.get(695) }
        /// Chapters download while the app is open.
        static var chaptersDownloadWhileTheAppIs: String { Texts.get(696) }
        /// Use Mobile Data
        static var useMobileData: String { Texts.get(697) }
        /// While Reading, Get the Next
        static var whileReadingGetTheNext: String { Texts.get(698) }
        /// Off
        static var off: String { Texts.get(699) }
        /// Once a Chapter Is Read
        static var onceAChapterIsRead: String { Texts.get(700) }
        /// Always Keep Bookmarked Ones
        static var alwaysKeepBookmarkedOnes: String { Texts.get(701) }
        /// For series that you're reading. The system decides when the app may look, which is usually a few times a day.
        static var forSeriesThatYoureReadingThe: String { Texts.get(702) }
        /// New Chapters
        static var newChapters: String { Texts.get(703) }
        /// Only When I'm Caught Up
        static var onlyWhenImCaughtUp: String { Texts.get(704) }
        /// Name the Series
        static var nameTheSeries: String { Texts.get(705) }
        /// Automatic Backups
        static var automaticBackups: String { Texts.get(706) }
        /// Made when you open the app. They only help while the app is installed, unless copies also go to a folder.
        static var madeWhenYouOpenTheApp: String { Texts.get(707) }
        /// Make a Backup
        static var makeABackup: String { Texts.get(708) }
        /// Keep
        static var keep: String { Texts.get(709) }
        /// Automatic
        static var automatic: String { Texts.get(710) }
        /// Theme
        static var theme: String { Texts.get(711) }
        /// Your Themes
        static var yourThemes: String { Texts.get(712) }
        /// Pure Black in Dark Themes
        static var pureBlackInDarkThemes: String { Texts.get(713) }
        /// Own Accent Colour
        static var ownAccentColour: String { Texts.get(714) }
        /// Accent
        static var accent: String { Texts.get(715) }
        /// Genres
        static var genres: String { Texts.get(716) }
        /// Shapes
        static var shapes: String { Texts.get(717) }
        /// How buttons, cards and headings are drawn. Automatic goes by the tracker. Single sections can have their own, see Pages.
        static var howButtonsCardsAndHeadingsAre: String { Texts.get(718) }
        /// Style
        static var style: String { Texts.get(719) }
        /// Corners
        static var corners: String { Texts.get(720) }
        /// Covers
        static var covers: String { Texts.get(721) }
        /// Columns are how many covers stand next to each other where a page shows a grid.
        static var columnsAreHowManyCoversStand: String { Texts.get(722) }
        /// Columns
        static var columns: String { Texts.get(723) }
        /// Columns Sideways
        static var columnsSideways: String { Texts.get(724) }
        /// Titles in Grids
        static var titlesInGrids: String { Texts.get(725) }
        /// Mark Series in Your Library
        static var markSeriesInYourLibrary: String { Texts.get(726) }
        /// Tab Bar
        static var tabBar: String { Texts.get(727) }
        /// Release Dates
        static var releaseDates: String { Texts.get(728) }
        /// App Icon
        static var appIcon: String { Texts.get(729) }
        /// The icon didn't change. Apps inside LiveContainer can't have another one.
        static var iconNotChanged: String { Texts.get(730) }
        /// Right Away
        static var rightAway: String { Texts.get(731) }
        /// Lock After
        static var lockAfter: String { Texts.get(732) }
        /// Hide in the App Switcher
        static var hideInTheAppSwitcher: String { Texts.get(733) }
        /// What you read then leaves no history, and your tracker isn't told.
        static var whatYouReadThenLeavesNo: String { Texts.get(734) }
        /// Private Reading
        static var privateReading: String { Texts.get(735) }
        /// Always for Mature Series
        static var alwaysForMatureSeries: String { Texts.get(736) }
        /// Clear all history?
        static var clearAllHistory: String { Texts.get(737) }
        /// Clear History
        static var clearHistory: String { Texts.get(738) }
        /// Clear Reading History
        static var clearReadingHistory: String { Texts.get(739) }
        /// Links that open outside go to your browser, where you may be signed in already.
        static var linksThatOpenOutsideGoTo: String { Texts.get(740) }
        /// Open On
        static var openOn: String { Texts.get(741) }
        /// Open On
        static var libraryOpensOn: String { Texts.get(742) }
        /// Open Links Inside the App
        static var openLinksInsideTheApp: String { Texts.get(743) }
        /// Vibrations
        static var vibrations: String { Texts.get(744) }
        /// Content
        static var content: String { Texts.get(745) }
        /// Includes series that trackers rate as erotic or pornographic, or that have a genre such as Adult or Smut.
        static var includesSeriesThatTrackersRateAs: String { Texts.get(746) }
        /// Show Mature Content
        static var showMatureContent: String { Texts.get(747) }
        /// All
        static var all: String { Texts.get(748) }
        /// Library
        static var library: String { Texts.get(749) }
        /// Categories
        static var categories: String { Texts.get(750) }
        /// Unread Chapters on Covers
        static var unreadChaptersOnCovers: String { Texts.get(751) }
        /// Progress on Covers
        static var progressOnCovers: String { Texts.get(752) }
        /// Refresh When Opening the App
        static var refreshWhenOpeningTheApp: String { Texts.get(753) }
        /// After Finishing a Chapter
        static var afterFinishingAChapter: String { Texts.get(754) }
        /// Add Series You Read
        static var addSeriesYouRead: String { Texts.get(755) }
        /// Newest First
        static var newestFirst: String { Texts.get(756) }
        /// Oldest First
        static var oldestFirst: String { Texts.get(757) }
        /// Order
        static var order: String { Texts.get(758) }
        /// Mark Missing Chapters
        static var markMissingChapters: String { Texts.get(759) }
        /// Chapter Titles
        static var chapterTitles: String { Texts.get(760) }
        /// Show Groups
        static var showGroups: String { Texts.get(761) }
        /// Preferred and Hidden Groups
        static var preferredAndHiddenGroups: String { Texts.get(762) }
        /// Hidden with Hide This Series, in the menu of a cover.
        static var hiddenWithHideThisSeriesIn: String { Texts.get(763) }
        /// Hidden Series
        static var hiddenSeries: String { Texts.get(764) }
        /// Load {count} Pages Ahead
        static func loadAhead(_ count: some BinaryInteger) -> String { Texts.get(765, count, ["count": Texts.number(count)]) }
        /// Automatic ({name})
        static func automaticWith(name: some CustomStringConvertible) -> String { Texts.get(766, nil as Int?, ["name": name.description]) }
        /// {count} Chapters
        static func chaptersCount(_ count: some BinaryInteger) -> String { Texts.get(767, count, ["count": Texts.number(count)]) }
        /// {count} Minutes
        static func minutes(_ count: some BinaryInteger) -> String { Texts.get(768, count, ["count": Texts.number(count)]) }
        /// {count} Hours
        static func hours(_ count: some BinaryInteger) -> String { Texts.get(769, count, ["count": Texts.number(count)]) }
        /// Last {count}
        static func lastCount(_ count: some BinaryInteger) -> String { Texts.get(770, count, ["count": Texts.number(count)]) }
        /// Lock with {lock}
        static func lockWith(lock: some CustomStringConvertible) -> String { Texts.get(771, nil as Int?, ["lock": lock.description]) }
        /// Also forgets which chapters you read and where you stopped. Your library on {tracker} stays as it is.
        static func clearHistoryText(tracker: some CustomStringConvertible) -> String { Texts.get(772, nil as Int?, ["tracker": tracker.description]) }
        /// Saves your progress on {tracker}. Series that aren't in your library are only added when you turn that on.
        static func savesProgress(tracker: some CustomStringConvertible) -> String { Texts.get(773, nil as Int?, ["tracker": tracker.description]) }
        /// Update {tracker}
        static func updateTracker(tracker: some CustomStringConvertible) -> String { Texts.get(774, nil as Int?, ["tracker": tracker.description]) }
        /// {seconds} s
        static func seconds(seconds: some CustomStringConvertible) -> String { Texts.get(775, nil as Int?, ["seconds": seconds.description]) }
        /// Language
        static var language: String { Texts.get(776) }
        /// Automatic
        static var languageAutomatic: String { Texts.get(777) }
        /// {setting}, only for this series
        static func onlyThisSeries(setting: some CustomStringConvertible) -> String { Texts.get(778, nil as Int?, ["setting": setting.description]) }
        /// Clear {name}
        static func clearKind(name: some CustomStringConvertible) -> String { Texts.get(779, nil as Int?, ["name": name.description]) }
        /// Turn on the lock
        static var turnOnTheLock: String { Texts.get(780) }
        /// Turn off the lock
        static var turnOffTheLock: String { Texts.get(781) }
        /// Use the Setting for All Series
        static var useTheSettingForAll: String { Texts.get(782) }
        /// Search Settings
        static var searchSettings: String { Texts.get(783) }
        /// Settings
        static var settings: String { Texts.get(784) }
        /// Leaves no history and no progress
        static var leavesNoHistoryAndNo: String { Texts.get(785) }
        /// Chapter Pages
        static var chapterPages: String { Texts.get(786) }
        /// Lists and Series
        static var listsAndSeries: String { Texts.get(787) }
        /// Kept so that things open faster. They load again when you need them, and nothing of yours is in here.
        static var keptSoThatThingsOpen: String { Texts.get(788) }
        /// Keep Pages Up To
        static var keepPagesUpTo: String { Texts.get(789) }
        /// Clear Website Data
        static var clearWebsiteData: String { Texts.get(790) }
        /// Clear website data?
        static var clearWebsiteData2: String { Texts.get(791) }
        /// Cookies and answered checks of reading sources. Sites may ask you to pass their check again. Your trackers stay signed in.
        static var cookiesAndAnsweredChecksOf: String { Texts.get(792) }
        /// Storage
        static var storage: String { Texts.get(793) }
        /// Looking…
        static var looking: String { Texts.get(794) }
        /// Update Trackers
        static var updateTrackers: String { Texts.get(795) }
        /// Licences
        static var licences: String { Texts.get(796) }
        /// Log
        static var log: String { Texts.get(797) }
        /// What the app did since you opened it. Useful when something goes wrong.
        static var whatTheAppDidSince: String { Texts.get(798) }
        /// Reset All Settings
        static var resetAllSettings: String { Texts.get(799) }
        /// Reset all settings?
        static var resetAllSettings2: String { Texts.get(800) }
        /// Reset the settings
        static var resetTheSettings: String { Texts.get(801) }
        /// Your library, categories, history, linked sources and trackers stay.
        static var yourLibraryCategoriesHistoryLinked: String { Texts.get(802) }
        /// About
        static var about: String { Texts.get(803) }
        /// Vendetta is built with these. Thank you.
        static var vendettaIsBuiltWithThese: String { Texts.get(804) }
        /// Nothing logged
        static var nothingLogged: String { Texts.get(805) }
    }
    enum searchLayout {
        /// Row of Covers
        static var covers: String { Texts.get(806) }
        /// Numbered Columns
        static var ranked: String { Texts.get(807) }
        /// List
        static var list: String { Texts.get(808) }
        /// Covers Without End
        static var grid: String { Texts.get(809) }
    }
    enum pageEditor {
        /// Series
        static var series: String { Texts.get(810) }
        /// At least one section has to stay.
        static var atLeastOneSectionHasTo: String { Texts.get(811) }
        /// This page has enough sections of your own. Delete one first.
        static var thisPageHasEnoughSectionsOf: String { Texts.get(812) }
        /// My Section
        static var mySection: String { Texts.get(813) }
        /// New Chapters from Your Library
        static var newChaptersFromYourLibrary: String { Texts.get(814) }
        /// Reading History
        static var readingHistory: String { Texts.get(815) }
        /// Your Library
        static var yourLibrary: String { Texts.get(816) }
        /// Saved Searches
        static var savedSearches: String { Texts.get(817) }
        /// The code describes no section
        static var theCodeHasNoSection: String { Texts.get(818) }
        /// This section is gone.
        static var thisSectionIsGone: String { Texts.get(819) }
        /// This JSON has a mistake: {reason}
        static func jsonMistake(reason: some CustomStringConvertible) -> String { Texts.get(820, nil as Int?, ["reason": reason.description]) }
        /// One of the sections has a mistake: {reason}
        static func sectionMistake(reason: some CustomStringConvertible) -> String { Texts.get(821, nil as Int?, ["reason": reason.description]) }
        /// More from {tracker}
        static func moreFrom(tracker: some CustomStringConvertible) -> String { Texts.get(822, nil as Int?, ["tracker": tracker.description]) }
        /// It becomes what {tracker} made it. Sections that you added are deleted.
        static func becomes(tracker: some CustomStringConvertible) -> String { Texts.get(823, nil as Int?, ["tracker": tracker.description]) }
        /// Edit {page}
        static func editNamed(page: some CustomStringConvertible) -> String { Texts.get(824, nil as Int?, ["page": page.description]) }
        /// JavaScript, or JSON for fixed content. It reaches the tracker's websites, but never signed in as you. Only use what you understand or trust.
        static var codeExplained: String { Texts.get(825) }
        /// Code
        static var code: String { Texts.get(826) }
        /// Edit Section…
        static var editSection: String { Texts.get(827) }
        /// Remove from Page
        static var removeFromPage: String { Texts.get(828) }
        /// Edit Page…
        static var editPage: String { Texts.get(829) }
        /// Style
        static var style: String { Texts.get(830) }
        /// Same as the Page
        static var sameAsThePage: String { Texts.get(831) }
        /// Pages
        static var pages: String { Texts.get(832) }
        /// On the Page
        static var onThePage: String { Texts.get(833) }
        /// What goes on without end always comes last.
        static var whatGoesOnWithoutEnd: String { Texts.get(834) }
        /// Add a Section…
        static var addASection: String { Texts.get(835) }
        /// A search, something from another page, or code of your own.
        static var aSearchSomethingFromAnother: String { Texts.get(836) }
        /// Reset Page
        static var resetPage: String { Texts.get(837) }
        /// Reset this page?
        static var resetThisPage: String { Texts.get(838) }
        /// Edit Page
        static var editPage2: String { Texts.get(839) }
        /// From a Search…
        static var fromASearch: String { Texts.get(840) }
        /// From Code…
        static var fromCode: String { Texts.get(841) }
        /// From Code
        static var fromCode2: String { Texts.get(842) }
        /// Add as a New Section
        static var addAsANewSection: String { Texts.get(843) }
        /// Back to the Original
        static var backToTheOriginal: String { Texts.get(844) }
        /// Add a Section
        static var addASection2: String { Texts.get(845) }
        /// Title
        static var title: String { Texts.get(846) }
        /// Search For
        static var searchFor: String { Texts.get(847) }
        /// Anything
        static var anything: String { Texts.get(848) }
        /// Filters
        static var filters: String { Texts.get(849) }
        /// None
        static var none: String { Texts.get(850) }
        /// Show As
        static var showAs: String { Texts.get(851) }
        /// It goes on for as long as you scroll, so it always comes last.
        static var itGoesOnForAs: String { Texts.get(852) }
        /// From a Search
        static var fromASearch2: String { Texts.get(853) }
        /// Start with an Example
        static var startWithAnExample: String { Texts.get(854) }
    }
    enum keepReady {
        /// Off
        static var off: String { Texts.get(855) }
        /// Next 3
        static var next3: String { Texts.get(856) }
        /// Next 5
        static var next5: String { Texts.get(857) }
        /// Next 10
        static var next10: String { Texts.get(858) }
        /// All Unread
        static var all: String { Texts.get(859) }
    }
    enum statisticsPeriod {
        /// Week
        static var week: String { Texts.get(860) }
        /// Month
        static var month: String { Texts.get(861) }
        /// Year
        static var year: String { Texts.get(862) }
        /// All
        static var all: String { Texts.get(863) }
    }
    enum style {
        /// See all
        static var seeAll: String { Texts.get(864) }
        /// Round
        static var round: String { Texts.get(865) }
        /// Square
        static var square: String { Texts.get(866) }
        /// Poster
        static var poster: String { Texts.get(867) }
        /// Soft
        static var soft: String { Texts.get(868) }
        /// Banner
        static var banner: String { Texts.get(869) }
        /// Index
        static var index: String { Texts.get(870) }
        /// Outline
        static var outline: String { Texts.get(871) }
    }
    enum tabBar {
        /// Home
        static var home: String { Texts.get(872) }
        /// Browse
        static var browse: String { Texts.get(873) }
        /// Releases
        static var releases: String { Texts.get(874) }
        /// Updates
        static var updates: String { Texts.get(875) }
        /// Forum
        static var forum: String { Texts.get(876) }
        /// Library
        static var library: String { Texts.get(877) }
        /// History
        static var history: String { Texts.get(878) }
        /// Downloads
        static var downloads: String { Texts.get(879) }
        /// Search
        static var search: String { Texts.get(880) }
        /// At least one tab has to stay.
        static var atLeastOneTabHasTo: String { Texts.get(881) }
        /// There is only room for {count} tabs.
        static func noRoom(_ count: some BinaryInteger) -> String { Texts.get(882, count, ["count": Texts.number(count)]) }
        /// There is room for {count} tabs. Remove one to add another.
        static func room(_ count: some BinaryInteger) -> String { Texts.get(883, count, ["count": Texts.number(count)]) }
        /// In the Bar
        static var inTheBar: String { Texts.get(884) }
        /// Reset Tab Bar
        static var resetTabBar: String { Texts.get(885) }
        /// Tab Bar
        static var tabBar: String { Texts.get(886) }
    }
    enum theme {
        /// Background
        static var background: String { Texts.get(887) }
        /// Cards
        static var cards: String { Texts.get(888) }
        /// Controls
        static var controls: String { Texts.get(889) }
        /// Lines
        static var lines: String { Texts.get(890) }
        /// Text
        static var text: String { Texts.get(891) }
        /// Quiet Text
        static var quietText: String { Texts.get(892) }
        /// Accent
        static var accent: String { Texts.get(893) }
        /// Text on Accent
        static var textOnAccent: String { Texts.get(894) }
        /// Links
        static var links: String { Texts.get(895) }
        /// Stars
        static var stars: String { Texts.get(896) }
        /// Top of Pages
        static var topOfPages: String { Texts.get(897) }
        /// Text at the Top
        static var textAtTheTop: String { Texts.get(898) }
        /// That isn't a Vendetta theme.
        static var thatIsntAVendettaTheme: String { Texts.get(899) }
        /// My Theme
        static var myTheme: String { Texts.get(900) }
        /// In Use
        static var inUse: String { Texts.get(901) }
        /// New Theme
        static var newTheme: String { Texts.get(902) }
        /// Paste a Theme
        static var pasteATheme: String { Texts.get(903) }
        /// They can be chosen for every tracker, under Theme. Sharing one sends its colours as text, which others can paste here.
        static var theyCanBeChosenFor: String { Texts.get(904) }
        /// Your Themes
        static var yourThemes: String { Texts.get(905) }
        /// Name
        static var name: String { Texts.get(906) }
        /// Dark
        static var dark: String { Texts.get(907) }
        /// Says whether bars, menus and the keyboard are light or dark.
        static var saysWhetherBarsMenusAnd: String { Texts.get(908) }
        /// Colours
        static var colours: String { Texts.get(909) }
        /// Share Theme
        static var shareTheme: String { Texts.get(910) }
        /// Edit Theme
        static var editTheme: String { Texts.get(911) }
        /// Text may be hard to read.
        static var textMayBeHardTo: String { Texts.get(912) }
        /// Text on buttons may be hard to read.
        static var textOnButtonsMayBe: String { Texts.get(913) }
        /// Templates
        static var templates: String { Texts.get(914) }
        /// Delete {name}?
        static func deleteTheme(name: some CustomStringConvertible) -> String { Texts.get(915, nil as Int?, ["name": name.description]) }
        /// Trackers that use it go back to their own theme.
        static var trackersGoBack: String { Texts.get(916) }
    }
    enum errors {
        /// The server answered with status {status}
        static func serverStatus(status: some CustomStringConvertible) -> String { Texts.get(917, nil as Int?, ["status": status.description]) }
        /// Too many requests. Try again in {count} seconds
        static func tooManyRequests(_ count: some BinaryInteger) -> String { Texts.get(918, count, ["count": Texts.number(count)]) }
        /// The site wants to check that you are human
        static var siteCheck: String { Texts.get(919) }
        /// Sign in first
        static var signInFirst: String { Texts.get(920) }
        /// Permission is missing: {names}
        static func missingPermission(names: some CustomStringConvertible) -> String { Texts.get(921, nil as Int?, ["names": names.description]) }
        /// Cancelled
        static var cancelled: String { Texts.get(922) }
        /// Needs Vendetta {version} or newer
        static func needsVersion(version: some CustomStringConvertible) -> String { Texts.get(923, nil as Int?, ["version": version.description]) }
        /// A newer version of Vendetta was used here before. Update the app to go on
        static var thisDataIsFromANewerVersion: String { Texts.get(924) }
    }
    enum counts {
        /// {count} series
        static func series(_ count: some BinaryInteger) -> String { Texts.get(925, count, ["count": Texts.number(count)]) }
        /// {count} chapters
        static func chapters(_ count: some BinaryInteger) -> String { Texts.get(926, count, ["count": Texts.number(count)]) }
        /// {count} read chapters
        static func readChapters(_ count: some BinaryInteger) -> String { Texts.get(927, count, ["count": Texts.number(count)]) }
        /// {count} linked sources
        static func linkedSources(_ count: some BinaryInteger) -> String { Texts.get(928, count, ["count": Texts.number(count)]) }
        /// {count} categories
        static func categories(_ count: some BinaryInteger) -> String { Texts.get(929, count, ["count": Texts.number(count)]) }
        /// {count} bookmarks
        static func bookmarks(_ count: some BinaryInteger) -> String { Texts.get(930, count, ["count": Texts.number(count)]) }
        /// {count} trackers
        static func trackers(_ count: some BinaryInteger) -> String { Texts.get(931, count, ["count": Texts.number(count)]) }
        /// {count} ratings
        static func ratings(_ count: some BinaryInteger) -> String { Texts.get(932, count, ["count": Texts.number(count)]) }
        /// {count} Selected
        static func selectedSeries(_ count: some BinaryInteger) -> String { Texts.get(933, count, ["count": Texts.number(count)]) }
        /// {count} Selected
        static func selectedChapters(_ count: some BinaryInteger) -> String { Texts.get(934, count, ["count": Texts.number(count)]) }
        /// {count} chapters missing
        static func missingChapters(_ count: some BinaryInteger) -> String { Texts.get(935, count, ["count": Texts.number(count)]) }
        /// Show {count} more
        static func more(_ count: some BinaryInteger) -> String { Texts.get(936, count, ["count": Texts.number(count)]) }
        /// {number} of {total}
        static func of(number: some CustomStringConvertible, total: some CustomStringConvertible) -> String { Texts.get(937, nil as Int?, ["number": number.description, "total": total.description]) }
    }
    enum failures {
        /// The server answered with status {status}.
        static func serverStatus(status: some CustomStringConvertible) -> String { Texts.get(938, nil as Int?, ["status": status.description]) }
        /// Try again in {count} seconds.
        static func tryAgainIn(_ count: some BinaryInteger) -> String { Texts.get(939, count, ["count": Texts.number(count)]) }
        /// Sign in again and turn on {names} on the permission screen.
        static func permissions(names: some CustomStringConvertible) -> String { Texts.get(940, nil as Int?, ["names": names.description]) }
        /// This needs version {version} or newer.
        static func needsVersion(version: some CustomStringConvertible) -> String { Texts.get(941, nil as Int?, ["version": version.description]) }
        /// The Keychain refused to save the login ({status}).
        static func keychain(status: some CustomStringConvertible) -> String { Texts.get(942, nil as Int?, ["status": status.description]) }
        /// Bad URL {address}
        static func badUrl(address: some CustomStringConvertible) -> String { Texts.get(943, nil as Int?, ["address": address.description]) }
        /// You're offline
        static var youreOffline: String { Texts.get(944) }
        /// Couldn't connect
        static var couldntConnect: String { Texts.get(945) }
        /// The site is having trouble
        static var theSiteIsHavingTrouble: String { Texts.get(946) }
        /// Not found
        static var notFound: String { Texts.get(947) }
        /// Something went wrong
        static var somethingWentWrong: String { Texts.get(948) }
        /// Too many requests
        static var tooManyRequests: String { Texts.get(949) }
        /// The site wants to check on you
        static var theSiteWantsToCheck: String { Texts.get(950) }
        /// Sign in again
        static var signInAgain: String { Texts.get(951) }
        /// A permission is off
        static var aPermissionIsOff: String { Texts.get(952) }
        /// Cancelled
        static var cancelled: String { Texts.get(953) }
        /// Vendetta needs an update
        static var vendettaNeedsAnUpdate: String { Texts.get(954) }
        /// Check your connection and try again.
        static var checkYourConnectionAndTry: String { Texts.get(955) }
        /// Open the check and answer it, and this loads again.
        static var openTheCheckAndAnswer: String { Texts.get(956) }
        /// The login has ended. Your changes are kept on this device until you sign in.
        static var theLoginHasEndedYour: String { Texts.get(957) }
        /// The address isn't valid
        static var theAddressIsntValid: String { Texts.get(958) }
    }
    enum common {
        /// “{name}”
        static func quoted(name: some CustomStringConvertible) -> String { Texts.get(959, nil as Int?, ["name": name.description]) }
        /// Needs Vendetta {version}
        static func needsVendetta(version: some CustomStringConvertible) -> String { Texts.get(960, nil as Int?, ["version": version.description]) }
        /// From {name}
        static func fromPlace(name: some CustomStringConvertible) -> String { Texts.get(961, nil as Int?, ["name": name.description]) }
        /// Add {name}
        static func addNamed(name: some CustomStringConvertible) -> String { Texts.get(962, nil as Int?, ["name": name.description]) }
        /// Remove {name}
        static func removeNamed(name: some CustomStringConvertible) -> String { Texts.get(963, nil as Int?, ["name": name.description]) }
        /// Remove {name}?
        static func removeQuestion(name: some CustomStringConvertible) -> String { Texts.get(964, nil as Int?, ["name": name.description]) }
        /// Off
        static var off: String { Texts.get(965) }
        /// On
        static var on: String { Texts.get(966) }
        /// Delete
        static var delete: String { Texts.get(967) }
        /// Hide
        static var hide: String { Texts.get(968) }
        /// Done
        static var done: String { Texts.get(969) }
        /// Close
        static var close: String { Texts.get(970) }
        /// Remove
        static var remove: String { Texts.get(971) }
        /// More
        static var more: String { Texts.get(972) }
        /// Add
        static var add: String { Texts.get(973) }
        /// Try Again
        static var tryAgain: String { Texts.get(974) }
        /// Cancel
        static var cancel: String { Texts.get(975) }
        /// Save
        static var save: String { Texts.get(976) }
        /// Reset
        static var reset: String { Texts.get(977) }
        /// Clear
        static var clear: String { Texts.get(978) }
        /// Options
        static var options: String { Texts.get(979) }
        /// Open Check
        static var openCheck: String { Texts.get(980) }
        /// Copy
        static var copy: String { Texts.get(981) }
        /// OK
        static var ok: String { Texts.get(982) }
    }
    enum lists {
        /// Rank {rank}
        static func rank(rank: some CustomStringConvertible) -> String { Texts.get(983, nil as Int?, ["rank": rank.description]) }
        /// Score {score}
        static func score(score: some CustomStringConvertible) -> String { Texts.get(984, nil as Int?, ["score": score.description]) }
        /// Up {number}
        static func upBy(number: some CustomStringConvertible) -> String { Texts.get(985, nil as Int?, ["number": number.description]) }
        /// Down {number}
        static func downBy(number: some CustomStringConvertible) -> String { Texts.get(986, nil as Int?, ["number": number.description]) }
        /// Add to Library
        static var addToLibrary: String { Texts.get(987) }
        /// Hide This Series
        static var hideThisSeries: String { Texts.get(988) }
        /// Continue Reading
        static var continueReading: String { Texts.get(989) }
        /// Columns
        static var columns: String { Texts.get(990) }
        /// Automatic
        static var automatic: String { Texts.get(991) }
        /// Layout
        static var layout: String { Texts.get(992) }
        /// List
        static var list: String { Texts.get(993) }
        /// Covers
        static var covers: String { Texts.get(994) }
        /// Today
        static var today: String { Texts.get(995) }
        /// Yesterday
        static var yesterday: String { Texts.get(996) }
        /// Unchanged
        static var unchanged: String { Texts.get(997) }
    }
    enum genres {
        /// Hidden
        static var isHidden: String { Texts.get(998) }
        /// Colour of {genre}
        static func colourOf(genre: some CustomStringConvertible) -> String { Texts.get(999, nil as Int?, ["genre": genre.description]) }
        /// Show Series with {genre}
        static func showSeries(genre: some CustomStringConvertible) -> String { Texts.get(1000, nil as Int?, ["genre": genre.description]) }
        /// Hide Series with {genre}
        static func hideSeries(genre: some CustomStringConvertible) -> String { Texts.get(1001, nil as Int?, ["genre": genre.description]) }
        /// Red
        static var red: String { Texts.get(1002) }
        /// Orange
        static var orange: String { Texts.get(1003) }
        /// Amber
        static var amber: String { Texts.get(1004) }
        /// Yellow
        static var yellow: String { Texts.get(1005) }
        /// Lime
        static var lime: String { Texts.get(1006) }
        /// Green
        static var green: String { Texts.get(1007) }
        /// Teal
        static var teal: String { Texts.get(1008) }
        /// Cyan
        static var cyan: String { Texts.get(1009) }
        /// Blue
        static var blue: String { Texts.get(1010) }
        /// Indigo
        static var indigo: String { Texts.get(1011) }
        /// Purple
        static var purple: String { Texts.get(1012) }
        /// Pink
        static var pink: String { Texts.get(1013) }
        /// Brown
        static var brown: String { Texts.get(1014) }
        /// Gray
        static var gray: String { Texts.get(1015) }
        /// None
        static var none: String { Texts.get(1016) }
        /// Colours on Covers
        static var coloursOnCovers: String { Texts.get(1017) }
        /// A genre with a colour shows as a small square on covers. Series with a hidden genre don't show in lists and search, unless they are in your library or you filter by that genre. You can also hold a genre on a series' page.
        static var aGenreWithAColour: String { Texts.get(1018) }
        /// Hidden
        static var hidden: String { Texts.get(1019) }
        /// With a Colour
        static var withAColour: String { Texts.get(1020) }
        /// Genres
        static var genres: String { Texts.get(1021) }
        /// Others
        static var others: String { Texts.get(1022) }
        /// Remove All Colours
        static var removeAllColours: String { Texts.get(1023) }
        /// Search genres
        static var searchGenres: String { Texts.get(1024) }
        /// No colour
        static var noColour: String { Texts.get(1025) }
    }
    enum history {
        /// Clear “{period}”?
        static func clearPeriod(period: some CustomStringConvertible) -> String { Texts.get(1026, nil as Int?, ["period": period.description]) }
        /// {chapter}, page {page}
        static func atPage(chapter: some CustomStringConvertible, page: some CustomStringConvertible) -> String { Texts.get(1027, nil as Int?, ["chapter": chapter.description, "page": page.description]) }
        /// {chapter}, page {page} of {pages}
        static func atPageOf(chapter: some CustomStringConvertible, page: some CustomStringConvertible, pages: some CustomStringConvertible) -> String { Texts.get(1028, nil as Int?, ["chapter": chapter.description, "page": page.description, "pages": pages.description]) }
        /// History
        static var history: String { Texts.get(1029) }
        /// Bookmarks
        static var bookmarks: String { Texts.get(1030) }
        /// Remove Bookmark
        static var removeBookmark: String { Texts.get(1031) }
        /// No bookmarks
        static var noBookmarks: String { Texts.get(1032) }
        /// Hold a chapter in a series' list to bookmark it.
        static var holdAChapterInA: String { Texts.get(1033) }
        /// Statistics
        static var statistics: String { Texts.get(1034) }
        /// Nothing read yet
        static var nothingReadYet: String { Texts.get(1035) }
        /// Chapters you read here are listed by day.
        static var chaptersYouReadHereAre: String { Texts.get(1036) }
        /// One Row per Series
        static var oneRowPerSeries: String { Texts.get(1037) }
        /// Clear all history?
        static var clearAllHistory: String { Texts.get(1038) }
        /// Clear History
        static var clearHistory: String { Texts.get(1039) }
        /// Forget
        static var forget: String { Texts.get(1040) }
        /// Forget This Chapter
        static var forgetThisChapter: String { Texts.get(1041) }
        /// Forget the Whole Series
        static var forgetTheWholeSeries: String { Texts.get(1042) }
    }
    enum categories {
        /// Categories of {count} Series
        static func ofSeries(_ count: some BinaryInteger) -> String { Texts.get(1043, count, ["count": Texts.number(count)]) }
        /// Remove {count} series from your library?
        static func removeQuestion(_ count: some BinaryInteger) -> String { Texts.get(1044, count, ["count": Texts.number(count)]) }
        /// Not in it
        static var notInIt: String { Texts.get(1045) }
        /// In it
        static var inIt: String { Texts.get(1046) }
        /// Some are in it
        static var someAreInIt: String { Texts.get(1047) }
        /// New Category…
        static var newCategory: String { Texts.get(1048) }
        /// Categories
        static var categories: String { Texts.get(1049) }
        /// New Category
        static var newCategory2: String { Texts.get(1050) }
        /// Categories stay on this device. A series can be in several, and removing one leaves its series alone.
        static var categoriesStayOnThisDevice: String { Texts.get(1051) }
        /// Rename Category
        static var renameCategory: String { Texts.get(1052) }
        /// Show Again
        static var showAgain: String { Texts.get(1053) }
        /// They don't come up in lists and in search.
        static var theyDontComeUpIn: String { Texts.get(1054) }
        /// No hidden series
        static var noHiddenSeries: String { Texts.get(1055) }
        /// Hidden Series
        static var hiddenSeries: String { Texts.get(1056) }
        /// Show Its Series
        static var showSeries: String { Texts.get(1057) }
        /// Everywhere
        static var ruleShown: String { Texts.get(1058) }
        /// Only Here
        static var ruleHidden: String { Texts.get(1059) }
        /// Only Here, Locked
        static var ruleLocked: String { Texts.get(1060) }
        /// Series that show only here stay out of the rest of the library and the home page. Locked ones ask for your face, fingerprint or passcode first, and also stay out of the history and the names in notifications.
        static var rulesText: String { Texts.get(1061) }
        /// Name
        static var name: String { Texts.get(1062) }
        /// Status
        static var status: String { Texts.get(1063) }
        /// No Score
        static var noScore: String { Texts.get(1064) }
        /// Score
        static var score: String { Texts.get(1065) }
        /// This also deletes your progress, scores, notes and list entries for them on the tracker.
        static var thisAlsoDeletesYourProgress: String { Texts.get(1066) }
    }
    enum linking {
        /// Your server didn't answer. {reason}
        static func noAnswer(reason: some CustomStringConvertible) -> String { Texts.get(1067, nil as Int?, ["reason": reason.description]) }
        /// Reads with {names}
        static func readsWith(names: some CustomStringConvertible) -> String { Texts.get(1068, nil as Int?, ["names": names.description]) }
        /// Link Source
        static var linkSource: String { Texts.get(1069) }
        /// Pick the same series. Its chapters open here then.
        static var pickTheSameSeriesIts: String { Texts.get(1070) }
        /// No sources
        static var noSources: String { Texts.get(1071) }
        /// Get some to read here.
        static var getSomeToReadHere: String { Texts.get(1072) }
        /// Get Sources
        static var getSources: String { Texts.get(1073) }
        /// Reading Sources
        static var readingSources: String { Texts.get(1074) }
        /// Nothing found
        static var nothingFound: String { Texts.get(1075) }
        /// Read with
        static var readWith: String { Texts.get(1076) }
        /// Link Another Source
        static var linkAnotherSource: String { Texts.get(1077) }
        /// Unlink
        static var unlink: String { Texts.get(1078) }
    }
    enum matching {
        /// {count} stay out.
        static func stayOut(_ count: some BinaryInteger) -> String { Texts.get(1079, count, ["count": Texts.number(count)]) }
        /// Looked up {number} of {total} on {name}
        static func progress(name: some CustomStringConvertible, number: some CustomStringConvertible, total: some CustomStringConvertible) -> String { Texts.get(1080, nil as Int?, ["name": name.description, "number": number.description, "total": total.description]) }
        /// In {name}
        static func inPlace(name: some CustomStringConvertible) -> String { Texts.get(1081, nil as Int?, ["name": name.description]) }
        /// On {name}
        static func onPlace(name: some CustomStringConvertible) -> String { Texts.get(1082, nil as Int?, ["name": name.description]) }
        /// Search {name}
        static func search(name: some CustomStringConvertible) -> String { Texts.get(1083, nil as Int?, ["name": name.description]) }
        /// Check These
        static var checkThese: String { Texts.get(1084) }
        /// Not Found
        static var notFound: String { Texts.get(1085) }
        /// Found
        static var found: String { Texts.get(1086) }
        /// Leave This One Out
        static var leaveThisOneOut: String { Texts.get(1087) }
        /// Nothing found. Search for another title.
        static var nothingFoundSearchForAnother: String { Texts.get(1088) }
        /// Chosen
        static var chosen: String { Texts.get(1089) }
        /// Which One Is It?
        static var whichOneIsIt: String { Texts.get(1090) }
    }
    enum moving {
        /// {source} isn't installed.
        static func notInstalled(source: some CustomStringConvertible) -> String { Texts.get(1091, nil as Int?, ["source": source.description]) }
        /// Look for {count} Series
        static func lookFor(_ count: some BinaryInteger) -> String { Texts.get(1092, count, ["count": Texts.number(count)]) }
        /// Move to {source}
        static func toSource(source: some CustomStringConvertible) -> String { Texts.get(1093, nil as Int?, ["source": source.description]) }
        /// Move {count} series?
        static func question(_ count: some BinaryInteger) -> String { Texts.get(1094, count, ["count": Texts.number(count)]) }
        /// Read up to chapter {number}
        static func readUpTo(number: some CustomStringConvertible) -> String { Texts.get(1095, nil as Int?, ["number": number.description]) }
        /// Has up to chapter {number}
        static func hasUpTo(number: some CustomStringConvertible) -> String { Texts.get(1096, nil as Int?, ["number": number.description]) }
        /// {old} stays linked for chapters that {new} lacks.
        static func staysLinked(new: some CustomStringConvertible, old: some CustomStringConvertible) -> String { Texts.get(1097, nil as Int?, ["new": new.description, "old": old.description]) }
        /// {old} is unlinked from them.
        static func isUnlinked(old: some CustomStringConvertible) -> String { Texts.get(1098, nil as Int?, ["old": old.description]) }
        /// Move
        static var move: String { Texts.get(1099) }
        /// From
        static var from: String { Texts.get(1100) }
        /// Choose
        static var choose: String { Texts.get(1101) }
        /// To
        static var to: String { Texts.get(1102) }
        /// Keep the Old Source Too
        static var keepTheOldSourceToo: String { Texts.get(1103) }
        /// The new one is used first. The old one fills in chapters that it lacks.
        static var theNewOneIsUsed: String { Texts.get(1104) }
        /// Look for Series
        static var lookForSeries: String { Texts.get(1105) }
        /// Move Series
        static var moveSeries: String { Texts.get(1106) }
        /// Not started
        static var notStarted: String { Texts.get(1107) }
    }
    enum trackers {
        /// Trackers
        static var trackers: String { Texts.get(1108) }
        /// Your status, chapter and score on {tracker} are kept the same on these, and the other way round. Whichever is further ahead now stays.
        static func keptTheSame(tracker: some CustomStringConvertible) -> String { Texts.get(1109, nil as Int?, ["tracker": tracker.description]) }
        /// Use {tracker}
        static func use(tracker: some CustomStringConvertible) -> String { Texts.get(1110, nil as Int?, ["tracker": tracker.description]) }
        /// Browsing, library and search then come from {tracker}.
        static func comeFrom(tracker: some CustomStringConvertible) -> String { Texts.get(1111, nil as Int?, ["tracker": tracker.description]) }
        /// This also signs you out. Your library stays on {tracker}.
        static func signsOutToo(tracker: some CustomStringConvertible) -> String { Texts.get(1112, nil as Int?, ["tracker": tracker.description]) }
        /// {repository} is now signed by someone else, or not at all. Continue only if its publisher announced this.
        static func newSigner(repository: some CustomStringConvertible) -> String { Texts.get(1113, nil as Int?, ["repository": repository.description]) }
        /// + Add a Tracker
        static var addATrackerPlus: String { Texts.get(1114) }
        /// Other Trackers
        static var otherTrackers: String { Texts.get(1115) }
        /// Not tracked together
        static var notTrackedTogether: String { Texts.get(1116) }
        /// Stop Tracking Together
        static var stopTrackingTogether: String { Texts.get(1117) }
        /// Tracker
        static var tracker: String { Texts.get(1118) }
        /// Add a Tracker
        static var addATracker: String { Texts.get(1119) }
        /// Settings
        static var settings: String { Texts.get(1120) }
        /// Source updates available
        static var sourceUpdatesAvailable: String { Texts.get(1121) }
        /// Private Reading is on
        static var privateReadingIsOn: String { Texts.get(1122) }
        /// Not signed in
        static var notSignedIn: String { Texts.get(1123) }
        /// In Use
        static var inUse: String { Texts.get(1124) }
        /// Version
        static var version: String { Texts.get(1125) }
        /// You can add it again later.
        static var youCanAddItAgain: String { Texts.get(1126) }
        /// Repositories
        static var repositories: String { Texts.get(1127) }
        /// Add Repository…
        static var addRepository: String { Texts.get(1128) }
        /// Trackers from a repository can see what you do in them. Only add repositories you trust. Removing one keeps its trackers, but they stop updating.
        static var trackersFromARepositoryCan: String { Texts.get(1129) }
        /// Add Repository
        static var addRepository2: String { Texts.get(1130) }
        /// Enter the repository's web address.
        static var enterTheRepositorysWebAddress: String { Texts.get(1131) }
        /// Trust the new key?
        static var trustTheNewKey: String { Texts.get(1132) }
        /// Trust New Key
        static var trustNewKey: String { Texts.get(1133) }
        /// Signing key changed
        static var signingKeyChanged: String { Texts.get(1134) }
        /// Signed
        static var signed: String { Texts.get(1135) }
        /// Not signed
        static var notSigned: String { Texts.get(1136) }
        /// Link to a Tracker
        static var linkToATracker: String { Texts.get(1137) }
        /// Link to {name}
        static func linkTo(name: some CustomStringConvertible) -> String { Texts.get(1138, nil as Int?, ["name": name.description]) }
        /// Link
        static var link: String { Texts.get(1139) }
        /// Link {count} series?
        static func linkQuestion(_ count: some BinaryInteger) -> String { Texts.get(1140, count, ["count": Texts.number(count)]) }
        /// It can then be read there with the same sources. Where you're signed in, your status, chapter and score stay the same in both places.
        static var linkedTakesItAlong: String { Texts.get(1141) }
    }
    enum reader {
        /// {source} has no pages for this chapter.
        static func noPages(source: some CustomStringConvertible) -> String { Texts.get(1142, nil as Int?, ["source": source.description]) }
        /// {source} has no chapters of this series.
        static func noChapters(source: some CustomStringConvertible) -> String { Texts.get(1143, nil as Int?, ["source": source.description]) }
        /// The source has no chapters of this series.
        static var theSourceHasNoChapters: String { Texts.get(1144) }
        /// Page {number}
        static func page(number: some CustomStringConvertible) -> String { Texts.get(1145, nil as Int?, ["number": number.description]) }
        /// Load Page {number} Again
        static func loadPageAgain(number: some CustomStringConvertible) -> String { Texts.get(1146, nil as Int?, ["number": number.description]) }
        /// Back to Page {number}
        static func backToPage(number: some CustomStringConvertible) -> String { Texts.get(1147, nil as Int?, ["number": number.description]) }
        /// Back to {chapter}
        static func backTo(chapter: some CustomStringConvertible) -> String { Texts.get(1148, nil as Int?, ["chapter": chapter.description]) }
        /// {count} chapters missing here
        static func missingHere(_ count: some BinaryInteger) -> String { Texts.get(1149, count, ["count": Texts.number(count)]) }
        /// Find It on {source}
        static func findOn(source: some CustomStringConvertible) -> String { Texts.get(1150, nil as Int?, ["source": source.description]) }
        /// Find It on the Source
        static var findOnSource: String { Texts.get(1151) }
        /// {source} has nothing that is clearly {chapter}.
        static func nothingClear(chapter: some CustomStringConvertible, source: some CustomStringConvertible) -> String { Texts.get(1152, nil as Int?, ["chapter": chapter.description, "source": source.description]) }
        /// The source has nothing that is clearly {chapter}.
        static func nothingClearOnSource(chapter: some CustomStringConvertible) -> String { Texts.get(1153, nil as Int?, ["chapter": chapter.description]) }
        /// These are the chapters on {source}. Your choice is remembered.
        static func chaptersOn(source: some CustomStringConvertible) -> String { Texts.get(1154, nil as Int?, ["source": source.description]) }
        /// These are the chapters on the source. Your choice is remembered.
        static var chaptersOnSource: String { Texts.get(1155) }
        /// Which One Is {chapter}?
        static func whichOneIs(chapter: some CustomStringConvertible) -> String { Texts.get(1156, nil as Int?, ["chapter": chapter.description]) }
        /// Read
        static var isRead: String { Texts.get(1157) }
        /// Hidden page
        static var hiddenPage: String { Texts.get(1158) }
        /// Show Again
        static var showAgain: String { Texts.get(1159) }
        /// Pages that look like one of these are left out of every chapter.
        static var pagesThatLookLikeOne: String { Texts.get(1160) }
        /// No hidden pages
        static var noHiddenPages: String { Texts.get(1161) }
        /// Hidden Pages
        static var hiddenPages: String { Texts.get(1162) }
        /// Looking for text…
        static var lookingForText: String { Texts.get(1163) }
        /// No text was found on this page
        static var noTextWasFoundOn: String { Texts.get(1164) }
        /// Select Text
        static var selectText: String { Texts.get(1165) }
        /// Close pages
        static var closePages: String { Texts.get(1166) }
        /// Right
        static var right: String { Texts.get(1167) }
        /// Left
        static var left: String { Texts.get(1168) }
        /// Down
        static var down: String { Texts.get(1169) }
        /// Up
        static var up: String { Texts.get(1170) }
        /// Next Page
        static var on: String { Texts.get(1171) }
        /// Shows all chapters
        static var showsAllChapters: String { Texts.get(1172) }
        /// Shift Pairs by One
        static var shiftPairsByOne: String { Texts.get(1173) }
        /// Wrong Chapter?
        static var wrongChapter: String { Texts.get(1174) }
        /// Open Website
        static var openWebsite: String { Texts.get(1175) }
        /// Private Reading
        static var privateReading: String { Texts.get(1176) }
        /// Previous chapter
        static var previousChapter: String { Texts.get(1177) }
        /// Page
        static var page2: String { Texts.get(1178) }
        /// Next chapter
        static var nextChapter: String { Texts.get(1179) }
        /// Slower
        static var slower: String { Texts.get(1180) }
        /// Faster
        static var faster: String { Texts.get(1181) }
        /// Go On
        static var goOn: String { Texts.get(1182) }
        /// Pause
        static var pause: String { Texts.get(1183) }
        /// Stop
        static var stop: String { Texts.get(1184) }
        /// Previous
        static var previous: String { Texts.get(1185) }
        /// Finished
        static var finished: String { Texts.get(1186) }
        /// Comments
        static var comments: String { Texts.get(1187) }
        /// Next
        static var next: String { Texts.get(1188) }
        /// That was the newest chapter.
        static var thatWasTheNewestChapter: String { Texts.get(1189) }
        /// Back to Series
        static var backToSeries: String { Texts.get(1190) }
        /// Score
        static var score: String { Texts.get(1191) }
        /// No score
        static var noScore: String { Texts.get(1192) }
        /// Status
        static var status: String { Texts.get(1193) }
        /// Try Another Source
        static var tryAnotherSource: String { Texts.get(1194) }
        /// Which chapter is it?
        static var whichChapterIsIt: String { Texts.get(1195) }
        /// Choose Chapter
        static var chooseChapter: String { Texts.get(1196) }
        /// Open now
        static var openNow: String { Texts.get(1197) }
        /// Chapters
        static var chapters: String { Texts.get(1198) }
        /// Pages
        static var pages: String { Texts.get(1199) }
        /// Share or Save…
        static var shareOrSave: String { Texts.get(1200) }
        /// Select Text…
        static var selectText2: String { Texts.get(1201) }
        /// Use as Cover
        static var useAsCover: String { Texts.get(1202) }
        /// Hide Everywhere…
        static var hideEverywhere: String { Texts.get(1203) }
        /// Load Again
        static var loadAgain: String { Texts.get(1204) }
        /// Hide this page everywhere?
        static var hideThisPageEverywhere: String { Texts.get(1205) }
        /// Pages that look like it are left out of every chapter, such as the same advertisement each time. You find them again in Settings, under Reader.
        static var pagesThatLookLikeIt: String { Texts.get(1206) }
        /// This page can't be hidden
        static var thisPageCantBeHidden: String { Texts.get(1207) }
        /// There is too little on it to tell it from other pages.
        static var thereIsTooLittleOn: String { Texts.get(1208) }
        /// Reader
        static var reader: String { Texts.get(1209) }
        /// Settings for
        static var settingsFor: String { Texts.get(1210) }
        /// All Series
        static var allSeries: String { Texts.get(1211) }
        /// This Series
        static var thisSeries: String { Texts.get(1212) }
    }
    enum statistics {
        /// No chapter finished
        static var noChapter: String { Texts.get(1213) }
        /// {number} h
        static func hoursShort(number: some CustomStringConvertible) -> String { Texts.get(1214, nil as Int?, ["number": number.description]) }
        /// {number} min
        static func minutesShort(number: some CustomStringConvertible) -> String { Texts.get(1215, nil as Int?, ["number": number.description]) }
        /// Period
        static var period: String { Texts.get(1216) }
        /// Series
        static var series: String { Texts.get(1217) }
        /// Days with reading
        static var daysWithReading: String { Texts.get(1218) }
        /// Days in a row
        static var daysInARow: String { Texts.get(1219) }
        /// Most Read
        static var mostRead: String { Texts.get(1220) }
        /// Statistics
        static var statistics: String { Texts.get(1221) }
    }
    enum search {
        /// Search {tracker}
        static func onTracker(tracker: some CustomStringConvertible) -> String { Texts.get(1222, nil as Int?, ["tracker": tracker.description]) }
        /// Search
        static var search: String { Texts.get(1223) }
        /// Recent
        static var recent: String { Texts.get(1224) }
        /// Browse
        static var browse: String { Texts.get(1225) }
        /// No results
        static var noResults: String { Texts.get(1226) }
        /// Check the spelling or try another title.
        static var checkTheSpellingOrTry: String { Texts.get(1227) }
        /// Try removing some filters.
        static var tryRemovingSomeFilters: String { Texts.get(1228) }
        /// Hide Series in Your Library
        static var hideSeriesInYourLibrary: String { Texts.get(1229) }
    }
    enum seriesPage {
        /// About
        static var about: String { Texts.get(1230) }
        /// Chapters
        static var chapters: String { Texts.get(1231) }
        /// Comments
        static var comments: String { Texts.get(1232) }
        /// Reviews
        static var reviews: String { Texts.get(1233) }
        /// Links
        static var links: String { Texts.get(1234) }
        /// Authors
        static var authors: String { Texts.get(1235) }
        /// Information
        static var information: String { Texts.get(1236) }
        /// Preview Pages
        static var samples: String { Texts.get(1237) }
        /// Tags
        static var tags: String { Texts.get(1238) }
        /// Share
        static var share: String { Texts.get(1239) }
        /// Releases
        static var releases: String { Texts.get(1240) }
        /// Covers
        static var covers: String { Texts.get(1241) }
        /// Genres
        static var genres: String { Texts.get(1242) }
        /// Licensed
        static var licensed: String { Texts.get(1243) }
        /// Ch. {chapter}
        static func ch(chapter: some CustomStringConvertible) -> String { Texts.get(1244, nil as Int?, ["chapter": chapter.description]) }
        /// Characters
        static var characters: String { Texts.get(1245) }
        /// Artists
        static var artists: String { Texts.get(1246) }
        /// Demographic
        static var audience: String { Texts.get(1247) }
        /// Similar
        static var similar: String { Texts.get(1248) }
        /// Rating
        static var rating: String { Texts.get(1249) }
        /// On Lists
        static var onLists: String { Texts.get(1250) }
        /// Related
        static var related: String { Texts.get(1251) }
        /// Recommended by Readers
        static var recommended: String { Texts.get(1252) }
        /// Similar Series
        static var alike: String { Texts.get(1253) }
        /// Published
        static var published: String { Texts.get(1254) }
        /// Final chapter
        static var finalChapter: String { Texts.get(1255) }
        /// Rank
        static var rank: String { Texts.get(1256) }
        /// Vol. {volume}, Ch. {chapter}
        static func volCh(chapter: some CustomStringConvertible, volume: some CustomStringConvertible) -> String { Texts.get(1257, nil as Int?, ["chapter": chapter.description, "volume": volume.description]) }
        /// {amount} Ratings
        static func ratings(_ count: some BinaryInteger, amount: some CustomStringConvertible) -> String { Texts.get(1258, count, ["count": Texts.number(count), "amount": amount.description]) }
        /// Readers
        static func readers(_ count: some BinaryInteger) -> String { Texts.get(1259, count, ["count": Texts.number(count)]) }
        /// From {amount} readers
        static func fromReaders(_ count: some BinaryInteger, amount: some CustomStringConvertible) -> String { Texts.get(1260, count, ["count": Texts.number(count), "amount": amount.description]) }
        /// Chapters
        static func chapterCount(_ count: some BinaryInteger) -> String { Texts.get(1261, count, ["count": Texts.number(count)]) }
    }
    enum series {
        /// Shows all {count} names
        static func allNames(_ count: some BinaryInteger) -> String { Texts.get(1262, count, ["count": Texts.number(count)]) }
        /// Average {score}
        static func average(score: some CustomStringConvertible) -> String { Texts.get(1263, nil as Int?, ["score": score.description]) }
        /// Covers
        static var covers: String { Texts.get(1264) }
        /// Copy Title
        static var copyTitle: String { Texts.get(1265) }
        /// Names
        static var names: String { Texts.get(1266) }
        /// Shows how it was rated
        static var showsHowItWasRated: String { Texts.get(1267) }
        /// [spoiler]
        static var spoiler: String { Texts.get(1268) }
        /// Show less
        static var showLess: String { Texts.get(1269) }
        /// Show more
        static var showMore: String { Texts.get(1270) }
        /// Shows the spoiler
        static var showsTheSpoiler: String { Texts.get(1271) }
        /// Open
        static var `open`: String { Texts.get(1272) }
        /// Select None
        static var selectNone: String { Texts.get(1273) }
        /// Select All
        static var selectAll: String { Texts.get(1274) }
        /// Categories…
        static var categories: String { Texts.get(1275) }
        /// Add a Note…
        static var addANote: String { Texts.get(1276) }
        /// Edit Note…
        static var editNote: String { Texts.get(1277) }
        /// Other Trackers…
        static var otherTrackers: String { Texts.get(1278) }
        /// Read Privately
        static var readPrivately: String { Texts.get(1279) }
        /// No Notifications
        static var noNotifications: String { Texts.get(1280) }
        /// Link to a Tracker…
        static var linkToATracker: String { Texts.get(1281) }
        /// Your Own Title…
        static var ownTitle: String { Texts.get(1282) }
        /// Shown everywhere in Vendetta instead of the tracker's name. You can still search for either.
        static var ownTitleText: String { Texts.get(1283) }
        /// Use “{title}”
        static func useTitle(title: some CustomStringConvertible) -> String { Texts.get(1284, nil as Int?, ["title": title.description]) }
    }
    enum siteCheck {
        /// {site} wants to know that you're a person. This closes by itself once you've answered.
        static func explained(site: some CustomStringConvertible) -> String { Texts.get(1285, nil as Int?, ["site": site.description]) }
        /// Site Check
        static var siteCheck: String { Texts.get(1286) }
        /// Reload
        static var reload: String { Texts.get(1287) }
    }
    enum lock {
        /// Passcode
        static var passcode: String { Texts.get(1288) }
        /// Face ID
        static var faceId: String { Texts.get(1289) }
        /// Touch ID
        static var touchId: String { Texts.get(1290) }
        /// Unlock Vendetta
        static var unlockVendetta: String { Texts.get(1291) }
        /// Unlock
        static var unlock: String { Texts.get(1292) }
        /// Open “{name}”
        static func openCategory(name: some CustomStringConvertible) -> String { Texts.get(1293, nil as Int?, ["name": name.description]) }
        /// Change “{name}”
        static func changeCategory(name: some CustomStringConvertible) -> String { Texts.get(1294, nil as Int?, ["name": name.description]) }
    }
    enum chapterOptions {
        /// Go to Chapter
        static var goToChapter: String { Texts.get(1295) }
        /// Go to chapter, by number or title
        static var goToChapterByNumber: String { Texts.get(1296) }
        /// Go
        static var go: String { Texts.get(1297) }
        /// Go to Where You Are
        static var goToWhereYouAre: String { Texts.get(1298) }
        /// Show
        static var show: String { Texts.get(1299) }
        /// Mark Missing Chapters
        static var markMissingChapters: String { Texts.get(1300) }
        /// Show Groups
        static var showGroups: String { Texts.get(1301) }
        /// This Series
        static var thisSeries: String { Texts.get(1302) }
        /// Prefer
        static var prefer: String { Texts.get(1303) }
        /// All Series
        static var allSeries: String { Texts.get(1304) }
        /// Prefer Everywhere
        static var preferEverywhere: String { Texts.get(1305) }
        /// Hide Everywhere
        static var hideEverywhere: String { Texts.get(1306) }
        /// Groups
        static var groups: String { Texts.get(1307) }
        /// Chapters that only hidden groups made leave the list. When your source has a chapter more than once, the release of a preferred group opens.
        static var chaptersThatOnlyHiddenGroups: String { Texts.get(1308) }
        /// Chapters
        static var chapters: String { Texts.get(1309) }
        /// Preferred
        static var preferred: String { Texts.get(1310) }
        /// Hidden
        static var hidden: String { Texts.get(1311) }
        /// Add Group…
        static var addGroup: String { Texts.get(1312) }
        /// Counts for every series. A series can have its own rules, under the options of its chapter list.
        static var countsForEverySeriesA: String { Texts.get(1313) }
        /// Add Group
        static var addGroup2: String { Texts.get(1314) }
    }
    enum device {
        /// Without https, only servers on your own network or Tailscale can be used.
        static var withoutHttpsOnlyServersOn: String { Texts.get(1315) }
        /// Bad sign-in address
        static var badSignInAddress: String { Texts.get(1316) }
        /// Signing in failed
        static var signingInFailed: String { Texts.get(1317) }
    }
    enum notes {
        /// Edits the note
        static var editsTheNote: String { Texts.get(1318) }
        /// Note
        static var note: String { Texts.get(1319) }
        /// Only for you. It stays on this device and in your backups.
        static var onlyForYouItStays: String { Texts.get(1320) }
        /// Delete Note
        static var deleteNote: String { Texts.get(1321) }
    }
    enum notifications {
        /// The system doesn't let this app send notifications. In LiveContainer, turn on Fix Local Notifications in its settings for Vendetta.
        static var theSystemDoesntLetThis: String { Texts.get(1322) }
        /// Notifications are turned off for this app. You can allow them in the Settings app.
        static var notificationsAreTurnedOffFor: String { Texts.get(1323) }
    }
    enum iosAsks {
        /// Vendetta connects to your reading server when it is on your network.
        static var localNetwork: String { Texts.get(1324) }
        /// Vendetta saves pages you choose to your photos.
        static var photos: String { Texts.get(1325) }
        /// Vendetta unlocks with your face when you turn on its lock.
        static var faceId: String { Texts.get(1326) }
    }
    enum android {
        /// Selected
        static var selected: String { Texts.get(1327) }
        /// Not selected
        static var notSelected: String { Texts.get(1328) }
        /// Back
        static var back: String { Texts.get(1329) }
        /// Share…
        static var share: String { Texts.get(1330) }
        /// Save…
        static var save: String { Texts.get(1331) }
        /// Rename…
        static var rename: String { Texts.get(1332) }
        /// Move Up
        static var moveUp: String { Texts.get(1333) }
        /// Move Down
        static var moveDown: String { Texts.get(1334) }
        /// Move {name}
        static func moveNamed(name: some CustomStringConvertible) -> String { Texts.get(1335, nil as Int?, ["name": name.description]) }
        /// Delete {name}
        static func deleteNamed(name: some CustomStringConvertible) -> String { Texts.get(1336, nil as Int?, ["name": name.description]) }
        /// Dark themes get light bars that fit.
        static var darkThemesGetLightBars: String { Texts.get(1337) }
        /// No Results for “{query}”
        static func noResultsFor(query: some CustomStringConvertible) -> String { Texts.get(1338, nil as Int?, ["query": query.description]) }
        /// Check the spelling or try a new search.
        static var checkTheSpelling: String { Texts.get(1339) }
        /// Screen Lock
        static var screenLock: String { Texts.get(1340) }
        /// One that goes to the cloud, for example. Then they are still there when the app or the phone is gone.
        static var copiesHelp: String { Texts.get(1341) }
        /// Chosen Folder
        static var chosenFolder: String { Texts.get(1342) }
        /// The file can't be read.
        static var theFileCantBeRead: String { Texts.get(1343) }
        /// The file can't be written.
        static var theFileCantBeWritten: String { Texts.get(1344) }
        /// The folder can't be written to.
        static var theFolderCantBeWrittenTo: String { Texts.get(1345) }
        /// Too many redirects
        static var tooManyRedirects: String { Texts.get(1346) }
        /// This sign-in doesn't lead back to Vendetta.
        static var thisSignInDoesntLeadBack: String { Texts.get(1347) }
        /// The device's key store refused to save the login ({reason}).
        static func keyStoreRefused(reason: some CustomStringConvertible) -> String { Texts.get(1348, nil as Int?, ["reason": reason.description]) }
        /// The login couldn't be saved.
        static var theLoginCouldntBeSaved: String { Texts.get(1349) }
        /// Signing in needs a browser.
        static var signingInNeedsABrowser: String { Texts.get(1350) }
        /// Signing in…
        static var signingIn: String { Texts.get(1351) }
        /// Trust New Key…
        static var trustNewKey: String { Texts.get(1352) }
        /// Downloading chapters
        static var downloadingChapters: String { Texts.get(1353) }
        /// They show on series, chapters and in the reader, whichever tracker you use. Hold one to remove it.
        static var holdOneToRemoveIt: String { Texts.get(1354) }
        /// {count} dislikes
        static func dislikes(_ count: some BinaryInteger) -> String { Texts.get(1355, count, ["count": Texts.number(count)]) }
        /// Paste
        static var paste: String { Texts.get(1356) }
        /// This isn't a source.
        static var thisIsntASource: String { Texts.get(1357) }
        /// This source isn't signed by its repository.
        static var notSignedByItsRepository: String { Texts.get(1358) }
        /// This isn't a manga source.
        static var thisIsntAMangaSource: String { Texts.get(1359) }
        /// Notifications are turned off for this app. You can allow them in Android's settings.
        static var notificationsAreTurnedOff: String { Texts.get(1360) }
        /// The download is gone.
        static var theDownloadIsGone: String { Texts.get(1361) }
        /// The page can't be saved.
        static var thePageCantBeSaved: String { Texts.get(1362) }
        /// There isn't enough memory for this page.
        static var thereIsntEnoughMemory: String { Texts.get(1363) }
        /// This is the cover now
        static var thisIsTheCoverNow: String { Texts.get(1364) }
        /// More about {name}
        static func moreAbout(name: some CustomStringConvertible) -> String { Texts.get(1365, nil as Int?, ["name": name.description]) }
        /// Decrease
        static var decrease: String { Texts.get(1366) }
        /// Increase
        static var increase: String { Texts.get(1367) }
        /// Hue
        static var hue: String { Texts.get(1368) }
        /// Saturation
        static var saturation: String { Texts.get(1369) }
        /// Brightness
        static var brightness: String { Texts.get(1370) }
        /// show all
        static var showAll: String { Texts.get(1371) }
        /// show all chapters
        static var showAllChapters: String { Texts.get(1372) }
        /// show all {count} names
        static func showNames(_ count: some BinaryInteger) -> String { Texts.get(1373, count, ["count": Texts.number(count)]) }
        /// show how it was rated
        static var showRatings: String { Texts.get(1374) }
        /// show the spoiler
        static var showTheSpoiler: String { Texts.get(1375) }
        /// edit the note
        static var editTheNote: String { Texts.get(1376) }
    }
    enum undo {
        /// Undo
        static var undo: String { Texts.get(1377) }
        /// Removed from your library
        static var removed: String { Texts.get(1378) }
        /// Removed {count} series
        static func removedSeries(_ count: some BinaryInteger) -> String { Texts.get(1379, count, ["count": Texts.number(count)]) }
        /// Changed {count} series
        static func changedSeries(_ count: some BinaryInteger) -> String { Texts.get(1380, count, ["count": Texts.number(count)]) }
        /// Added to your library
        static var added: String { Texts.get(1381) }
        /// Status changed
        static var statusChanged: String { Texts.get(1382) }
        /// Score changed
        static var scoreChanged: String { Texts.get(1383) }
        /// Progress changed
        static var progressChanged: String { Texts.get(1384) }
        /// Category removed
        static var categoryRemoved: String { Texts.get(1385) }
        /// Bookmark removed
        static var bookmarkRemoved: String { Texts.get(1386) }
        /// Series hidden
        static var seriesHidden: String { Texts.get(1387) }
        /// Series shown again
        static var seriesShown: String { Texts.get(1388) }
        /// Removed from your history
        static var historyRemoved: String { Texts.get(1389) }
    }
    enum files {
        /// Files
        static var files: String { Texts.get(1390) }
        /// Your Own
        static var yourOwn: String { Texts.get(1391) }
        /// Read comics that you have as files or on a server of your own.
        static var yourOwnText: String { Texts.get(1392) }
        /// Add Files…
        static var addFiles: String { Texts.get(1393) }
        /// Add a Folder…
        static var addFolder: String { Texts.get(1394) }
        /// Adding {number} of {total}
        static func adding(number: some CustomStringConvertible, total: some CustomStringConvertible) -> String { Texts.get(1395, nil as Int?, ["number": number.description, "total": total.description]) }
        /// Looking for files…
        static var looking: String { Texts.get(1396) }
        /// Vendetta copies CBZ and ZIP files with pictures. Names such as “Paper Boats v02 c010” tell it the series, volume and chapter.
        static var help: String { Texts.get(1397) }
        /// Added {count} chapters
        static func added(_ count: some BinaryInteger) -> String { Texts.get(1398, count, ["count": Texts.number(count)]) }
        /// Everything was here already
        static var nothingNew: String { Texts.get(1399) }
        /// {count} files couldn't be added
        static func notAdded(_ count: some BinaryInteger) -> String { Texts.get(1400, count, ["count": Texts.number(count)]) }
        /// Rename
        static var rename: String { Texts.get(1401) }
        /// Files with the same series name belong together. With the name of another series, the two become one.
        static var renameText: String { Texts.get(1402) }
        /// Delete Series
        static var deleteSeries: String { Texts.get(1403) }
        /// Delete {name}?
        static func deleteQuestion(name: some CustomStringConvertible) -> String { Texts.get(1404, nil as Int?, ["name": name.description]) }
        /// This deletes the copies in Vendetta. The original files stay where they are.
        static var deleteText: String { Texts.get(1405) }
        /// There are no CBZ or ZIP files in this folder
        static var nothingFound: String { Texts.get(1406) }
        /// Only CBZ and ZIP files with pictures can be added
        static var onlyCbzAndZip: String { Texts.get(1407) }
        /// There are no pictures in this file
        static var noPictures: String { Texts.get(1408) }
        /// This file is locked with a password
        static var locked: String { Texts.get(1409) }
        /// This file is damaged: {reason}
        static func damaged(reason: some CustomStringConvertible) -> String { Texts.get(1410, nil as Int?, ["reason": reason.description]) }
        /// This file isn't in Vendetta anymore
        static var gone: String { Texts.get(1411) }
        /// This is read from your files, so it is on this device already
        static var alreadyHere: String { Texts.get(1412) }
    }
    enum servers {
        /// Komga
        static var komga: String { Texts.get(1413) }
        /// Komga is a free server for your own comics. Vendetta reads what is on it.
        static var komgaText: String { Texts.get(1414) }
        /// Get Komga
        static var getKomga: String { Texts.get(1415) }
        /// Email
        static var email: String { Texts.get(1416) }
        /// Connect Komga first
        static var connectKomgaFirst: String { Texts.get(1417) }
        /// There is no Komga server at this address, or it is older than version 1.19
        static var noKomga: String { Texts.get(1418) }
        /// The server sent an answer that Vendetta doesn't understand: {reason}
        static func oddAnswer(reason: some CustomStringConvertible) -> String { Texts.get(1419, nil as Int?, ["reason": reason.description]) }
        /// Library
        static var library: String { Texts.get(1420) }
        /// On this device
        static var onThisDevice: String { Texts.get(1421) }
        /// On your server
        static var onYourServer: String { Texts.get(1422) }
    }
}
