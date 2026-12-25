// Made by scripts/texts.ts from texts/*.toml. Don't edit it.
@file:Suppress("ClassName", "RemoveRedundantBackticks", "RedundantVisibilityModifier")

package party.cleo.vendetta.app

/** Every text of the app, in its language. The names are the same on the iPhone and in the core. */
object T {
    object app {
        /** English */
        val languageName: String get() = Texts.get(0)
        /** Vendetta can't open its library */
        val vendettaCantOpenItsLibrary: String get() = Texts.get(1)
    }
    object librarySort {
        /** Last Changed */
        val updated: String get() = Texts.get(2)
        /** Last Read */
        val read: String get() = Texts.get(3)
        /** Date Added */
        val added: String get() = Texts.get(4)
        /** Newest Chapter */
        val released: String get() = Texts.get(5)
        /** Most Unread */
        val unread: String get() = Texts.get(6)
        /** Title */
        val title: String get() = Texts.get(7)
        /** Score */
        val score: String get() = Texts.get(8)
    }
    object chapterFilter {
        /** All */
        val all: String get() = Texts.get(9)
        /** Unread */
        val unread: String get() = Texts.get(10)
        /** Bookmarked */
        val bookmarked: String get() = Texts.get(11)
        /** Downloaded */
        val downloaded: String get() = Texts.get(12)
    }
    object library {
        /** Type */
        val type: String get() = Texts.get(13)
        /** Publication */
        val publication: String get() = Texts.get(14)
        /** No Category */
        val noCategory: String get() = Texts.get(15)
        /** No Source */
        val noSource: String get() = Texts.get(16)
        /** Other */
        val other: String get() = Texts.get(17)
        /** Progress */
        val progress: String get() = Texts.get(18)
        /** New Chapters */
        val newChapters: String get() = Texts.get(19)
        /** Caught Up */
        val caughtUp: String get() = Texts.get(20)
        /** Not Started */
        val notStarted: String get() = Texts.get(21)
        /** Categories */
        val categories: String get() = Texts.get(22)
        /** Genres */
        val genres: String get() = Texts.get(23)
        /** Reading Source */
        val readingSource: String get() = Texts.get(24)
        /** More Than One Place */
        val moreThanOnePlace: String get() = Texts.get(25)
        /** Saved In */
        val savedIn: String get() = Texts.get(26)
        /** More */
        val more: String get() = Texts.get(27)
        /** Has Downloads */
        val hasDownloads: String get() = Texts.get(28)
        /** Has a Source */
        val hasASource: String get() = Texts.get(29)
        /** Has Several Sources */
        val hasSeveralSources: String get() = Texts.get(30)
        /** Has a Score */
        val hasAScore: String get() = Texts.get(31)
        /** Score */
        val score: String get() = Texts.get(32)
        /** Status */
        val status: String get() = Texts.get(33)
        /** All */
        val all: String get() = Texts.get(34)
        /** Start Reading */
        val startReading: String get() = Texts.get(35)
        /** Reading */
        val reading: String get() = Texts.get(36)
        /** Rereading */
        val rereading: String get() = Texts.get(37)
        /** Completed */
        val completed: String get() = Texts.get(38)
        /** On hold */
        val onHold: String get() = Texts.get(39)
        /** Dropped */
        val dropped: String get() = Texts.get(40)
        /** Plan to read */
        val planToRead: String get() = Texts.get(41)
        /** This tracker has no login */
        val thisTrackerHasNoLogin: String get() = Texts.get(42)
        /** Continue: {chapter}, page {page} */
        fun continuePage(chapter: Any, page: Any): String = Texts.get(43, null, "chapter" to chapter.toString(), "page" to page.toString())
        /** Continue: {chapter} */
        fun continueChapter(chapter: Any): String = Texts.get(44, null, "chapter" to chapter.toString())
        /** Page {page} of {pages} */
        fun pageOf(page: Any, pages: Any): String = Texts.get(45, null, "page" to page.toString(), "pages" to pages.toString())
        /** Ch. {chapter} · {count} new */
        fun withNew(count: Number, chapter: Any): String = Texts.get(46, count, "count" to Texts.number(count), "chapter" to chapter.toString())
        /** Ch. {chapter} */
        fun chapterShort(chapter: Any): String = Texts.get(47, null, "chapter" to chapter.toString())
        /** Your {tracker} library */
        fun yoursOn(tracker: Any): String = Texts.get(48, null, "tracker" to tracker.toString())
        /** {count} changes waiting to be sent */
        fun changesWaiting(count: Number): String = Texts.get(49, count, "count" to Texts.number(count))
        /** Search All of {tracker} */
        fun searchAll(tracker: Any): String = Texts.get(50, null, "tracker" to tracker.toString())
        /** Remove {title} from your library? */
        fun removeQuestion(title: Any): String = Texts.get(51, null, "title" to title.toString())
        /** This also deletes your progress, score, notes and list entries for it on {tracker}. */
        fun removeText(tracker: Any): String = Texts.get(52, null, "tracker" to tracker.toString())
        /** Chapters read adds up the last chapter number of each series. */
        val statisticsText: String get() = Texts.get(53)
        /** Only counts series that match your filters. */
        val statisticsPartial: String get() = Texts.get(54)
        /** Chapter {number} */
        fun chapter(number: Any): String = Texts.get(55, null, "number" to number.toString())
        /** Chapter {number} of {total} */
        fun chapterOf(number: Any, total: Any): String = Texts.get(56, null, "number" to number.toString(), "total" to total.toString())
        /** Not started · latest is {number} */
        fun notStartedLatest(number: Any): String = Texts.get(57, null, "number" to number.toString())
        /** {count} unread */
        fun unread(count: Number): String = Texts.get(58, count, "count" to Texts.number(count))
        /** of {total} */
        fun ofTotal(total: Any): String = Texts.get(59, null, "total" to total.toString())
        /** Username or Email */
        val usernameOrEmail: String get() = Texts.get(60)
        /** Token */
        val token: String get() = Texts.get(61)
        /** Password */
        val password: String get() = Texts.get(62)
        /** Get a Token */
        val getAToken: String get() = Texts.get(63)
        /** Create an Account */
        val createAnAccount: String get() = Texts.get(64)
        /** Sign In */
        val signIn: String get() = Texts.get(65)
        /** Account */
        val account: String get() = Texts.get(66)
        /** Sign Out */
        val signOut: String get() = Texts.get(67)
        /** Sign in to see what you're reading, and to save your progress and scores. */
        val signInToSeeWhat: String get() = Texts.get(68)
        /** Library */
        val library: String get() = Texts.get(69)
        /** History */
        val history: String get() = Texts.get(70)
        /** Search your library */
        val searchYourLibrary: String get() = Texts.get(71)
        /** You're signed out. Changes stay on this device. */
        val youreSignedOutChangesStay: String get() = Texts.get(72)
        /** No matches */
        val noMatches: String get() = Texts.get(73)
        /** Nothing here yet */
        val nothingHereYet: String get() = Texts.get(74)
        /** Try another title or filter. */
        val tryAnotherTitleOrFilter: String get() = Texts.get(75)
        /** Series you track appear here. */
        val seriesYouTrackAppearHere: String get() = Texts.get(76)
        /** Select None */
        val selectNone: String get() = Texts.get(77)
        /** Select All */
        val selectAll: String get() = Texts.get(78)
        /** Filter */
        val filter: String get() = Texts.get(79)
        /** Select */
        val select: String get() = Texts.get(80)
        /** Open at Random */
        val openAtRandom: String get() = Texts.get(81)
        /** Sort By */
        val sortBy: String get() = Texts.get(82)
        /** Sort by */
        val sortBy2: String get() = Texts.get(83)
        /** Reverse Order */
        val reverseOrder: String get() = Texts.get(84)
        /** Group By */
        val groupBy: String get() = Texts.get(85)
        /** Statistics */
        val statistics: String get() = Texts.get(86)
        /** Categories… */
        val categories2: String get() = Texts.get(87)
        /** Remove… */
        val remove: String get() = Texts.get(88)
        /** Delete This Shelf */
        val deleteThisShelf: String get() = Texts.get(89)
        /** Series */
        val series: String get() = Texts.get(90)
        /** Chapters read */
        val chaptersRead: String get() = Texts.get(91)
        /** Unread in Reading */
        val unreadInReading: String get() = Texts.get(92)
        /** Average score */
        val averageScore: String get() = Texts.get(93)
        /** Scored */
        val scored: String get() = Texts.get(94)
        /** Waiting to be sent */
        val waitingToBeSent: String get() = Texts.get(95)
        /** Add to Library */
        val addToLibrary: String get() = Texts.get(96)
        /** Sign In to Track */
        val signInToTrack: String get() = Texts.get(97)
        /** Chapter */
        val chapter2: String get() = Texts.get(98)
        /** Edits progress */
        val editsProgress: String get() = Texts.get(99)
        /** No score */
        val noScore: String get() = Texts.get(100)
        /** Last chapter read */
        val lastChapterRead: String get() = Texts.get(101)
        /** Volume */
        val volume: String get() = Texts.get(102)
        /** None */
        val none: String get() = Texts.get(103)
        /** Remove from Library */
        val removeFromLibrary: String get() = Texts.get(104)
        /** This also deletes your progress, score, notes and list entries for it on the tracker. */
        val thisAlsoDeletesYourProgress: String get() = Texts.get(105)
    }
    object signIn {
        /** This isn't a token */
        val thisIsntAToken: String get() = Texts.get(106)
        /** The name or the password is wrong */
        val theNameOrThePasswordIs: String get() = Texts.get(107)
        /** Signing in failed: unexpected answer */
        val signingInFailedUnexpectedAnswer: String get() = Texts.get(108)
        /** You make a token on {tracker} and paste it here. It stays on this device. */
        fun tokenExplained(tracker: Any): String = Texts.get(109, null, "tracker" to tracker.toString())
        /** This goes straight to {tracker}. Your password isn't kept. */
        fun passwordExplained(tracker: Any): String = Texts.get(110, null, "tracker" to tracker.toString())
        /** Sign In to {tracker} */
        fun title(tracker: Any): String = Texts.get(111, null, "tracker" to tracker.toString())
        /** Sign out of {tracker}? */
        fun outQuestion(tracker: Any): String = Texts.get(112, null, "tracker" to tracker.toString())
        /** Your library stays on {tracker}. */
        fun libraryStays(tracker: Any): String = Texts.get(113, null, "tracker" to tracker.toString())
        /** {count} changes not yet on {tracker} will be lost. */
        fun changesLost(count: Number, tracker: Any): String = Texts.get(114, count, "count" to Texts.number(count), "tracker" to tracker.toString())
    }
    object backup {
        /** This isn't a Vendetta backup */
        val thisIsntAVendettaBackup: String get() = Texts.get(115)
        /** This backup is too large */
        val thisBackupIsTooLarge: String get() = Texts.get(116)
        /** This backup is from a newer version of Vendetta. Update the app first */
        val thisBackupIsFromANewer: String get() = Texts.get(117)
        /** This backup is damaged: {reason} */
        fun damaged(reason: Any): String = Texts.get(118, null, "reason" to reason.toString())
        /** The signing key of {name} changed since the backup */
        fun changedKey(name: Any): String = Texts.get(119, null, "name" to name.toString())
        /** From {date}: {contents}. */
        fun describe(contents: Any, date: Any): String = Texts.get(120, null, "contents" to contents.toString(), "date" to date.toString())
        /** The backup was restored, except for: */
        val restoredExcept: String get() = Texts.get(121)
        /** Restore… */
        val restore: String get() = Texts.get(122)
        /** Export… */
        val export: String get() = Texts.get(123)
        /** Back Up Now */
        val backUpNow: String get() = Texts.get(124)
        /** On This Device */
        val onThisDevice: String get() = Texts.get(125)
        /** Export a Backup… */
        val exportABackup: String get() = Texts.get(126)
        /** Restoring… */
        val restoring: String get() = Texts.get(127)
        /** Restore a Backup… */
        val restoreABackup: String get() = Texts.get(128)
        /** Library, categories, history, bookmarks, sources and settings. It has no logins or passwords, but does say what you read. Restoring adds what a backup has to what is here and takes over its settings. */
        val libraryCategoriesHistoryBookmarksSources: String get() = Texts.get(129)
        /** Import from Another App… */
        val importFromAnotherApp: String get() = Texts.get(130)
        /** Sign in to a tracker to bring a library from Mihon, Aidoku or Paperback. */
        val signInToATracker: String get() = Texts.get(131)
        /** Takes the series, progress, history and categories from a backup of Mihon and its forks, Aidoku or Paperback. You see what was found before anything changes. */
        val takesTheSeriesProgressHistory: String get() = Texts.get(132)
        /** The backup was saved. */
        val theBackupWasSaved: String get() = Texts.get(133)
        /** Restore this backup? */
        val restoreThisBackup: String get() = Texts.get(134)
        /** Restore */
        val restore2: String get() = Texts.get(135)
        /** Backup */
        val backup: String get() = Texts.get(136)
        /** Copies Go To */
        val copiesGoTo: String get() = Texts.get(137)
        /** Stop Copying */
        val stopCopying: String get() = Texts.get(138)
        /** Copy to a Folder… */
        val copyToAFolder: String get() = Texts.get(139)
        /** iCloud Drive, for example. Then they are still there when the app or the phone is gone. */
        val icloudDriveForExampleThen: String get() = Texts.get(140)
        /** That is a file. Open the folder that the copies should go to, then tap Open. */
        val thatIsAFileOpen: String get() = Texts.get(141)
        /** The backup was restored. */
        val theBackupWasRestored: String get() = Texts.get(142)
        /** It also has sections with code of their own for {names}. Code can load anything from that site, so only go on if you trust whoever made this backup. */
        fun hasScripts(names: Any): String = Texts.get(143, null, "names" to names.toString())
    }
    object readerButton {
        /** Chapters */
        val chapters: String get() = Texts.get(144)
        /** Pages */
        val pages: String get() = Texts.get(145)
        /** Automatic Reading */
        val automatic: String get() = Texts.get(146)
        /** Reader Settings */
        val settings: String get() = Texts.get(147)
        /** Reading Mode */
        val mode: String get() = Texts.get(148)
        /** Orientation */
        val rotation: String get() = Texts.get(149)
        /** Crop Borders */
        val crop: String get() = Texts.get(150)
        /** Source */
        val source: String get() = Texts.get(151)
        /** Bookmark */
        val bookmark: String get() = Texts.get(152)
        /** Comments */
        val comments: String get() = Texts.get(153)
        /** Share */
        val share: String get() = Texts.get(154)
        /** Each button can only be there once. */
        val eachButtonCanOnlyBeThere: String get() = Texts.get(155)
        /** There is only room for {count} buttons. */
        fun noRoom(count: Number): String = Texts.get(156, count, "count" to Texts.number(count))
        /** There is room for {count} buttons. Remove one to add another. */
        fun room(count: Number): String = Texts.get(157, count, "count" to Texts.number(count))
        /** Stop Automatic Reading */
        val stopAutomaticReading: String get() = Texts.get(158)
        /** At the Bottom */
        val atTheBottom: String get() = Texts.get(159)
        /** What isn't here is in the menu at the top of the reader. */
        val whatIsntHereIsIn: String get() = Texts.get(160)
        /** In the Menu */
        val inTheMenu: String get() = Texts.get(161)
        /** Reset Reader Buttons */
        val resetReaderButtons: String get() = Texts.get(162)
        /** Reader Buttons */
        val readerButtons: String get() = Texts.get(163)
    }
    object filters {
        /** Yes */
        val yes: String get() = Texts.get(164)
        /** No */
        val no: String get() = Texts.get(165)
        /** Any */
        val any: String get() = Texts.get(166)
        /** Default */
        val default: String get() = Texts.get(167)
        /** Ongoing */
        val ongoing: String get() = Texts.get(168)
        /** Completed */
        val completed: String get() = Texts.get(169)
        /** Licensed */
        val licensed: String get() = Texts.get(170)
        /** Publishing Finished */
        val finished: String get() = Texts.get(171)
        /** Cancelled */
        val cancelled: String get() = Texts.get(172)
        /** On hiatus */
        val onHiatus: String get() = Texts.get(173)
        /** Not {name} */
        fun not(name: Any): String = Texts.get(174, null, "name" to name.toString())
        /** {count} included */
        fun included(count: Number): String = Texts.get(175, count, "count" to Texts.number(count))
        /** {count} excluded */
        fun excluded(count: Number): String = Texts.get(176, count, "count" to Texts.number(count))
        /** {name} from */
        fun from(name: Any): String = Texts.get(177, null, "name" to name.toString())
        /** {name} to */
        fun to(name: Any): String = Texts.get(178, null, "name" to name.toString())
        /** Filters */
        val filters: String get() = Texts.get(179)
        /** Save Search */
        val saveSearch: String get() = Texts.get(180)
        /** Save This Search… */
        val saveThisSearch: String get() = Texts.get(181)
        /** Saved searches */
        val savedSearches: String get() = Texts.get(182)
        /** Save as Shelf… */
        val saveAsShelf: String get() = Texts.get(183)
        /** It stands next to your categories, and holds whatever matches. Hold it there to delete it. */
        val itStandsNextToYour: String get() = Texts.get(184)
        /** New Shelf */
        val newShelf: String get() = Texts.get(185)
        /** Apply */
        val apply: String get() = Texts.get(186)
        /** Included */
        val included2: String get() = Texts.get(187)
        /** Excluded */
        val excluded2: String get() = Texts.get(188)
    }
    object chapters {
        /** Chapters */
        val chapters: String get() = Texts.get(189)
        /** No Source Yet */
        val noSourceYet: String get() = Texts.get(190)
        /** About */
        val about: String get() = Texts.get(191)
        /** Oneshot */
        val oneshot: String get() = Texts.get(192)
        /** This tracker has no chapter lists. Link a source at the top, and its chapters show here. */
        val noSourceText: String get() = Texts.get(193)
        /** Vol. {volume}, Chapter {number} */
        fun volumeChapter(number: Any, volume: Any): String = Texts.get(194, null, "number" to number.toString(), "volume" to volume.toString())
        /** Chapter {number} */
        fun chapter(number: Any): String = Texts.get(195, null, "number" to number.toString())
        /** Volume {number} */
        fun volume(number: Any): String = Texts.get(196, null, "number" to number.toString())
        /** Your progress goes back from chapter {from} to {to}. */
        fun goesBack(from: Any, to: Any): String = Texts.get(197, null, "from" to from.toString(), "to" to to.toString())
        /** Read */
        val readIt: String get() = Texts.get(198)
        /** Read */
        val isRead: String get() = Texts.get(199)
        /** Download */
        val downloadIt: String get() = Texts.get(200)
        /** Link Source */
        val linkASource: String get() = Texts.get(201)
        /** Oldest */
        val oldest: String get() = Texts.get(202)
        /** Newest */
        val newest: String get() = Texts.get(203)
        /** No chapters */
        val noChapters: String get() = Texts.get(204)
        /** Nothing is out in this language yet. */
        val nothingIsOutInThis: String get() = Texts.get(205)
        /** Only hidden groups */
        val onlyHiddenGroups: String get() = Texts.get(206)
        /** All chapters are from groups you hid. */
        val allChaptersAreFromGroups: String get() = Texts.get(207)
        /** All read */
        val allRead: String get() = Texts.get(208)
        /** No bookmarks */
        val noBookmarks: String get() = Texts.get(209)
        /** No downloads */
        val noDownloads: String get() = Texts.get(210)
        /** Select up to Here */
        val selectUpToHere: String get() = Texts.get(211)
        /** Read Privately */
        val readPrivately: String get() = Texts.get(212)
        /** Details */
        val details: String get() = Texts.get(213)
        /** Comments */
        val comments: String get() = Texts.get(214)
        /** Remove Bookmark */
        val removeBookmark: String get() = Texts.get(215)
        /** Bookmark */
        val bookmark: String get() = Texts.get(216)
        /** More from {group} */
        fun moreFrom(group: Any): String = Texts.get(217, null, "group" to group.toString())
        /** More from Groups */
        val moreFromGroups: String get() = Texts.get(218)
        /** Mark as Read */
        val markAsRead: String get() = Texts.get(219)
        /** Mark Older as Read */
        val markOlderAsRead: String get() = Texts.get(220)
        /** Mark as Unread */
        val markAsUnread: String get() = Texts.get(221)
        /** Remove Download */
        val removeDownload: String get() = Texts.get(222)
        /** Select */
        val select: String get() = Texts.get(223)
        /** Language */
        val language: String get() = Texts.get(224)
        /** Reverses the order */
        val reversesTheOrder: String get() = Texts.get(225)
        /** Chapter options */
        val chapterOptions: String get() = Texts.get(226)
        /** Always Keep Ready */
        val alwaysKeepReady: String get() = Texts.get(227)
        /** Mark Read */
        val markRead: String get() = Texts.get(228)
        /** Mark Unread */
        val markUnread: String get() = Texts.get(229)
        /** Bookmarked */
        val bookmarked: String get() = Texts.get(230)
        /** Next */
        val next: String get() = Texts.get(231)
        /** Then chapters open here. */
        val thenChaptersOpenHere: String get() = Texts.get(232)
        /** Last chapter you read */
        val lastChapterYouRead: String get() = Texts.get(233)
        /** Mark as Read up to Here */
        val markAsReadUpTo: String get() = Texts.get(234)
        /** This also adds the series to your library. */
        val thisAlsoAddsTheSeries: String get() = Texts.get(235)
        /** Releases */
        val releases: String get() = Texts.get(236)
        /** Unknown group */
        val unknownGroup: String get() = Texts.get(237)
        /** Official */
        val official: String get() = Texts.get(238)
    }
    object comments {
        /** This is no place for comments */
        val thisIsNoPlaceForComments: String get() = Texts.get(239)
        /** Comments */
        val comments: String get() = Texts.get(240)
        /** Comments are turned off. */
        val commentsAreTurnedOff: String get() = Texts.get(241)
        /** Choose Series… */
        val chooseSeries: String get() = Texts.get(242)
        /** Look for It… */
        val lookForIt: String get() = Texts.get(243)
        /** Wrong Series? */
        val wrongSeries: String get() = Texts.get(244)
        /** Write a Comment */
        val writeAComment: String get() = Texts.get(245)
        /** It isn't clear which series on {name} this is. */
        fun unsure(name: Any): String = Texts.get(246, null, "name" to name.toString())
        /** {name} doesn't seem to have this series. */
        fun missingSeries(name: Any): String = Texts.get(247, null, "name" to name.toString())
        /** {name} doesn't have this chapter. */
        fun noChapter(name: Any): String = Texts.get(248, null, "name" to name.toString())
        /** {name} doesn't have this series. */
        fun noSeries(name: Any): String = Texts.get(249, null, "name" to name.toString())
        /** No comments on {name} yet. */
        fun noneYet(name: Any): String = Texts.get(250, null, "name" to name.toString())
        /** Comments on {name} */
        fun onProvider(name: Any): String = Texts.get(251, null, "name" to name.toString())
        /** {count} comments on {name} */
        fun countOnProvider(count: Number, name: Any): String = Texts.get(252, count, "count" to Texts.number(count), "name" to name.toString())
        /** {count} more answers */
        fun moreAnswers(count: Number): String = Texts.get(253, count, "count" to Texts.number(count))
        /** {count} likes */
        fun likes(count: Number): String = Texts.get(254, count, "count" to Texts.number(count))
        /** Looking on {name}… */
        fun lookingOn(name: Any): String = Texts.get(255, null, "name" to name.toString())
        /** Copy Text */
        val copyText: String get() = Texts.get(256)
        /** Picture */
        val picture: String get() = Texts.get(257)
        /** Look for It Again */
        val lookForItAgain: String get() = Texts.get(258)
        /** On Series */
        val onSeries: String get() = Texts.get(259)
        /** On Chapters */
        val onChapters: String get() = Texts.get(260)
        /** They show whichever tracker you use. Swipe one to remove it. */
        val theyShowOnEveryTracker: String get() = Texts.get(261)
        /** Best */
        val best: String get() = Texts.get(262)
        /** Newest */
        val newest: String get() = Texts.get(263)
        /** {count} agree */
        fun agree(count: Number): String = Texts.get(264, count, "count" to Texts.number(count))
        /** {count} disagree */
        fun disagree(count: Number): String = Texts.get(265, count, "count" to Texts.number(count))
        /** {count} answers */
        fun answers(count: Number): String = Texts.get(266, count, "count" to Texts.number(count))
    }
    object covers {
        /** That picture isn't kept anymore */
        val thatPictureIsntKeptAnymore: String get() = Texts.get(267)
        /** Your Picture */
        val yourPicture: String get() = Texts.get(268)
        /** Share or Save */
        val shareOrSave: String get() = Texts.get(269)
        /** Cover */
        val cover: String get() = Texts.get(270)
        /** Use as Cover */
        val useAsCover: String get() = Texts.get(271)
        /** In Use */
        val inUse: String get() = Texts.get(272)
        /** Back to the Usual Cover */
        val backToTheUsualCover: String get() = Texts.get(273)
    }
    object downloads {
        /** Next Chapter */
        val nextChapter: String get() = Texts.get(274)
        /** Next 5 */
        val next5: String get() = Texts.get(275)
        /** Next 10 */
        val next10: String get() = Texts.get(276)
        /** The Only One Left */
        val theOnlyOneLeft: String get() = Texts.get(277)
        /** You're offline. These are your downloads. */
        val youreOfflineTheseAreYourDownloads: String get() = Texts.get(278)
        /** No source is linked */
        val noSourceIsLinked: String get() = Texts.get(279)
        /** The sources don't have this chapter, or it isn't clear which one it is */
        val theSourcesDontHaveThisChapter: String get() = Texts.get(280)
        /** The source sent something that isn't a picture */
        val theSourceSentSomethingThatIsnt: String get() = Texts.get(281)
        /** All {count} Unread */
        fun allUnread(count: Number): String = Texts.get(282, count, "count" to Texts.number(count))
        /** All {count} */
        fun allCount(count: Number): String = Texts.get(283, count, "count" to Texts.number(count))
        /** {chapter} · {number} of {total} */
        fun progress(chapter: Any, number: Any, total: Any): String = Texts.get(284, null, "chapter" to chapter.toString(), "number" to number.toString(), "total" to total.toString())
        /** Downloading, {done} of {count} pages */
        fun downloadingPages(count: Number, done: Any): String = Texts.get(285, count, "count" to Texts.number(count), "done" to done.toString())
        /** Waiting for Wi-Fi */
        val waitingForWiFi: String get() = Texts.get(286)
        /** Downloading */
        val downloading: String get() = Texts.get(287)
        /** Getting ready */
        val gettingReady: String get() = Texts.get(288)
        /** Downloaded */
        val downloaded: String get() = Texts.get(289)
        /** Waiting to download */
        val waitingToDownload: String get() = Texts.get(290)
        /** Couldn't be downloaded */
        val couldntBeDownloaded: String get() = Texts.get(291)
        /** Downloads */
        val downloads: String get() = Texts.get(292)
        /** No downloads */
        val noDownloads: String get() = Texts.get(293)
        /** Hold a chapter in a series' list to download it. */
        val holdAChapterInA: String get() = Texts.get(294)
        /** Resume */
        val resume: String get() = Texts.get(295)
        /** Pause */
        val pause: String get() = Texts.get(296)
        /** Cancel All */
        val cancelAll: String get() = Texts.get(297)
        /** Cancel all downloads? */
        val cancelAllDownloads: String get() = Texts.get(298)
        /** Cancel Downloads */
        val cancelDownloads: String get() = Texts.get(299)
        /** What is already here stays. */
        val whatIsAlreadyHereStays: String get() = Texts.get(300)
        /** Download Next */
        val downloadNext: String get() = Texts.get(301)
        /** Open Series */
        val openSeries: String get() = Texts.get(302)
        /** Paused */
        val paused: String get() = Texts.get(303)
        /** Waiting */
        val waiting: String get() = Texts.get(304)
        /** On This Device */
        val onThisDevice: String get() = Texts.get(305)
        /** Delete All Downloads */
        val deleteAllDownloads: String get() = Texts.get(306)
        /** Delete all downloads? */
        val deleteAllDownloads2: String get() = Texts.get(307)
        /** Delete All */
        val deleteAll: String get() = Texts.get(308)
        /** The source sent something that isn't a picture. */
        val theSourceSentSomethingThat: String get() = Texts.get(309)
        /** Remove Downloads */
        val removeDownloads: String get() = Texts.get(310)
    }
    object everything {
        /** Sources */
        val sources: String get() = Texts.get(311)
        /** All your reading sources in one place, with a library on this device that also shows what your trackers have. */
        val allYourReadingSourcesInOne: String get() = Texts.get(312)
        /** Home */
        val home: String get() = Texts.get(313)
        /** This Device */
        val thisDevice: String get() = Texts.get(314)
        /** This source isn't installed anymore */
        val thisSourceIsntInstalledAnymore: String get() = Texts.get(315)
        /** This series isn't from a reading source */
        val thisSeriesIsntFromAReading: String get() = Texts.get(316)
        /** All Sources */
        val allSources: String get() = Texts.get(317)
        /** Source */
        val source: String get() = Texts.get(318)
        /** New Chapters */
        val newChapters: String get() = Texts.get(319)
        /** Continue Reading */
        val continueReading: String get() = Texts.get(320)
        /** Add sources to search and read them all from here. */
        val addSourcesToSearchAndRead: String get() = Texts.get(321)
        /** A tracker finds new series and keeps your library safe with an account. You can also go without one, and only use sources. */
        val aTrackerFindsNewSeriesAnd: String get() = Texts.get(322)
        /** No Sources Yet */
        val noSourcesYet: String get() = Texts.get(323)
        /** Welcome to Vendetta */
        val welcomeToVendetta: String get() = Texts.get(324)
        /** Add Sources */
        val addSources: String get() = Texts.get(325)
        /** Add a Tracker */
        val addATracker: String get() = Texts.get(326)
        /** Popular */
        val popular: String get() = Texts.get(327)
        /** Latest */
        val latest: String get() = Texts.get(328)
        /** Search and Filter */
        val searchAndFilter: String get() = Texts.get(329)
        /** It took too long to answer */
        val itTookTooLongToAnswer: String get() = Texts.get(330)
        /** Open Page */
        val openPage: String get() = Texts.get(331)
        /** Share */
        val share: String get() = Texts.get(332)
        /** Status */
        val status: String get() = Texts.get(333)
        /** Light */
        val light: String get() = Texts.get(334)
        /** Dark */
        val dark: String get() = Texts.get(335)
        /** Black */
        val black: String get() = Texts.get(336)
        /** The filters of {source} didn't load. {reason} */
        fun filtersFailed(reason: Any, source: Any): String = Texts.get(337, null, "reason" to reason.toString(), "source" to source.toString())
        /** Couldn't search {sources} */
        fun couldntSearch(sources: Any): String = Texts.get(338, null, "sources" to sources.toString())
        /** Multilingual */
        val multilingual: String get() = Texts.get(339)
        /** Search all sources */
        val searchAllSources: String get() = Texts.get(340)
        /** There are no sources yet. Add some in Settings › Reading Sources. */
        val noSourcesNote: String get() = Texts.get(341)
    }
    object dates {
        /** Next chapter expected around {weekday} */
        fun expectedOnWeekday(weekday: Any): String = Texts.get(342, null, "weekday" to weekday.toString())
        /** Next chapter expected around {day} {month} */
        fun expectedOnDate(day: Any, month: Any): String = Texts.get(343, null, "day" to day.toString(), "month" to month.toString())
        /** Thursday */
        val thursday: String get() = Texts.get(344)
        /** Friday */
        val friday: String get() = Texts.get(345)
        /** Saturday */
        val saturday: String get() = Texts.get(346)
        /** Sunday */
        val sunday: String get() = Texts.get(347)
        /** Monday */
        val monday: String get() = Texts.get(348)
        /** Tuesday */
        val tuesday: String get() = Texts.get(349)
        /** Wednesday */
        val wednesday: String get() = Texts.get(350)
        /** January */
        val january: String get() = Texts.get(351)
        /** February */
        val february: String get() = Texts.get(352)
        /** March */
        val march: String get() = Texts.get(353)
        /** April */
        val april: String get() = Texts.get(354)
        /** May */
        val may: String get() = Texts.get(355)
        /** June */
        val june: String get() = Texts.get(356)
        /** July */
        val july: String get() = Texts.get(357)
        /** August */
        val august: String get() = Texts.get(358)
        /** September */
        val september: String get() = Texts.get(359)
        /** October */
        val october: String get() = Texts.get(360)
        /** November */
        val november: String get() = Texts.get(361)
        /** December */
        val december: String get() = Texts.get(362)
        /** Next chapter expected any day now */
        val nextChapterExpectedAnyDayNow: String get() = Texts.get(363)
        /** Next chapter expected around tomorrow */
        val nextChapterExpectedAroundTomorrow: String get() = Texts.get(364)
    }
    object sources {
        /** Off */
        val isOff: String get() = Texts.get(365)
        /** Repositories need an address that starts with https:// */
        val repositoriesNeedAnAddressThatStarts: String get() = Texts.get(366)
        /** The file is too large */
        val theFileIsTooLarge: String get() = Texts.get(367)
        /** This source isn't installed */
        val thisSourceIsntInstalled: String get() = Texts.get(368)
        /** No repository offers this source */
        val noRepositoryOffersThisSource: String get() = Texts.get(369)
        /** The repository sent another source than it promised */
        val theRepositorySentAnotherSourceThan: String get() = Texts.get(370)
        /** This repository only has the older kind of index. Vendetta needs one that also offers an index.pb */
        val thisRepositoryOnlyHasTheOlder: String get() = Texts.get(371)
        /** This repository has no sources that Vendetta can run */
        val thisRepositoryHasNoSourcesThat: String get() = Texts.get(372)
        /** This isn't a source repository. Its address usually ends with index.pb */
        val thisIsntASourceRepositoryIts: String get() = Texts.get(373)
        /** This link belongs to a server. Link the series again */
        val thisLinkBelongsToAServer: String get() = Texts.get(374)
        /** This version of Vendetta can't run sources itself */
        val thisVersionOfVendettaCantRun: String get() = Texts.get(375)
        /** Connect a Suwayomi server first */
        val connectASuwayomiServerFirst: String get() = Texts.get(376)
        /** This isn't a server address. It looks like 192.168.1.10:4567 */
        val thisIsntAServerAddressIt: String get() = Texts.get(377)
        /** The server refused the user name or password */
        val theServerRefusedTheUserName: String get() = Texts.get(378)
        /** The server wants a user name and password */
        val theServerWantsAUserName: String get() = Texts.get(379)
        /** There is no Suwayomi server at this address */
        val thereIsNoSuwayomiServerAt: String get() = Texts.get(380)
        /** The server sent an empty answer */
        val theServerSentAnEmptyAnswer: String get() = Texts.get(381)
        /** The source's settings changed. Open them again */
        val theSourcesSettingsChangedOpenThem: String get() = Texts.get(382)
        /** This link belongs to another kind of server */
        val thisLinkBelongsToAnotherKind: String get() = Texts.get(383)
        /** The source failed without saying why */
        val theSourceFailedWithoutSayingWhy: String get() = Texts.get(384)
        /** {name} changed its key, so its updates are on hold. If you know why, remove it and add it again */
        fun changedKey(name: Any): String = Texts.get(385, null, "name" to name.toString())
        /** The part that runs sources didn't start: {reason} */
        fun didntStart(reason: Any): String = Texts.get(386, null, "reason" to reason.toString())
        /** {count} hidden */
        fun hiddenCount(count: Number): String = Texts.get(387, count, "count" to Texts.number(count))
        /** {count} for adults only are hidden. “Show Mature Content” in the general settings shows them. */
        fun adultsOnly(count: Number): String = Texts.get(388, count, "count" to Texts.number(count))
        /** {language} · Server */
        fun onServer(language: Any): String = Texts.get(389, null, "language" to language.toString())
        /** Vendetta comes without any. Sources are programs by other people that run inside Vendetta, so only add repositories you trust. */
        val runInside: String get() = Texts.get(390)
        /** Vendetta comes without any. Sources are programs by other people that run on your server, so only add repositories you trust. */
        val runOnServer: String get() = Texts.get(391)
        /** The part that runs sources stopped working. Restart Vendetta. */
        val thePartThatRunsSources: String get() = Texts.get(392)
        /** The app is incomplete. */
        val theAppIsIncomplete: String get() = Texts.get(393)
        /** Get Sources */
        val getSources: String get() = Texts.get(394)
        /** Source Repositories */
        val sourceRepositories: String get() = Texts.get(395)
        /** Add a repository, then get sources from it. */
        val addARepositoryThenGet: String get() = Texts.get(396)
        /** Move Series */
        val moveSeries: String get() = Texts.get(397)
        /** Links everything you read with one source to another. */
        val linksEverythingYouReadWith: String get() = Texts.get(398)
        /** Source Updates */
        val sourceUpdates: String get() = Texts.get(399)
        /** Look for Updates Daily */
        val lookForUpdatesDaily: String get() = Texts.get(400)
        /** Install Them Automatically */
        val installThemAutomatically: String get() = Texts.get(401)
        /** Suwayomi Server */
        val suwayomiServer: String get() = Texts.get(402)
        /** Reading Sources */
        val readingSources: String get() = Texts.get(403)
        /** Server */
        val server: String get() = Texts.get(404)
        /** Address */
        val address: String get() = Texts.get(405)
        /** User */
        val user: String get() = Texts.get(406)
        /** Disconnect */
        val disconnect: String get() = Texts.get(407)
        /** Disconnect the server? */
        val disconnectTheServer: String get() = Texts.get(408)
        /** Linked series stay linked for when you connect it again. */
        val linkedSeriesStayLinkedFor: String get() = Texts.get(409)
        /** Sources */
        val sources: String get() = Texts.get(410)
        /** Languages */
        val languages: String get() = Texts.get(411)
        /** Pinned */
        val pinned: String get() = Texts.get(412)
        /** Unpin */
        val unpin: String get() = Texts.get(413)
        /** Pin */
        val pin: String get() = Texts.get(414)
        /** Turn On */
        val turnOn: String get() = Texts.get(415)
        /** Turn Off */
        val turnOff: String get() = Texts.get(416)
        /** User name */
        val userName: String get() = Texts.get(417)
        /** User name, if it has one */
        val userNameIfItHas: String get() = Texts.get(418)
        /** Password */
        val password: String get() = Texts.get(419)
        /** Connecting… */
        val connecting: String get() = Texts.get(420)
        /** Connect */
        val connect: String get() = Texts.get(421)
        /** Suwayomi is a free program for your computer or home server. It runs Mihon's sources, and Vendetta reads through it. */
        val suwayomiIsAFreeProgram: String get() = Texts.get(422)
        /** Get Suwayomi */
        val getSuwayomi: String get() = Texts.get(423)
        /** None */
        val none: String get() = Texts.get(424)
        /** Updates */
        val updates: String get() = Texts.get(425)
        /** Update All */
        val updateAll: String get() = Texts.get(426)
        /** Installed */
        val installed: String get() = Texts.get(427)
        /** Available */
        val available: String get() = Texts.get(428)
        /** Add a source repository */
        val addASourceRepository: String get() = Texts.get(429)
        /** Vendetta comes without any. Sources are made by others, so only add repositories you trust. */
        val vendettaComesWithoutAnySources: String get() = Texts.get(430)
        /** Search sources */
        val searchSources: String get() = Texts.get(431)
        /** Series linked to it can't be read until it is back. */
        val seriesLinkedToItCant: String get() = Texts.get(432)
        /** No longer offered */
        val noLongerOffered: String get() = Texts.get(433)
        /** Update */
        val update: String get() = Texts.get(434)
        /** Install */
        val install: String get() = Texts.get(435)
        /** Add Repository… */
        val addRepository: String get() = Texts.get(436)
        /** Add Repository */
        val addRepository2: String get() = Texts.get(437)
        /** Enter the address of the repository's index. */
        val enterTheAddressOfThe: String get() = Texts.get(438)
        /** Not Working */
        val problems: String get() = Texts.get(439)
        /** These failed the last time they were used, or are gone while series still use them. */
        val problemsText: String get() = Texts.get(440)
        /** Used by {count} series */
        fun neededBy(count: Number): String = Texts.get(441, count, "count" to Texts.number(count))
        /** Dismiss */
        val dismiss: String get() = Texts.get(442)
    }
    object import {
        /** This is a backup of Vendetta itself. Restore it instead */
        val thisIsABackupOfVendetta: String get() = Texts.get(443)
        /** This isn't a backup of Vendetta, Mihon, Aidoku or Paperback */
        val thisIsntABackupOfVendetta: String get() = Texts.get(444)
        /** This backup is too large */
        val thisBackupIsTooLarge: String get() = Texts.get(445)
        /** There are no series in this {app} backup */
        fun noSeries(app: Any): String = Texts.get(446, null, "app" to app.toString())
        /** Import from {app} */
        fun fromApp(app: Any): String = Texts.get(447, null, "app" to app.toString())
        /** They are added to your {tracker} account too. Progress never goes back. */
        fun toAccount(tracker: Any): String = Texts.get(448, null, "tracker" to tracker.toString())
        /** To read them here, get the sources {names}. */
        fun getSources(names: Any): String = Texts.get(449, null, "names" to names.toString())
        /** Imported {series} and {chapters}. */
        fun done(chapters: Any, series: Any): String = Texts.get(450, null, "chapters" to chapters.toString(), "series" to series.toString())
        /** Import {count} series? */
        fun question(count: Number): String = Texts.get(451, count, "count" to Texts.number(count))
        /** Import */
        val import: String get() = Texts.get(452)
        /** Progress never goes back. */
        val progressNeverGoesBack: String get() = Texts.get(453)
    }
    object historyPeriod {
        /** Last Hour */
        val hour: String get() = Texts.get(454)
        /** Last 24 Hours */
        val day: String get() = Texts.get(455)
        /** Last 7 Days */
        val week: String get() = Texts.get(456)
        /** Everything */
        val all: String get() = Texts.get(457)
    }
    object plugins {
        /** The plugin file is damaged: its checksum doesn't match */
        val thePluginFileIsDamagedIts: String get() = Texts.get(458)
        /** The plugin contains an unsafe path */
        val thePluginContainsAnUnsafePath: String get() = Texts.get(459)
        /** The plugin is too large */
        val thePluginIsTooLarge: String get() = Texts.get(460)
        /** The plugin has no manifest.json */
        val thePluginHasNoManifestJson: String get() = Texts.get(461)
        /** The plugin isn't the one that the repository describes */
        val thePluginIsntTheOneThat: String get() = Texts.get(462)
        /** The plugin has no plugin.js */
        val thePluginHasNoPluginJs: String get() = Texts.get(463)
        /** This one is part of the app */
        val thisOneIsPartOfThe: String get() = Texts.get(464)
        /** This repository needs a newer version of Vendetta */
        val thisRepositoryNeedsANewerVersion: String get() = Texts.get(465)
        /** This isn't a Vendetta repository */
        val thisIsntAVendettaRepository: String get() = Texts.get(466)
        /** This repository is already added */
        val thisRepositoryIsAlreadyAdded: String get() = Texts.get(467)
        /** Remove the tracker first to install it from another repository */
        val removeTheTrackerFirstToInstall: String get() = Texts.get(468)
        /** This repository was removed */
        val thisRepositoryWasRemoved: String get() = Texts.get(469)
        /** This repository's signing key changed. Approve it first */
        val thisRepositorysSigningKeyChangedApprove: String get() = Texts.get(470)
        /** The file is too large */
        val theFileIsTooLarge: String get() = Texts.get(471)
        /** This isn't a web address */
        val thisIsntAWebAddress: String get() = Texts.get(472)
        /** Repositories need an https address */
        val repositoriesNeedAnHttpsAddress: String get() = Texts.get(473)
        /** Repositories need https addresses */
        val repositoriesNeedHttpsAddresses: String get() = Texts.get(474)
        /** The repository's signing key is damaged */
        val theRepositorysSigningKeyIsDamaged: String get() = Texts.get(475)
        /** The plugin isn't signed by this repository's publisher */
        val thePluginIsntSignedByThis: String get() = Texts.get(476)
    }
    object settingsScreen {
        /** General */
        val general: String get() = Texts.get(477)
        /** Appearance */
        val appearance: String get() = Texts.get(478)
        /** Library and Chapters */
        val library: String get() = Texts.get(479)
        /** Reader */
        val reader: String get() = Texts.get(480)
        /** Reading Sources */
        val sources: String get() = Texts.get(481)
        /** Comments */
        val comments: String get() = Texts.get(482)
        /** Downloads */
        val downloads: String get() = Texts.get(483)
        /** Notifications */
        val notifications: String get() = Texts.get(484)
        /** Privacy */
        val privacy: String get() = Texts.get(485)
        /** Backup */
        val backup: String get() = Texts.get(486)
        /** Storage */
        val storage: String get() = Texts.get(487)
        /** About */
        val about: String get() = Texts.get(488)
        /** Tracker */
        val tracker: String get() = Texts.get(489)
    }
    object settingsMenu {
        /** Get Sources */
        val getSources: String get() = Texts.get(490)
        /** Source Repositories */
        val sourceRepositories: String get() = Texts.get(491)
        /** Sources */
        val sources: String get() = Texts.get(492)
        /** Languages */
        val languages: String get() = Texts.get(493)
        /** Settings of a Source */
        val settingsOfASource: String get() = Texts.get(494)
        /** Move Series */
        val moveSeries: String get() = Texts.get(495)
        /** Source Updates */
        val sourceUpdates: String get() = Texts.get(496)
        /** Files */
        val files: String get() = Texts.get(497)
        /** Komga */
        val komga: String get() = Texts.get(498)
        /** Suwayomi Server */
        val suwayomiServer: String get() = Texts.get(499)
        /** Show Comments From */
        val showCommentsFrom: String get() = Texts.get(500)
        /** Back Up Now */
        val backUpNow: String get() = Texts.get(501)
        /** Export a Backup */
        val exportABackup: String get() = Texts.get(502)
        /** Restore a Backup */
        val restoreABackup: String get() = Texts.get(503)
        /** Copy to a Folder */
        val copyToAFolder: String get() = Texts.get(504)
        /** Import from Another App */
        val importFromAnotherApp: String get() = Texts.get(505)
        /** Chapter Pages */
        val chapterPages: String get() = Texts.get(506)
        /** Covers */
        val covers: String get() = Texts.get(507)
        /** Lists and Series */
        val listsAndSeries: String get() = Texts.get(508)
        /** Keep Pages Up To */
        val keepPagesUpTo: String get() = Texts.get(509)
        /** Clear Website Data */
        val clearWebsiteData: String get() = Texts.get(510)
        /** Version */
        val version: String get() = Texts.get(511)
        /** Licences */
        val licences: String get() = Texts.get(512)
        /** Update Trackers */
        val updateTrackers: String get() = Texts.get(513)
        /** Log */
        val log: String get() = Texts.get(514)
        /** Reset All Settings */
        val resetAllSettings: String get() = Texts.get(515)
        /** Tap one for what is only its own: account, theme, tabs, pages, categories and progress. */
        val tapOneForItsOwn: String get() = Texts.get(516)
        /** For All Trackers */
        val forAllTrackers: String get() = Texts.get(517)
    }
    object page {
        /** Releasing */
        val releasing: String get() = Texts.get(518)
        /** Completed */
        val completed: String get() = Texts.get(519)
        /** On Hiatus */
        val onHiatus: String get() = Texts.get(520)
        /** Cancelled */
        val cancelled: String get() = Texts.get(521)
        /** Upcoming */
        val upcoming: String get() = Texts.get(522)
        /** Positive */
        val positive: String get() = Texts.get(523)
        /** Mixed */
        val mixed: String get() = Texts.get(524)
        /** Negative */
        val negative: String get() = Texts.get(525)
        /** Notice */
        val notice: String get() = Texts.get(526)
        /** Buttons */
        val buttons: String get() = Texts.get(527)
        /** Links */
        val links: String get() = Texts.get(528)
        /** Banner */
        val banner: String get() = Texts.get(529)
        /** People */
        val people: String get() = Texts.get(530)
        /** Comments */
        val comments: String get() = Texts.get(531)
        /** Articles */
        val articles: String get() = Texts.get(532)
        /** Reviews */
        val reviews: String get() = Texts.get(533)
        /** Numbers */
        val numbers: String get() = Texts.get(534)
        /** Series */
        val series: String get() = Texts.get(535)
        /** Edit Page */
        val editPage: String get() = Texts.get(536)
        /** Loading… */
        val loading: String get() = Texts.get(537)
        /** Show More */
        val showMore: String get() = Texts.get(538)
        /** Search */
        val search: String get() = Texts.get(539)
        /** See all */
        val seeAll: String get() = Texts.get(540)
        /** Shows all */
        val showsAll: String get() = Texts.get(541)
        /** Loading */
        val loading2: String get() = Texts.get(542)
        /** Trying… */
        val trying: String get() = Texts.get(543)
        /** Try again */
        val tryAgain: String get() = Texts.get(544)
    }
    object news {
        /** New Chapter */
        val newChapter: String get() = Texts.get(545)
        /** In a series that you're reading */
        val inASeriesThatYoureReading: String get() = Texts.get(546)
        /** Chapter {number} is out */
        fun chapterOut(number: Any): String = Texts.get(547, null, "number" to number.toString())
        /** Chapters {first} and {last} are out */
        fun twoOut(first: Any, last: Any): String = Texts.get(548, null, "first" to first.toString(), "last" to last.toString())
        /** Chapters {first} to {last} are out */
        fun manyOut(first: Any, last: Any): String = Texts.get(549, null, "first" to first.toString(), "last" to last.toString())
    }
    object startTab {
        /** First Tab */
        val first: String get() = Texts.get(550)
        /** Library */
        val library: String get() = Texts.get(551)
        /** Search */
        val search: String get() = Texts.get(552)
    }
    object corners {
        /** Automatic */
        val tracker: String get() = Texts.get(553)
        /** Square */
        val square: String get() = Texts.get(554)
        /** Slight */
        val small: String get() = Texts.get(555)
        /** Rounded */
        val large: String get() = Texts.get(556)
    }
    object chapterTitles {
        /** Shown */
        val shown: String get() = Texts.get(557)
        /** Hidden Until Read */
        val unread: String get() = Texts.get(558)
        /** Hidden */
        val hidden: String get() = Texts.get(559)
    }
    object marginUse {
        /** Always */
        val always: String get() = Texts.get(560)
        /** Only Upright */
        val upright: String get() = Texts.get(561)
        /** Only Sideways */
        val sideways: String get() = Texts.get(562)
    }
    object backupEvery {
        /** Never */
        val never: String get() = Texts.get(563)
        /** Every Day */
        val day: String get() = Texts.get(564)
        /** Every Week */
        val week: String get() = Texts.get(565)
    }
    object afterReading {
        /** Keep It */
        val keep: String get() = Texts.get(566)
        /** Delete It */
        val remove: String get() = Texts.get(567)
        /** Keep the Last One */
        val keep1: String get() = Texts.get(568)
        /** Keep the Last 3 */
        val keep3: String get() = Texts.get(569)
        /** Keep the Last 5 */
        val keep5: String get() = Texts.get(570)
    }
    object unreadMark {
        /** Number */
        val number: String get() = Texts.get(571)
        /** Dot */
        val dot: String get() = Texts.get(572)
        /** Off */
        val off: String get() = Texts.get(573)
    }
    object libraryGrouping {
        /** Nothing */
        val off: String get() = Texts.get(574)
        /** Status */
        val status: String get() = Texts.get(575)
        /** Category */
        val category: String get() = Texts.get(576)
        /** Type */
        val type: String get() = Texts.get(577)
        /** Reading Source */
        val source: String get() = Texts.get(578)
    }
    object volumeKeys {
        /** Turn Pages */
        val on: String get() = Texts.get(579)
        /** Turn Pages, Reversed */
        val reversed: String get() = Texts.get(580)
        /** Volume */
        val off: String get() = Texts.get(581)
    }
    object stopAfter {
        /** Never */
        val never: String get() = Texts.get(582)
        /** 15 Minutes */
        val quarter: String get() = Texts.get(583)
        /** 30 Minutes */
        val half: String get() = Texts.get(584)
        /** 1 Hour */
        val hour: String get() = Texts.get(585)
        /** 2 Hours */
        val twoHours: String get() = Texts.get(586)
    }
    object appIcon {
        /** Default (Vendetta) */
        val v: String get() = Texts.get(587)
        /** Mihon-Like (ふくしゅう) */
        val fu: String get() = Texts.get(588)
        /** Aidoku-Like (復讐) */
        val fuku: String get() = Texts.get(589)
    }
    object dateStyle {
        /** Time Ago */
        val relative: String get() = Texts.get(590)
        /** Date */
        val date: String get() = Texts.get(591)
    }
    object readerMode {
        /** Automatic */
        val automatic: String get() = Texts.get(592)
        /** Right to Left */
        val rightToLeft: String get() = Texts.get(593)
        /** Left to Right */
        val leftToRight: String get() = Texts.get(594)
        /** Top to Bottom */
        val vertical: String get() = Texts.get(595)
        /** Long Strip */
        val strip: String get() = Texts.get(596)
        /** Long Strip with Gaps */
        val stripWithGaps: String get() = Texts.get(597)
    }
    object tapZones {
        /** Automatic */
        val automatic: String get() = Texts.get(598)
        /** Left and Right */
        val sides: String get() = Texts.get(599)
        /** L Shape */
        val lshape: String get() = Texts.get(600)
        /** Kindle */
        val kindle: String get() = Texts.get(601)
        /** Edges */
        val edges: String get() = Texts.get(602)
        /** Off */
        val off: String get() = Texts.get(603)
    }
    object tapSize {
        /** Small */
        val small: String get() = Texts.get(604)
        /** Medium */
        val medium: String get() = Texts.get(605)
        /** Large */
        val large: String get() = Texts.get(606)
    }
    object tapSwap {
        /** Off */
        val none: String get() = Texts.get(607)
        /** Left and Right */
        val horizontal: String get() = Texts.get(608)
        /** Top and Bottom */
        val vertical: String get() = Texts.get(609)
        /** Both */
        val both: String get() = Texts.get(610)
    }
    object pageFit {
        /** Whole Page */
        val screen: String get() = Texts.get(611)
        /** Fill Width */
        val width: String get() = Texts.get(612)
        /** Fill Height */
        val height: String get() = Texts.get(613)
        /** Original Size */
        val original: String get() = Texts.get(614)
    }
    object pageStart {
        /** Where Reading Starts */
        val automatic: String get() = Texts.get(615)
        /** Left */
        val left: String get() = Texts.get(616)
        /** Center */
        val center: String get() = Texts.get(617)
        /** Right */
        val right: String get() = Texts.get(618)
    }
    object widePages {
        /** Show Whole */
        val whole: String get() = Texts.get(619)
        /** Fill Height */
        val zoom: String get() = Texts.get(620)
        /** Split in Two */
        val split: String get() = Texts.get(621)
        /** Rotate */
        val rotate: String get() = Texts.get(622)
    }
    object twoPages {
        /** Never */
        val never: String get() = Texts.get(623)
        /** In Landscape */
        val landscape: String get() = Texts.get(624)
        /** Always */
        val always: String get() = Texts.get(625)
    }
    object readerBackdrop {
        /** Black */
        val black: String get() = Texts.get(626)
        /** Gray */
        val gray: String get() = Texts.get(627)
        /** White */
        val white: String get() = Texts.get(628)
        /** Automatic */
        val system: String get() = Texts.get(629)
        /** Match the Page */
        val page: String get() = Texts.get(630)
    }
    object readerRotation {
        /** Follow the Device */
        val free: String get() = Texts.get(631)
        /** Portrait */
        val portrait: String get() = Texts.get(632)
        /** Landscape */
        val landscape: String get() = Texts.get(633)
    }
    object settings {
        /** Green goes on, orange goes back, and the rest shows the controls. */
        val greenGoesOnOrangeGoesBack: String get() = Texts.get(634)
        /** Pages */
        val pages: String get() = Texts.get(635)
        /** Size */
        val size: String get() = Texts.get(636)
        /** Start At */
        val startAt: String get() = Texts.get(637)
        /** Wide Pages */
        val widePages: String get() = Texts.get(638)
        /** Swap the Halves */
        val swapTheHalves: String get() = Texts.get(639)
        /** Two Pages */
        val twoPages: String get() = Texts.get(640)
        /** First Page Alone */
        val firstPageAlone: String get() = Texts.get(641)
        /** Crop Borders */
        val cropBorders: String get() = Texts.get(642)
        /** Swipe Down to Close */
        val swipeDownToClose: String get() = Texts.get(643)
        /** Taps on Pages */
        val tapsOnPages: String get() = Texts.get(644)
        /** Taps */
        val taps: String get() = Texts.get(645)
        /** Tap Zones */
        val tapZones: String get() = Texts.get(646)
        /** Size of the Zones */
        val sizeOfTheZones: String get() = Texts.get(647)
        /** Swap Sides */
        val swapSides: String get() = Texts.get(648)
        /** Strips */
        val strips: String get() = Texts.get(649)
        /** Side Margins */
        val sideMargins: String get() = Texts.get(650)
        /** Use Them */
        val useThem: String get() = Texts.get(651)
        /** Gaps Between Pages */
        val gapsBetweenPages: String get() = Texts.get(652)
        /** Shorten Empty Stretches */
        val shortenEmptyStretches: String get() = Texts.get(653)
        /** Taps on Strips */
        val tapsOnStrips: String get() = Texts.get(654)
        /** Tap Scrolls */
        val tapScrolls: String get() = Texts.get(655)
        /** Automatic Reading */
        val automaticReading: String get() = Texts.get(656)
        /** Turn Pages After */
        val turnPagesAfter: String get() = Texts.get(657)
        /** Scrolling Speed */
        val scrollingSpeed: String get() = Texts.get(658)
        /** Stop After */
        val stopAfter: String get() = Texts.get(659)
        /** Screen */
        val screen: String get() = Texts.get(660)
        /** Background */
        val background: String get() = Texts.get(661)
        /** Orientation */
        val orientation: String get() = Texts.get(662)
        /** Page Number */
        val pageNumber: String get() = Texts.get(663)
        /** Clock and Battery */
        val clockAndBattery: String get() = Texts.get(664)
        /** Keep Screen On */
        val keepScreenOn: String get() = Texts.get(665)
        /** Hide Controls When Moving */
        val hideControlsWhenMoving: String get() = Texts.get(666)
        /** Double Tap to Zoom */
        val doubleTapToZoom: String get() = Texts.get(667)
        /** Animate Taps */
        val animateTaps: String get() = Texts.get(668)
        /** Volume Keys */
        val volumeKeys: String get() = Texts.get(669)
        /** Colours */
        val colours: String get() = Texts.get(670)
        /** Dim */
        val dim: String get() = Texts.get(671)
        /** Warmth */
        val warmth: String get() = Texts.get(672)
        /** Contrast */
        val contrast: String get() = Texts.get(673)
        /** Black and White */
        val blackAndWhite: String get() = Texts.get(674)
        /** Invert */
        val invert: String get() = Texts.get(675)
        /** Quality */
        val quality: String get() = Texts.get(676)
        /** Very large pages are made smaller to save memory. Full resolution leaves them as they are. */
        val veryLargePagesAreMadeSmaller: String get() = Texts.get(677)
        /** Sharpen */
        val sharpen: String get() = Texts.get(678)
        /** Full Resolution */
        val fullResolution: String get() = Texts.get(679)
        /** Chapters */
        val chapters: String get() = Texts.get(680)
        /** Without breaks, chapters run into each other unless one is missing. */
        val withoutBreaksChaptersRunIntoEach: String get() = Texts.get(681)
        /** Load Ahead on Mobile Data */
        val loadAheadOnMobileData: String get() = Texts.get(682)
        /** Load Next Chapter Early */
        val loadNextChapterEarly: String get() = Texts.get(683)
        /** Always Show Chapter Breaks */
        val alwaysShowChapterBreaks: String get() = Texts.get(684)
        /** Skip Read Chapters */
        val skipReadChapters: String get() = Texts.get(685)
        /** Only for this series. What you don't change here stays as it is for all series. */
        val onlyForThisSeriesWhatYou: String get() = Texts.get(686)
        /** For all series, except where one has its own. Automatic goes by what the tracker says about a series. */
        val forAllSeriesExceptWhereOne: String get() = Texts.get(687)
        /** Reading Mode */
        val readingMode: String get() = Texts.get(688)
        /** Reader Buttons */
        val readerButtons: String get() = Texts.get(689)
        /** Hidden Pages */
        val hiddenPages: String get() = Texts.get(690)
        /** Reset Settings of This Series */
        val resetThisSeries: String get() = Texts.get(691)
        /** Reset Settings of All Series */
        val resetAllSeries: String get() = Texts.get(692)
        /** Reset settings of all series? */
        val resetAllSeries2: String get() = Texts.get(693)
        /** Those with settings of their own then use the ones on this page. */
        val thoseWithSettingsOfTheirOwn: String get() = Texts.get(694)
        /** Reset */
        val reset: String get() = Texts.get(695)
        /** Reset Reader Settings */
        val resetReaderSettings: String get() = Texts.get(696)
        /** Chapters download in the background, one after another. */
        val chaptersDownloadInTheBackgroundOne: String get() = Texts.get(697)
        /** Chapters download while the app is open. */
        val chaptersDownloadWhileTheAppIs: String get() = Texts.get(698)
        /** Use Mobile Data */
        val useMobileData: String get() = Texts.get(699)
        /** While Reading, Get the Next */
        val whileReadingGetTheNext: String get() = Texts.get(700)
        /** Off */
        val off: String get() = Texts.get(701)
        /** Once a Chapter Is Read */
        val onceAChapterIsRead: String get() = Texts.get(702)
        /** Always Keep Bookmarked Ones */
        val alwaysKeepBookmarkedOnes: String get() = Texts.get(703)
        /** For series that you're reading. The system decides when the app may look, which is usually a few times a day. */
        val forSeriesThatYoureReadingThe: String get() = Texts.get(704)
        /** New Chapters */
        val newChapters: String get() = Texts.get(705)
        /** Only When I'm Caught Up */
        val onlyWhenImCaughtUp: String get() = Texts.get(706)
        /** Name the Series */
        val nameTheSeries: String get() = Texts.get(707)
        /** Automatic Backups */
        val automaticBackups: String get() = Texts.get(708)
        /** Made when you open the app. They only help while the app is installed, unless copies also go to a folder. */
        val madeWhenYouOpenTheApp: String get() = Texts.get(709)
        /** Make a Backup */
        val makeABackup: String get() = Texts.get(710)
        /** Keep */
        val keep: String get() = Texts.get(711)
        /** Automatic */
        val automatic: String get() = Texts.get(712)
        /** Theme */
        val theme: String get() = Texts.get(713)
        /** Your Themes */
        val yourThemes: String get() = Texts.get(714)
        /** Pure Black in Dark Themes */
        val pureBlackInDarkThemes: String get() = Texts.get(715)
        /** Own Accent Colour */
        val ownAccentColour: String get() = Texts.get(716)
        /** Accent */
        val accent: String get() = Texts.get(717)
        /** Genres */
        val genres: String get() = Texts.get(718)
        /** Shapes */
        val shapes: String get() = Texts.get(719)
        /** How buttons, cards and headings are drawn. Automatic goes by the tracker. Single sections can have their own, see Pages. */
        val howButtonsCardsAndHeadingsAre: String get() = Texts.get(720)
        /** Style */
        val style: String get() = Texts.get(721)
        /** Corners */
        val corners: String get() = Texts.get(722)
        /** Covers */
        val covers: String get() = Texts.get(723)
        /** Columns are how many covers stand next to each other where a page shows a grid. */
        val columnsAreHowManyCoversStand: String get() = Texts.get(724)
        /** Columns */
        val columns: String get() = Texts.get(725)
        /** Columns Sideways */
        val columnsSideways: String get() = Texts.get(726)
        /** Titles in Grids */
        val titlesInGrids: String get() = Texts.get(727)
        /** Mark Series in Your Library */
        val markSeriesInYourLibrary: String get() = Texts.get(728)
        /** Tab Bar */
        val tabBar: String get() = Texts.get(729)
        /** Release Dates */
        val releaseDates: String get() = Texts.get(730)
        /** App Icon */
        val appIcon: String get() = Texts.get(731)
        /** The icon didn't change. Apps inside LiveContainer can't have another one. */
        val iconNotChanged: String get() = Texts.get(732)
        /** Right Away */
        val rightAway: String get() = Texts.get(733)
        /** Lock After */
        val lockAfter: String get() = Texts.get(734)
        /** Hide in the App Switcher */
        val hideInTheAppSwitcher: String get() = Texts.get(735)
        /** What you read then leaves no history, and your tracker isn't told. */
        val whatYouReadThenLeavesNo: String get() = Texts.get(736)
        /** Private Reading */
        val privateReading: String get() = Texts.get(737)
        /** Always for Mature Series */
        val alwaysForMatureSeries: String get() = Texts.get(738)
        /** Clear all history? */
        val clearAllHistory: String get() = Texts.get(739)
        /** Clear History */
        val clearHistory: String get() = Texts.get(740)
        /** Clear Reading History */
        val clearReadingHistory: String get() = Texts.get(741)
        /** Links that open outside go to your browser, where you may be signed in already. */
        val linksThatOpenOutsideGoTo: String get() = Texts.get(742)
        /** Open On */
        val openOn: String get() = Texts.get(743)
        /** Open On */
        val libraryOpensOn: String get() = Texts.get(744)
        /** Open Links Inside the App */
        val openLinksInsideTheApp: String get() = Texts.get(745)
        /** Vibrations */
        val vibrations: String get() = Texts.get(746)
        /** Content */
        val content: String get() = Texts.get(747)
        /** Includes series that trackers rate as erotic or pornographic, or that have a genre such as Adult or Smut. */
        val includesSeriesThatTrackersRateAs: String get() = Texts.get(748)
        /** Show Mature Content */
        val showMatureContent: String get() = Texts.get(749)
        /** Blur Mature Covers in Lists */
        val blurMatureCovers: String get() = Texts.get(750)
        /** All */
        val all: String get() = Texts.get(751)
        /** Library */
        val library: String get() = Texts.get(752)
        /** Categories */
        val categories: String get() = Texts.get(753)
        /** Unread Chapters on Covers */
        val unreadChaptersOnCovers: String get() = Texts.get(754)
        /** Progress on Covers */
        val progressOnCovers: String get() = Texts.get(755)
        /** Refresh When Opening the App */
        val refreshWhenOpeningTheApp: String get() = Texts.get(756)
        /** After Finishing a Chapter */
        val afterFinishingAChapter: String get() = Texts.get(757)
        /** Add Series You Read */
        val addSeriesYouRead: String get() = Texts.get(758)
        /** Newest First */
        val newestFirst: String get() = Texts.get(759)
        /** Oldest First */
        val oldestFirst: String get() = Texts.get(760)
        /** Order */
        val order: String get() = Texts.get(761)
        /** Mark Missing Chapters */
        val markMissingChapters: String get() = Texts.get(762)
        /** Chapter Titles */
        val chapterTitles: String get() = Texts.get(763)
        /** Show Groups */
        val showGroups: String get() = Texts.get(764)
        /** Preferred and Hidden Groups */
        val preferredAndHiddenGroups: String get() = Texts.get(765)
        /** Hidden with Hide This Series, in the menu of a cover. */
        val hiddenWithHideThisSeriesIn: String get() = Texts.get(766)
        /** Hidden Series */
        val hiddenSeries: String get() = Texts.get(767)
        /** Load {count} Pages Ahead */
        fun loadAhead(count: Number): String = Texts.get(768, count, "count" to Texts.number(count))
        /** Automatic ({name}) */
        fun automaticWith(name: Any): String = Texts.get(769, null, "name" to name.toString())
        /** {count} Chapters */
        fun chaptersCount(count: Number): String = Texts.get(770, count, "count" to Texts.number(count))
        /** {count} Minutes */
        fun minutes(count: Number): String = Texts.get(771, count, "count" to Texts.number(count))
        /** {count} Hours */
        fun hours(count: Number): String = Texts.get(772, count, "count" to Texts.number(count))
        /** Last {count} */
        fun lastCount(count: Number): String = Texts.get(773, count, "count" to Texts.number(count))
        /** Lock with {lock} */
        fun lockWith(lock: Any): String = Texts.get(774, null, "lock" to lock.toString())
        /** Also forgets which chapters you read and where you stopped. Your library on {tracker} stays as it is. */
        fun clearHistoryText(tracker: Any): String = Texts.get(775, null, "tracker" to tracker.toString())
        /** Saves your progress on {tracker}. Series that aren't in your library are only added when you turn that on. */
        fun savesProgress(tracker: Any): String = Texts.get(776, null, "tracker" to tracker.toString())
        /** Update {tracker} */
        fun updateTracker(tracker: Any): String = Texts.get(777, null, "tracker" to tracker.toString())
        /** {seconds} s */
        fun seconds(seconds: Any): String = Texts.get(778, null, "seconds" to seconds.toString())
        /** Language */
        val language: String get() = Texts.get(779)
        /** Automatic */
        val languageAutomatic: String get() = Texts.get(780)
        /** {setting}, only for this series */
        fun onlyThisSeries(setting: Any): String = Texts.get(781, null, "setting" to setting.toString())
        /** Clear {name} */
        fun clearKind(name: Any): String = Texts.get(782, null, "name" to name.toString())
        /** Turn on the lock */
        val turnOnTheLock: String get() = Texts.get(783)
        /** Turn off the lock */
        val turnOffTheLock: String get() = Texts.get(784)
        /** Use the Setting for All Series */
        val useTheSettingForAll: String get() = Texts.get(785)
        /** Search Settings */
        val searchSettings: String get() = Texts.get(786)
        /** Settings */
        val settings: String get() = Texts.get(787)
        /** Leaves no history and no progress */
        val leavesNoHistoryAndNo: String get() = Texts.get(788)
        /** Chapter Pages */
        val chapterPages: String get() = Texts.get(789)
        /** Lists and Series */
        val listsAndSeries: String get() = Texts.get(790)
        /** Kept so that things open faster. They load again when you need them, and nothing of yours is in here. */
        val keptSoThatThingsOpen: String get() = Texts.get(791)
        /** Keep Pages Up To */
        val keepPagesUpTo: String get() = Texts.get(792)
        /** Clear Website Data */
        val clearWebsiteData: String get() = Texts.get(793)
        /** Clear website data? */
        val clearWebsiteData2: String get() = Texts.get(794)
        /** Cookies and answered checks of reading sources. Sites may ask you to pass their check again. Your trackers stay signed in. */
        val cookiesAndAnsweredChecksOf: String get() = Texts.get(795)
        /** Storage */
        val storage: String get() = Texts.get(796)
        /** Looking… */
        val looking: String get() = Texts.get(797)
        /** Update Trackers */
        val updateTrackers: String get() = Texts.get(798)
        /** Licences */
        val licences: String get() = Texts.get(799)
        /** Log */
        val log: String get() = Texts.get(800)
        /** What the app did since you opened it. Useful when something goes wrong. */
        val whatTheAppDidSince: String get() = Texts.get(801)
        /** Reset All Settings */
        val resetAllSettings: String get() = Texts.get(802)
        /** Reset all settings? */
        val resetAllSettings2: String get() = Texts.get(803)
        /** Reset the settings */
        val resetTheSettings: String get() = Texts.get(804)
        /** Your library, categories, history, linked sources and trackers stay. */
        val yourLibraryCategoriesHistoryLinked: String get() = Texts.get(805)
        /** About */
        val about: String get() = Texts.get(806)
        /** Vendetta is built with these. Thank you. */
        val vendettaIsBuiltWithThese: String get() = Texts.get(807)
        /** Nothing logged */
        val nothingLogged: String get() = Texts.get(808)
    }
    object searchLayout {
        /** Row of Covers */
        val covers: String get() = Texts.get(809)
        /** Numbered Columns */
        val ranked: String get() = Texts.get(810)
        /** List */
        val list: String get() = Texts.get(811)
        /** Covers Without End */
        val grid: String get() = Texts.get(812)
    }
    object pageEditor {
        /** Series */
        val series: String get() = Texts.get(813)
        /** At least one section has to stay. */
        val atLeastOneSectionHasTo: String get() = Texts.get(814)
        /** This page has enough sections of your own. Delete one first. */
        val thisPageHasEnoughSectionsOf: String get() = Texts.get(815)
        /** My Section */
        val mySection: String get() = Texts.get(816)
        /** New Chapters from Your Library */
        val newChaptersFromYourLibrary: String get() = Texts.get(817)
        /** Reading History */
        val readingHistory: String get() = Texts.get(818)
        /** Your Library */
        val yourLibrary: String get() = Texts.get(819)
        /** Saved Searches */
        val savedSearches: String get() = Texts.get(820)
        /** The code describes no section */
        val theCodeHasNoSection: String get() = Texts.get(821)
        /** This section is gone. */
        val thisSectionIsGone: String get() = Texts.get(822)
        /** This JSON has a mistake: {reason} */
        fun jsonMistake(reason: Any): String = Texts.get(823, null, "reason" to reason.toString())
        /** One of the sections has a mistake: {reason} */
        fun sectionMistake(reason: Any): String = Texts.get(824, null, "reason" to reason.toString())
        /** More from {tracker} */
        fun moreFrom(tracker: Any): String = Texts.get(825, null, "tracker" to tracker.toString())
        /** It becomes what {tracker} made it. Sections that you added are deleted. */
        fun becomes(tracker: Any): String = Texts.get(826, null, "tracker" to tracker.toString())
        /** Edit {page} */
        fun editNamed(page: Any): String = Texts.get(827, null, "page" to page.toString())
        /** JavaScript, or JSON for fixed content. It reaches the tracker's websites, but never signed in as you. Only use what you understand or trust. */
        val codeExplained: String get() = Texts.get(828)
        /** Code */
        val code: String get() = Texts.get(829)
        /** Edit Section… */
        val editSection: String get() = Texts.get(830)
        /** Remove from Page */
        val removeFromPage: String get() = Texts.get(831)
        /** Edit Page… */
        val editPage: String get() = Texts.get(832)
        /** Style */
        val style: String get() = Texts.get(833)
        /** Same as the Page */
        val sameAsThePage: String get() = Texts.get(834)
        /** Pages */
        val pages: String get() = Texts.get(835)
        /** On the Page */
        val onThePage: String get() = Texts.get(836)
        /** What goes on without end always comes last. */
        val whatGoesOnWithoutEnd: String get() = Texts.get(837)
        /** Add a Section… */
        val addASection: String get() = Texts.get(838)
        /** A search, something from another page, or code of your own. */
        val aSearchSomethingFromAnother: String get() = Texts.get(839)
        /** Reset Page */
        val resetPage: String get() = Texts.get(840)
        /** Reset this page? */
        val resetThisPage: String get() = Texts.get(841)
        /** Edit Page */
        val editPage2: String get() = Texts.get(842)
        /** From a Search… */
        val fromASearch: String get() = Texts.get(843)
        /** From Code… */
        val fromCode: String get() = Texts.get(844)
        /** From Code */
        val fromCode2: String get() = Texts.get(845)
        /** Add as a New Section */
        val addAsANewSection: String get() = Texts.get(846)
        /** Back to the Original */
        val backToTheOriginal: String get() = Texts.get(847)
        /** Add a Section */
        val addASection2: String get() = Texts.get(848)
        /** Title */
        val title: String get() = Texts.get(849)
        /** Search For */
        val searchFor: String get() = Texts.get(850)
        /** Anything */
        val anything: String get() = Texts.get(851)
        /** Filters */
        val filters: String get() = Texts.get(852)
        /** None */
        val none: String get() = Texts.get(853)
        /** Show As */
        val showAs: String get() = Texts.get(854)
        /** It goes on for as long as you scroll, so it always comes last. */
        val itGoesOnForAs: String get() = Texts.get(855)
        /** From a Search */
        val fromASearch2: String get() = Texts.get(856)
        /** Start with an Example */
        val startWithAnExample: String get() = Texts.get(857)
    }
    object keepReady {
        /** Off */
        val off: String get() = Texts.get(858)
        /** Next 3 */
        val next3: String get() = Texts.get(859)
        /** Next 5 */
        val next5: String get() = Texts.get(860)
        /** Next 10 */
        val next10: String get() = Texts.get(861)
        /** All Unread */
        val all: String get() = Texts.get(862)
    }
    object statisticsPeriod {
        /** Week */
        val week: String get() = Texts.get(863)
        /** Month */
        val month: String get() = Texts.get(864)
        /** Year */
        val year: String get() = Texts.get(865)
        /** All */
        val all: String get() = Texts.get(866)
    }
    object style {
        /** See all */
        val seeAll: String get() = Texts.get(867)
        /** Round */
        val round: String get() = Texts.get(868)
        /** Square */
        val square: String get() = Texts.get(869)
        /** Poster */
        val poster: String get() = Texts.get(870)
        /** Soft */
        val soft: String get() = Texts.get(871)
        /** Banner */
        val banner: String get() = Texts.get(872)
        /** Index */
        val index: String get() = Texts.get(873)
        /** Outline */
        val outline: String get() = Texts.get(874)
    }
    object tabBar {
        /** Home */
        val home: String get() = Texts.get(875)
        /** Browse */
        val browse: String get() = Texts.get(876)
        /** Releases */
        val releases: String get() = Texts.get(877)
        /** Updates */
        val updates: String get() = Texts.get(878)
        /** Forum */
        val forum: String get() = Texts.get(879)
        /** Library */
        val library: String get() = Texts.get(880)
        /** History */
        val history: String get() = Texts.get(881)
        /** Downloads */
        val downloads: String get() = Texts.get(882)
        /** Search */
        val search: String get() = Texts.get(883)
        /** At least one tab has to stay. */
        val atLeastOneTabHasTo: String get() = Texts.get(884)
        /** There is only room for {count} tabs. */
        fun noRoom(count: Number): String = Texts.get(885, count, "count" to Texts.number(count))
        /** There is room for {count} tabs. Remove one to add another. */
        fun room(count: Number): String = Texts.get(886, count, "count" to Texts.number(count))
        /** In the Bar */
        val inTheBar: String get() = Texts.get(887)
        /** Reset Tab Bar */
        val resetTabBar: String get() = Texts.get(888)
        /** Tab Bar */
        val tabBar: String get() = Texts.get(889)
    }
    object theme {
        /** Background */
        val background: String get() = Texts.get(890)
        /** Cards */
        val cards: String get() = Texts.get(891)
        /** Controls */
        val controls: String get() = Texts.get(892)
        /** Lines */
        val lines: String get() = Texts.get(893)
        /** Text */
        val text: String get() = Texts.get(894)
        /** Quiet Text */
        val quietText: String get() = Texts.get(895)
        /** Accent */
        val accent: String get() = Texts.get(896)
        /** Text on Accent */
        val textOnAccent: String get() = Texts.get(897)
        /** Links */
        val links: String get() = Texts.get(898)
        /** Stars */
        val stars: String get() = Texts.get(899)
        /** Top of Pages */
        val topOfPages: String get() = Texts.get(900)
        /** Text at the Top */
        val textAtTheTop: String get() = Texts.get(901)
        /** That isn't a Vendetta theme. */
        val thatIsntAVendettaTheme: String get() = Texts.get(902)
        /** My Theme */
        val myTheme: String get() = Texts.get(903)
        /** In Use */
        val inUse: String get() = Texts.get(904)
        /** New Theme */
        val newTheme: String get() = Texts.get(905)
        /** Paste a Theme */
        val pasteATheme: String get() = Texts.get(906)
        /** They can be chosen for every tracker, under Theme. Sharing one sends its colours as text, which others can paste here. */
        val theyCanBeChosenFor: String get() = Texts.get(907)
        /** Your Themes */
        val yourThemes: String get() = Texts.get(908)
        /** Name */
        val name: String get() = Texts.get(909)
        /** Dark */
        val dark: String get() = Texts.get(910)
        /** Says whether bars, menus and the keyboard are light or dark. */
        val saysWhetherBarsMenusAnd: String get() = Texts.get(911)
        /** Colours */
        val colours: String get() = Texts.get(912)
        /** Share Theme */
        val shareTheme: String get() = Texts.get(913)
        /** Edit Theme */
        val editTheme: String get() = Texts.get(914)
        /** Text may be hard to read. */
        val textMayBeHardTo: String get() = Texts.get(915)
        /** Text on buttons may be hard to read. */
        val textOnButtonsMayBe: String get() = Texts.get(916)
        /** Templates */
        val templates: String get() = Texts.get(917)
        /** Delete {name}? */
        fun deleteTheme(name: Any): String = Texts.get(918, null, "name" to name.toString())
        /** Trackers that use it go back to their own theme. */
        val trackersGoBack: String get() = Texts.get(919)
    }
    object errors {
        /** The server answered with status {status} */
        fun serverStatus(status: Any): String = Texts.get(920, null, "status" to status.toString())
        /** Too many requests. Try again in {count} seconds */
        fun tooManyRequests(count: Number): String = Texts.get(921, count, "count" to Texts.number(count))
        /** The site wants to check that you are human */
        val siteCheck: String get() = Texts.get(922)
        /** Sign in first */
        val signInFirst: String get() = Texts.get(923)
        /** Permission is missing: {names} */
        fun missingPermission(names: Any): String = Texts.get(924, null, "names" to names.toString())
        /** Cancelled */
        val cancelled: String get() = Texts.get(925)
        /** Needs Vendetta {version} or newer */
        fun needsVersion(version: Any): String = Texts.get(926, null, "version" to version.toString())
        /** A newer version of Vendetta was used here before. Update the app to go on */
        val thisDataIsFromANewerVersion: String get() = Texts.get(927)
    }
    object counts {
        /** {count} series */
        fun series(count: Number): String = Texts.get(928, count, "count" to Texts.number(count))
        /** {count} chapters */
        fun chapters(count: Number): String = Texts.get(929, count, "count" to Texts.number(count))
        /** {count} read chapters */
        fun readChapters(count: Number): String = Texts.get(930, count, "count" to Texts.number(count))
        /** {count} linked sources */
        fun linkedSources(count: Number): String = Texts.get(931, count, "count" to Texts.number(count))
        /** {count} categories */
        fun categories(count: Number): String = Texts.get(932, count, "count" to Texts.number(count))
        /** {count} bookmarks */
        fun bookmarks(count: Number): String = Texts.get(933, count, "count" to Texts.number(count))
        /** {count} trackers */
        fun trackers(count: Number): String = Texts.get(934, count, "count" to Texts.number(count))
        /** {count} ratings */
        fun ratings(count: Number): String = Texts.get(935, count, "count" to Texts.number(count))
        /** {count} Selected */
        fun selectedSeries(count: Number): String = Texts.get(936, count, "count" to Texts.number(count))
        /** {count} Selected */
        fun selectedChapters(count: Number): String = Texts.get(937, count, "count" to Texts.number(count))
        /** {count} chapters missing */
        fun missingChapters(count: Number): String = Texts.get(938, count, "count" to Texts.number(count))
        /** Show {count} more */
        fun more(count: Number): String = Texts.get(939, count, "count" to Texts.number(count))
        /** {number} of {total} */
        fun of(number: Any, total: Any): String = Texts.get(940, null, "number" to number.toString(), "total" to total.toString())
    }
    object failures {
        /** The server answered with status {status}. */
        fun serverStatus(status: Any): String = Texts.get(941, null, "status" to status.toString())
        /** Try again in {count} seconds. */
        fun tryAgainIn(count: Number): String = Texts.get(942, count, "count" to Texts.number(count))
        /** Sign in again and turn on {names} on the permission screen. */
        fun permissions(names: Any): String = Texts.get(943, null, "names" to names.toString())
        /** This needs version {version} or newer. */
        fun needsVersion(version: Any): String = Texts.get(944, null, "version" to version.toString())
        /** The Keychain refused to save the login ({status}). */
        fun keychain(status: Any): String = Texts.get(945, null, "status" to status.toString())
        /** Bad URL {address} */
        fun badUrl(address: Any): String = Texts.get(946, null, "address" to address.toString())
        /** You're offline */
        val youreOffline: String get() = Texts.get(947)
        /** Couldn't connect */
        val couldntConnect: String get() = Texts.get(948)
        /** The site is having trouble */
        val theSiteIsHavingTrouble: String get() = Texts.get(949)
        /** Not found */
        val notFound: String get() = Texts.get(950)
        /** Something went wrong */
        val somethingWentWrong: String get() = Texts.get(951)
        /** Too many requests */
        val tooManyRequests: String get() = Texts.get(952)
        /** The site wants to check on you */
        val theSiteWantsToCheck: String get() = Texts.get(953)
        /** Sign in again */
        val signInAgain: String get() = Texts.get(954)
        /** A permission is off */
        val aPermissionIsOff: String get() = Texts.get(955)
        /** Cancelled */
        val cancelled: String get() = Texts.get(956)
        /** Vendetta needs an update */
        val vendettaNeedsAnUpdate: String get() = Texts.get(957)
        /** Check your connection and try again. */
        val checkYourConnectionAndTry: String get() = Texts.get(958)
        /** Open the check and answer it, and this loads again. */
        val openTheCheckAndAnswer: String get() = Texts.get(959)
        /** The login has ended. Your changes are kept on this device until you sign in. */
        val theLoginHasEndedYour: String get() = Texts.get(960)
        /** The address isn't valid */
        val theAddressIsntValid: String get() = Texts.get(961)
    }
    object common {
        /** “{name}” */
        fun quoted(name: Any): String = Texts.get(962, null, "name" to name.toString())
        /** Needs Vendetta {version} */
        fun needsVendetta(version: Any): String = Texts.get(963, null, "version" to version.toString())
        /** From {name} */
        fun fromPlace(name: Any): String = Texts.get(964, null, "name" to name.toString())
        /** Add {name} */
        fun addNamed(name: Any): String = Texts.get(965, null, "name" to name.toString())
        /** Remove {name} */
        fun removeNamed(name: Any): String = Texts.get(966, null, "name" to name.toString())
        /** Remove {name}? */
        fun removeQuestion(name: Any): String = Texts.get(967, null, "name" to name.toString())
        /** Off */
        val off: String get() = Texts.get(968)
        /** On */
        val on: String get() = Texts.get(969)
        /** Delete */
        val delete: String get() = Texts.get(970)
        /** Hide */
        val hide: String get() = Texts.get(971)
        /** Done */
        val done: String get() = Texts.get(972)
        /** Close */
        val close: String get() = Texts.get(973)
        /** Remove */
        val remove: String get() = Texts.get(974)
        /** More */
        val more: String get() = Texts.get(975)
        /** Add */
        val add: String get() = Texts.get(976)
        /** Try Again */
        val tryAgain: String get() = Texts.get(977)
        /** Cancel */
        val cancel: String get() = Texts.get(978)
        /** Save */
        val save: String get() = Texts.get(979)
        /** Reset */
        val reset: String get() = Texts.get(980)
        /** Clear */
        val clear: String get() = Texts.get(981)
        /** Options */
        val options: String get() = Texts.get(982)
        /** Open Check */
        val openCheck: String get() = Texts.get(983)
        /** Copy */
        val copy: String get() = Texts.get(984)
        /** OK */
        val ok: String get() = Texts.get(985)
    }
    object lists {
        /** Rank {rank} */
        fun rank(rank: Any): String = Texts.get(986, null, "rank" to rank.toString())
        /** Score {score} */
        fun score(score: Any): String = Texts.get(987, null, "score" to score.toString())
        /** Up {number} */
        fun upBy(number: Any): String = Texts.get(988, null, "number" to number.toString())
        /** Down {number} */
        fun downBy(number: Any): String = Texts.get(989, null, "number" to number.toString())
        /** Add to Library */
        val addToLibrary: String get() = Texts.get(990)
        /** Hide This Series */
        val hideThisSeries: String get() = Texts.get(991)
        /** Continue Reading */
        val continueReading: String get() = Texts.get(992)
        /** Columns */
        val columns: String get() = Texts.get(993)
        /** Automatic */
        val automatic: String get() = Texts.get(994)
        /** Layout */
        val layout: String get() = Texts.get(995)
        /** List */
        val list: String get() = Texts.get(996)
        /** Covers */
        val covers: String get() = Texts.get(997)
        /** Today */
        val today: String get() = Texts.get(998)
        /** Yesterday */
        val yesterday: String get() = Texts.get(999)
        /** Unchanged */
        val unchanged: String get() = Texts.get(1000)
    }
    object genres {
        /** Hidden */
        val isHidden: String get() = Texts.get(1001)
        /** Colour of {genre} */
        fun colourOf(genre: Any): String = Texts.get(1002, null, "genre" to genre.toString())
        /** Show Series with {genre} */
        fun showSeries(genre: Any): String = Texts.get(1003, null, "genre" to genre.toString())
        /** Hide Series with {genre} */
        fun hideSeries(genre: Any): String = Texts.get(1004, null, "genre" to genre.toString())
        /** Red */
        val red: String get() = Texts.get(1005)
        /** Orange */
        val orange: String get() = Texts.get(1006)
        /** Amber */
        val amber: String get() = Texts.get(1007)
        /** Yellow */
        val yellow: String get() = Texts.get(1008)
        /** Lime */
        val lime: String get() = Texts.get(1009)
        /** Green */
        val green: String get() = Texts.get(1010)
        /** Teal */
        val teal: String get() = Texts.get(1011)
        /** Cyan */
        val cyan: String get() = Texts.get(1012)
        /** Blue */
        val blue: String get() = Texts.get(1013)
        /** Indigo */
        val indigo: String get() = Texts.get(1014)
        /** Purple */
        val purple: String get() = Texts.get(1015)
        /** Pink */
        val pink: String get() = Texts.get(1016)
        /** Brown */
        val brown: String get() = Texts.get(1017)
        /** Gray */
        val gray: String get() = Texts.get(1018)
        /** None */
        val none: String get() = Texts.get(1019)
        /** Colours on Covers */
        val coloursOnCovers: String get() = Texts.get(1020)
        /** A genre with a colour shows as a small square on covers. Series with a hidden genre don't show in lists and search, unless they are in your library or you filter by that genre. You can also hold a genre on a series' page. */
        val aGenreWithAColour: String get() = Texts.get(1021)
        /** Hidden */
        val hidden: String get() = Texts.get(1022)
        /** With a Colour */
        val withAColour: String get() = Texts.get(1023)
        /** Genres */
        val genres: String get() = Texts.get(1024)
        /** Others */
        val others: String get() = Texts.get(1025)
        /** Remove All Colours */
        val removeAllColours: String get() = Texts.get(1026)
        /** Search genres */
        val searchGenres: String get() = Texts.get(1027)
        /** No colour */
        val noColour: String get() = Texts.get(1028)
    }
    object history {
        /** Clear “{period}”? */
        fun clearPeriod(period: Any): String = Texts.get(1029, null, "period" to period.toString())
        /** {chapter}, page {page} */
        fun atPage(chapter: Any, page: Any): String = Texts.get(1030, null, "chapter" to chapter.toString(), "page" to page.toString())
        /** {chapter}, page {page} of {pages} */
        fun atPageOf(chapter: Any, page: Any, pages: Any): String = Texts.get(1031, null, "chapter" to chapter.toString(), "page" to page.toString(), "pages" to pages.toString())
        /** History */
        val history: String get() = Texts.get(1032)
        /** Bookmarks */
        val bookmarks: String get() = Texts.get(1033)
        /** Remove Bookmark */
        val removeBookmark: String get() = Texts.get(1034)
        /** No bookmarks */
        val noBookmarks: String get() = Texts.get(1035)
        /** Hold a chapter in a series' list to bookmark it. */
        val holdAChapterInA: String get() = Texts.get(1036)
        /** Statistics */
        val statistics: String get() = Texts.get(1037)
        /** Nothing read yet */
        val nothingReadYet: String get() = Texts.get(1038)
        /** Chapters you read here are listed by day. */
        val chaptersYouReadHereAre: String get() = Texts.get(1039)
        /** One Row per Series */
        val oneRowPerSeries: String get() = Texts.get(1040)
        /** Clear all history? */
        val clearAllHistory: String get() = Texts.get(1041)
        /** Clear History */
        val clearHistory: String get() = Texts.get(1042)
        /** Forget */
        val forget: String get() = Texts.get(1043)
        /** Forget This Chapter */
        val forgetThisChapter: String get() = Texts.get(1044)
        /** Forget the Whole Series */
        val forgetTheWholeSeries: String get() = Texts.get(1045)
    }
    object categories {
        /** Categories of {count} Series */
        fun ofSeries(count: Number): String = Texts.get(1046, count, "count" to Texts.number(count))
        /** Remove {count} series from your library? */
        fun removeQuestion(count: Number): String = Texts.get(1047, count, "count" to Texts.number(count))
        /** Not in it */
        val notInIt: String get() = Texts.get(1048)
        /** In it */
        val inIt: String get() = Texts.get(1049)
        /** Some are in it */
        val someAreInIt: String get() = Texts.get(1050)
        /** New Category… */
        val newCategory: String get() = Texts.get(1051)
        /** Categories */
        val categories: String get() = Texts.get(1052)
        /** New Category */
        val newCategory2: String get() = Texts.get(1053)
        /** Categories stay on this device. A series can be in several, and removing one leaves its series alone. */
        val categoriesStayOnThisDevice: String get() = Texts.get(1054)
        /** Rename Category */
        val renameCategory: String get() = Texts.get(1055)
        /** Show Again */
        val showAgain: String get() = Texts.get(1056)
        /** They don't come up in lists and in search. */
        val theyDontComeUpIn: String get() = Texts.get(1057)
        /** No hidden series */
        val noHiddenSeries: String get() = Texts.get(1058)
        /** Hidden Series */
        val hiddenSeries: String get() = Texts.get(1059)
        /** Show Its Series */
        val showSeries: String get() = Texts.get(1060)
        /** Everywhere */
        val ruleShown: String get() = Texts.get(1061)
        /** Only Here */
        val ruleHidden: String get() = Texts.get(1062)
        /** Only Here, Locked */
        val ruleLocked: String get() = Texts.get(1063)
        /** Series that show only here stay out of the rest of the library and the home page. Locked ones ask for your face, fingerprint or passcode first, and also stay out of the history and the names in notifications. */
        val rulesText: String get() = Texts.get(1064)
        /** Name */
        val name: String get() = Texts.get(1065)
        /** Status */
        val status: String get() = Texts.get(1066)
        /** No Score */
        val noScore: String get() = Texts.get(1067)
        /** Score */
        val score: String get() = Texts.get(1068)
        /** This also deletes your progress, scores, notes and list entries for them on the tracker. */
        val thisAlsoDeletesYourProgress: String get() = Texts.get(1069)
    }
    object linking {
        /** Your server didn't answer. {reason} */
        fun noAnswer(reason: Any): String = Texts.get(1070, null, "reason" to reason.toString())
        /** Reads with {names} */
        fun readsWith(names: Any): String = Texts.get(1071, null, "names" to names.toString())
        /** Link Source */
        val linkSource: String get() = Texts.get(1072)
        /** Pick the same series. Its chapters open here then. */
        val pickTheSameSeriesIts: String get() = Texts.get(1073)
        /** No sources */
        val noSources: String get() = Texts.get(1074)
        /** Get some to read here. */
        val getSomeToReadHere: String get() = Texts.get(1075)
        /** Get Sources */
        val getSources: String get() = Texts.get(1076)
        /** Reading Sources */
        val readingSources: String get() = Texts.get(1077)
        /** Nothing found */
        val nothingFound: String get() = Texts.get(1078)
        /** Read with */
        val readWith: String get() = Texts.get(1079)
        /** Link Another Source */
        val linkAnotherSource: String get() = Texts.get(1080)
        /** Unlink */
        val unlink: String get() = Texts.get(1081)
    }
    object matching {
        /** {count} stay out. */
        fun stayOut(count: Number): String = Texts.get(1082, count, "count" to Texts.number(count))
        /** Looked up {number} of {total} on {name} */
        fun progress(name: Any, number: Any, total: Any): String = Texts.get(1083, null, "name" to name.toString(), "number" to number.toString(), "total" to total.toString())
        /** In {name} */
        fun inPlace(name: Any): String = Texts.get(1084, null, "name" to name.toString())
        /** On {name} */
        fun onPlace(name: Any): String = Texts.get(1085, null, "name" to name.toString())
        /** Search {name} */
        fun search(name: Any): String = Texts.get(1086, null, "name" to name.toString())
        /** Check These */
        val checkThese: String get() = Texts.get(1087)
        /** Not Found */
        val notFound: String get() = Texts.get(1088)
        /** Found */
        val found: String get() = Texts.get(1089)
        /** Leave This One Out */
        val leaveThisOneOut: String get() = Texts.get(1090)
        /** Nothing found. Search for another title. */
        val nothingFoundSearchForAnother: String get() = Texts.get(1091)
        /** Chosen */
        val chosen: String get() = Texts.get(1092)
        /** Which One Is It? */
        val whichOneIsIt: String get() = Texts.get(1093)
    }
    object moving {
        /** {source} isn't installed. */
        fun notInstalled(source: Any): String = Texts.get(1094, null, "source" to source.toString())
        /** Look for {count} Series */
        fun lookFor(count: Number): String = Texts.get(1095, count, "count" to Texts.number(count))
        /** Move to {source} */
        fun toSource(source: Any): String = Texts.get(1096, null, "source" to source.toString())
        /** Move {count} series? */
        fun question(count: Number): String = Texts.get(1097, count, "count" to Texts.number(count))
        /** Read up to chapter {number} */
        fun readUpTo(number: Any): String = Texts.get(1098, null, "number" to number.toString())
        /** Has up to chapter {number} */
        fun hasUpTo(number: Any): String = Texts.get(1099, null, "number" to number.toString())
        /** {old} stays linked for chapters that {new} lacks. */
        fun staysLinked(new: Any, old: Any): String = Texts.get(1100, null, "new" to new.toString(), "old" to old.toString())
        /** {old} is unlinked from them. */
        fun isUnlinked(old: Any): String = Texts.get(1101, null, "old" to old.toString())
        /** Move */
        val move: String get() = Texts.get(1102)
        /** From */
        val from: String get() = Texts.get(1103)
        /** Choose */
        val choose: String get() = Texts.get(1104)
        /** To */
        val to: String get() = Texts.get(1105)
        /** Keep the Old Source Too */
        val keepTheOldSourceToo: String get() = Texts.get(1106)
        /** The new one is used first. The old one fills in chapters that it lacks. */
        val theNewOneIsUsed: String get() = Texts.get(1107)
        /** Look for Series */
        val lookForSeries: String get() = Texts.get(1108)
        /** Move Series */
        val moveSeries: String get() = Texts.get(1109)
        /** Not started */
        val notStarted: String get() = Texts.get(1110)
    }
    object trackers {
        /** Trackers */
        val trackers: String get() = Texts.get(1111)
        /** Your status, chapter and score on {tracker} are kept the same on these, and the other way round. Whichever is further ahead now stays. */
        fun keptTheSame(tracker: Any): String = Texts.get(1112, null, "tracker" to tracker.toString())
        /** Use {tracker} */
        fun use(tracker: Any): String = Texts.get(1113, null, "tracker" to tracker.toString())
        /** Browsing, library and search then come from {tracker}. */
        fun comeFrom(tracker: Any): String = Texts.get(1114, null, "tracker" to tracker.toString())
        /** This also signs you out. Your library stays on {tracker}. */
        fun signsOutToo(tracker: Any): String = Texts.get(1115, null, "tracker" to tracker.toString())
        /** {repository} is now signed by someone else, or not at all. Continue only if its publisher announced this. */
        fun newSigner(repository: Any): String = Texts.get(1116, null, "repository" to repository.toString())
        /** + Add a Tracker */
        val addATrackerPlus: String get() = Texts.get(1117)
        /** Other Trackers */
        val otherTrackers: String get() = Texts.get(1118)
        /** Not tracked together */
        val notTrackedTogether: String get() = Texts.get(1119)
        /** Stop Tracking Together */
        val stopTrackingTogether: String get() = Texts.get(1120)
        /** Tracker */
        val tracker: String get() = Texts.get(1121)
        /** Add a Tracker */
        val addATracker: String get() = Texts.get(1122)
        /** Settings */
        val settings: String get() = Texts.get(1123)
        /** Source updates available */
        val sourceUpdatesAvailable: String get() = Texts.get(1124)
        /** Private Reading is on */
        val privateReadingIsOn: String get() = Texts.get(1125)
        /** Not signed in */
        val notSignedIn: String get() = Texts.get(1126)
        /** In Use */
        val inUse: String get() = Texts.get(1127)
        /** Version */
        val version: String get() = Texts.get(1128)
        /** You can add it again later. */
        val youCanAddItAgain: String get() = Texts.get(1129)
        /** Repositories */
        val repositories: String get() = Texts.get(1130)
        /** Add Repository… */
        val addRepository: String get() = Texts.get(1131)
        /** Trackers from a repository can see what you do in them. Only add repositories you trust. Removing one keeps its trackers, but they stop updating. */
        val trackersFromARepositoryCan: String get() = Texts.get(1132)
        /** Add Repository */
        val addRepository2: String get() = Texts.get(1133)
        /** Enter the repository's web address. */
        val enterTheRepositorysWebAddress: String get() = Texts.get(1134)
        /** Trust the new key? */
        val trustTheNewKey: String get() = Texts.get(1135)
        /** Trust New Key */
        val trustNewKey: String get() = Texts.get(1136)
        /** Signing key changed */
        val signingKeyChanged: String get() = Texts.get(1137)
        /** Signed */
        val signed: String get() = Texts.get(1138)
        /** Not signed */
        val notSigned: String get() = Texts.get(1139)
        /** Link to a Tracker */
        val linkToATracker: String get() = Texts.get(1140)
        /** Link to {name} */
        fun linkTo(name: Any): String = Texts.get(1141, null, "name" to name.toString())
        /** Link */
        val link: String get() = Texts.get(1142)
        /** Link {count} series? */
        fun linkQuestion(count: Number): String = Texts.get(1143, count, "count" to Texts.number(count))
        /** It can then be read there with the same sources. Where you're signed in, your status, chapter and score stay the same in both places. */
        val linkedTakesItAlong: String get() = Texts.get(1144)
    }
    object reader {
        /** {source} has no pages for this chapter. */
        fun noPages(source: Any): String = Texts.get(1145, null, "source" to source.toString())
        /** {source} has no chapters of this series. */
        fun noChapters(source: Any): String = Texts.get(1146, null, "source" to source.toString())
        /** The source has no chapters of this series. */
        val theSourceHasNoChapters: String get() = Texts.get(1147)
        /** Page {number} */
        fun page(number: Any): String = Texts.get(1148, null, "number" to number.toString())
        /** Load Page {number} Again */
        fun loadPageAgain(number: Any): String = Texts.get(1149, null, "number" to number.toString())
        /** Back to Page {number} */
        fun backToPage(number: Any): String = Texts.get(1150, null, "number" to number.toString())
        /** Back to {chapter} */
        fun backTo(chapter: Any): String = Texts.get(1151, null, "chapter" to chapter.toString())
        /** {count} chapters missing here */
        fun missingHere(count: Number): String = Texts.get(1152, count, "count" to Texts.number(count))
        /** Find It on {source} */
        fun findOn(source: Any): String = Texts.get(1153, null, "source" to source.toString())
        /** Find It on the Source */
        val findOnSource: String get() = Texts.get(1154)
        /** {source} has nothing that is clearly {chapter}. */
        fun nothingClear(chapter: Any, source: Any): String = Texts.get(1155, null, "chapter" to chapter.toString(), "source" to source.toString())
        /** The source has nothing that is clearly {chapter}. */
        fun nothingClearOnSource(chapter: Any): String = Texts.get(1156, null, "chapter" to chapter.toString())
        /** These are the chapters on {source}. Your choice is remembered. */
        fun chaptersOn(source: Any): String = Texts.get(1157, null, "source" to source.toString())
        /** These are the chapters on the source. Your choice is remembered. */
        val chaptersOnSource: String get() = Texts.get(1158)
        /** Which One Is {chapter}? */
        fun whichOneIs(chapter: Any): String = Texts.get(1159, null, "chapter" to chapter.toString())
        /** Read */
        val isRead: String get() = Texts.get(1160)
        /** Hidden page */
        val hiddenPage: String get() = Texts.get(1161)
        /** Show Again */
        val showAgain: String get() = Texts.get(1162)
        /** Pages that look like one of these are left out of every chapter. */
        val pagesThatLookLikeOne: String get() = Texts.get(1163)
        /** No hidden pages */
        val noHiddenPages: String get() = Texts.get(1164)
        /** Hidden Pages */
        val hiddenPages: String get() = Texts.get(1165)
        /** Looking for text… */
        val lookingForText: String get() = Texts.get(1166)
        /** No text was found on this page */
        val noTextWasFoundOn: String get() = Texts.get(1167)
        /** Select Text */
        val selectText: String get() = Texts.get(1168)
        /** Close pages */
        val closePages: String get() = Texts.get(1169)
        /** Right */
        val right: String get() = Texts.get(1170)
        /** Left */
        val left: String get() = Texts.get(1171)
        /** Down */
        val down: String get() = Texts.get(1172)
        /** Up */
        val up: String get() = Texts.get(1173)
        /** Next Page */
        val on: String get() = Texts.get(1174)
        /** Shows all chapters */
        val showsAllChapters: String get() = Texts.get(1175)
        /** Shift Pairs by One */
        val shiftPairsByOne: String get() = Texts.get(1176)
        /** Wrong Chapter? */
        val wrongChapter: String get() = Texts.get(1177)
        /** Open Website */
        val openWebsite: String get() = Texts.get(1178)
        /** Private Reading */
        val privateReading: String get() = Texts.get(1179)
        /** Previous chapter */
        val previousChapter: String get() = Texts.get(1180)
        /** Page */
        val page2: String get() = Texts.get(1181)
        /** Next chapter */
        val nextChapter: String get() = Texts.get(1182)
        /** Slower */
        val slower: String get() = Texts.get(1183)
        /** Faster */
        val faster: String get() = Texts.get(1184)
        /** Go On */
        val goOn: String get() = Texts.get(1185)
        /** Pause */
        val pause: String get() = Texts.get(1186)
        /** Stop */
        val stop: String get() = Texts.get(1187)
        /** Previous */
        val previous: String get() = Texts.get(1188)
        /** Finished */
        val finished: String get() = Texts.get(1189)
        /** Comments */
        val comments: String get() = Texts.get(1190)
        /** Next */
        val next: String get() = Texts.get(1191)
        /** That was the newest chapter. */
        val thatWasTheNewestChapter: String get() = Texts.get(1192)
        /** Back to Series */
        val backToSeries: String get() = Texts.get(1193)
        /** Score */
        val score: String get() = Texts.get(1194)
        /** No score */
        val noScore: String get() = Texts.get(1195)
        /** Status */
        val status: String get() = Texts.get(1196)
        /** Try Another Source */
        val tryAnotherSource: String get() = Texts.get(1197)
        /** Which chapter is it? */
        val whichChapterIsIt: String get() = Texts.get(1198)
        /** Choose Chapter */
        val chooseChapter: String get() = Texts.get(1199)
        /** Open now */
        val openNow: String get() = Texts.get(1200)
        /** Chapters */
        val chapters: String get() = Texts.get(1201)
        /** Pages */
        val pages: String get() = Texts.get(1202)
        /** Share or Save… */
        val shareOrSave: String get() = Texts.get(1203)
        /** Select Text… */
        val selectText2: String get() = Texts.get(1204)
        /** Use as Cover */
        val useAsCover: String get() = Texts.get(1205)
        /** Hide Everywhere… */
        val hideEverywhere: String get() = Texts.get(1206)
        /** Load Again */
        val loadAgain: String get() = Texts.get(1207)
        /** Hide this page everywhere? */
        val hideThisPageEverywhere: String get() = Texts.get(1208)
        /** Pages that look like it are left out of every chapter, such as the same advertisement each time. You find them again in Settings, under Reader. */
        val pagesThatLookLikeIt: String get() = Texts.get(1209)
        /** This page can't be hidden */
        val thisPageCantBeHidden: String get() = Texts.get(1210)
        /** There is too little on it to tell it from other pages. */
        val thereIsTooLittleOn: String get() = Texts.get(1211)
        /** Reader */
        val reader: String get() = Texts.get(1212)
        /** Settings for */
        val settingsFor: String get() = Texts.get(1213)
        /** All Series */
        val allSeries: String get() = Texts.get(1214)
        /** This Series */
        val thisSeries: String get() = Texts.get(1215)
    }
    object statistics {
        /** No chapter finished */
        val noChapter: String get() = Texts.get(1216)
        /** {number} h */
        fun hoursShort(number: Any): String = Texts.get(1217, null, "number" to number.toString())
        /** {number} min */
        fun minutesShort(number: Any): String = Texts.get(1218, null, "number" to number.toString())
        /** Period */
        val period: String get() = Texts.get(1219)
        /** Series */
        val series: String get() = Texts.get(1220)
        /** Days with reading */
        val daysWithReading: String get() = Texts.get(1221)
        /** Days in a row */
        val daysInARow: String get() = Texts.get(1222)
        /** Most Read */
        val mostRead: String get() = Texts.get(1223)
        /** Statistics */
        val statistics: String get() = Texts.get(1224)
    }
    object search {
        /** Search {tracker} */
        fun onTracker(tracker: Any): String = Texts.get(1225, null, "tracker" to tracker.toString())
        /** Search */
        val search: String get() = Texts.get(1226)
        /** Recent */
        val recent: String get() = Texts.get(1227)
        /** Browse */
        val browse: String get() = Texts.get(1228)
        /** No results */
        val noResults: String get() = Texts.get(1229)
        /** Check the spelling or try another title. */
        val checkTheSpellingOrTry: String get() = Texts.get(1230)
        /** Try removing some filters. */
        val tryRemovingSomeFilters: String get() = Texts.get(1231)
        /** Hide Series in Your Library */
        val hideSeriesInYourLibrary: String get() = Texts.get(1232)
    }
    object seriesPage {
        /** About */
        val about: String get() = Texts.get(1233)
        /** Chapters */
        val chapters: String get() = Texts.get(1234)
        /** Comments */
        val comments: String get() = Texts.get(1235)
        /** Reviews */
        val reviews: String get() = Texts.get(1236)
        /** Links */
        val links: String get() = Texts.get(1237)
        /** Authors */
        val authors: String get() = Texts.get(1238)
        /** Information */
        val information: String get() = Texts.get(1239)
        /** Preview Pages */
        val samples: String get() = Texts.get(1240)
        /** Tags */
        val tags: String get() = Texts.get(1241)
        /** Share */
        val share: String get() = Texts.get(1242)
        /** Releases */
        val releases: String get() = Texts.get(1243)
        /** Covers */
        val covers: String get() = Texts.get(1244)
        /** Genres */
        val genres: String get() = Texts.get(1245)
        /** Licensed */
        val licensed: String get() = Texts.get(1246)
        /** Ch. {chapter} */
        fun ch(chapter: Any): String = Texts.get(1247, null, "chapter" to chapter.toString())
        /** Characters */
        val characters: String get() = Texts.get(1248)
        /** Artists */
        val artists: String get() = Texts.get(1249)
        /** Demographic */
        val audience: String get() = Texts.get(1250)
        /** Similar */
        val similar: String get() = Texts.get(1251)
        /** Rating */
        val rating: String get() = Texts.get(1252)
        /** On Lists */
        val onLists: String get() = Texts.get(1253)
        /** Related */
        val related: String get() = Texts.get(1254)
        /** Recommended by Readers */
        val recommended: String get() = Texts.get(1255)
        /** Similar Series */
        val alike: String get() = Texts.get(1256)
        /** Published */
        val published: String get() = Texts.get(1257)
        /** Final chapter */
        val finalChapter: String get() = Texts.get(1258)
        /** Rank */
        val rank: String get() = Texts.get(1259)
        /** Vol. {volume}, Ch. {chapter} */
        fun volCh(chapter: Any, volume: Any): String = Texts.get(1260, null, "chapter" to chapter.toString(), "volume" to volume.toString())
        /** {amount} Ratings */
        fun ratings(count: Number, amount: Any): String = Texts.get(1261, count, "count" to Texts.number(count), "amount" to amount.toString())
        /** Readers */
        fun readers(count: Number): String = Texts.get(1262, count, "count" to Texts.number(count))
        /** From {amount} readers */
        fun fromReaders(count: Number, amount: Any): String = Texts.get(1263, count, "count" to Texts.number(count), "amount" to amount.toString())
        /** Chapters */
        fun chapterCount(count: Number): String = Texts.get(1264, count, "count" to Texts.number(count))
    }
    object series {
        /** Shows all {count} names */
        fun allNames(count: Number): String = Texts.get(1265, count, "count" to Texts.number(count))
        /** Average {score} */
        fun average(score: Any): String = Texts.get(1266, null, "score" to score.toString())
        /** Covers */
        val covers: String get() = Texts.get(1267)
        /** Copy Title */
        val copyTitle: String get() = Texts.get(1268)
        /** Names */
        val names: String get() = Texts.get(1269)
        /** Shows how it was rated */
        val showsHowItWasRated: String get() = Texts.get(1270)
        /** [spoiler] */
        val spoiler: String get() = Texts.get(1271)
        /** Show less */
        val showLess: String get() = Texts.get(1272)
        /** Show more */
        val showMore: String get() = Texts.get(1273)
        /** Shows the spoiler */
        val showsTheSpoiler: String get() = Texts.get(1274)
        /** Open */
        val open: String get() = Texts.get(1275)
        /** Select None */
        val selectNone: String get() = Texts.get(1276)
        /** Select All */
        val selectAll: String get() = Texts.get(1277)
        /** Categories… */
        val categories: String get() = Texts.get(1278)
        /** Add a Note… */
        val addANote: String get() = Texts.get(1279)
        /** Edit Note… */
        val editNote: String get() = Texts.get(1280)
        /** Other Trackers… */
        val otherTrackers: String get() = Texts.get(1281)
        /** Read Privately */
        val readPrivately: String get() = Texts.get(1282)
        /** No Notifications */
        val noNotifications: String get() = Texts.get(1283)
        /** Link to a Tracker… */
        val linkToATracker: String get() = Texts.get(1284)
        /** Your Own Title… */
        val ownTitle: String get() = Texts.get(1285)
        /** Shown everywhere in Vendetta instead of the tracker's name. You can still search for either. */
        val ownTitleText: String get() = Texts.get(1286)
        /** Use “{title}” */
        fun useTitle(title: Any): String = Texts.get(1287, null, "title" to title.toString())
    }
    object siteCheck {
        /** {site} wants to know that you're a person. This closes by itself once you've answered. */
        fun explained(site: Any): String = Texts.get(1288, null, "site" to site.toString())
        /** Site Check */
        val siteCheck: String get() = Texts.get(1289)
        /** Reload */
        val reload: String get() = Texts.get(1290)
    }
    object lock {
        /** Passcode */
        val passcode: String get() = Texts.get(1291)
        /** Face ID */
        val faceId: String get() = Texts.get(1292)
        /** Touch ID */
        val touchId: String get() = Texts.get(1293)
        /** Unlock Vendetta */
        val unlockVendetta: String get() = Texts.get(1294)
        /** Unlock */
        val unlock: String get() = Texts.get(1295)
        /** Open “{name}” */
        fun openCategory(name: Any): String = Texts.get(1296, null, "name" to name.toString())
        /** Change “{name}” */
        fun changeCategory(name: Any): String = Texts.get(1297, null, "name" to name.toString())
    }
    object chapterOptions {
        /** Go to Chapter */
        val goToChapter: String get() = Texts.get(1298)
        /** Go to chapter, by number or title */
        val goToChapterByNumber: String get() = Texts.get(1299)
        /** Go */
        val go: String get() = Texts.get(1300)
        /** Go to Where You Are */
        val goToWhereYouAre: String get() = Texts.get(1301)
        /** Show */
        val show: String get() = Texts.get(1302)
        /** Mark Missing Chapters */
        val markMissingChapters: String get() = Texts.get(1303)
        /** Show Groups */
        val showGroups: String get() = Texts.get(1304)
        /** This Series */
        val thisSeries: String get() = Texts.get(1305)
        /** Prefer */
        val prefer: String get() = Texts.get(1306)
        /** All Series */
        val allSeries: String get() = Texts.get(1307)
        /** Prefer Everywhere */
        val preferEverywhere: String get() = Texts.get(1308)
        /** Hide Everywhere */
        val hideEverywhere: String get() = Texts.get(1309)
        /** Groups */
        val groups: String get() = Texts.get(1310)
        /** Chapters that only hidden groups made leave the list. When your source has a chapter more than once, the release of a preferred group opens. */
        val chaptersThatOnlyHiddenGroups: String get() = Texts.get(1311)
        /** Chapters */
        val chapters: String get() = Texts.get(1312)
        /** Preferred */
        val preferred: String get() = Texts.get(1313)
        /** Hidden */
        val hidden: String get() = Texts.get(1314)
        /** Add Group… */
        val addGroup: String get() = Texts.get(1315)
        /** Counts for every series. A series can have its own rules, under the options of its chapter list. */
        val countsForEverySeriesA: String get() = Texts.get(1316)
        /** Add Group */
        val addGroup2: String get() = Texts.get(1317)
    }
    object device {
        /** Without https, only servers on your own network or Tailscale can be used. */
        val withoutHttpsOnlyServersOn: String get() = Texts.get(1318)
        /** Bad sign-in address */
        val badSignInAddress: String get() = Texts.get(1319)
        /** Signing in failed */
        val signingInFailed: String get() = Texts.get(1320)
    }
    object notes {
        /** Edits the note */
        val editsTheNote: String get() = Texts.get(1321)
        /** Note */
        val note: String get() = Texts.get(1322)
        /** Only for you. It stays on this device and in your backups. */
        val onlyForYouItStays: String get() = Texts.get(1323)
        /** Delete Note */
        val deleteNote: String get() = Texts.get(1324)
    }
    object notifications {
        /** The system doesn't let this app send notifications. In LiveContainer, turn on Fix Local Notifications in its settings for Vendetta. */
        val theSystemDoesntLetThis: String get() = Texts.get(1325)
        /** Notifications are turned off for this app. You can allow them in the Settings app. */
        val notificationsAreTurnedOffFor: String get() = Texts.get(1326)
    }
    object iosAsks {
        /** Vendetta connects to your reading server when it is on your network. */
        val localNetwork: String get() = Texts.get(1327)
        /** Vendetta saves pages you choose to your photos. */
        val photos: String get() = Texts.get(1328)
        /** Vendetta unlocks with your face when you turn on its lock. */
        val faceId: String get() = Texts.get(1329)
    }
    object android {
        /** Selected */
        val selected: String get() = Texts.get(1330)
        /** Not selected */
        val notSelected: String get() = Texts.get(1331)
        /** Back */
        val back: String get() = Texts.get(1332)
        /** Share… */
        val share: String get() = Texts.get(1333)
        /** Save… */
        val save: String get() = Texts.get(1334)
        /** Rename… */
        val rename: String get() = Texts.get(1335)
        /** Move Up */
        val moveUp: String get() = Texts.get(1336)
        /** Move Down */
        val moveDown: String get() = Texts.get(1337)
        /** Move {name} */
        fun moveNamed(name: Any): String = Texts.get(1338, null, "name" to name.toString())
        /** Delete {name} */
        fun deleteNamed(name: Any): String = Texts.get(1339, null, "name" to name.toString())
        /** Dark themes get light bars that fit. */
        val darkThemesGetLightBars: String get() = Texts.get(1340)
        /** No Results for “{query}” */
        fun noResultsFor(query: Any): String = Texts.get(1341, null, "query" to query.toString())
        /** Check the spelling or try a new search. */
        val checkTheSpelling: String get() = Texts.get(1342)
        /** Screen Lock */
        val screenLock: String get() = Texts.get(1343)
        /** One that goes to the cloud, for example. Then they are still there when the app or the phone is gone. */
        val copiesHelp: String get() = Texts.get(1344)
        /** Chosen Folder */
        val chosenFolder: String get() = Texts.get(1345)
        /** The file can't be read. */
        val theFileCantBeRead: String get() = Texts.get(1346)
        /** The file can't be written. */
        val theFileCantBeWritten: String get() = Texts.get(1347)
        /** The folder can't be written to. */
        val theFolderCantBeWrittenTo: String get() = Texts.get(1348)
        /** Too many redirects */
        val tooManyRedirects: String get() = Texts.get(1349)
        /** This sign-in doesn't lead back to Vendetta. */
        val thisSignInDoesntLeadBack: String get() = Texts.get(1350)
        /** The device's key store refused to save the login ({reason}). */
        fun keyStoreRefused(reason: Any): String = Texts.get(1351, null, "reason" to reason.toString())
        /** The login couldn't be saved. */
        val theLoginCouldntBeSaved: String get() = Texts.get(1352)
        /** Signing in needs a browser. */
        val signingInNeedsABrowser: String get() = Texts.get(1353)
        /** Signing in… */
        val signingIn: String get() = Texts.get(1354)
        /** Trust New Key… */
        val trustNewKey: String get() = Texts.get(1355)
        /** Downloading chapters */
        val downloadingChapters: String get() = Texts.get(1356)
        /** They show on series, chapters and in the reader, whichever tracker you use. Hold one to remove it. */
        val holdOneToRemoveIt: String get() = Texts.get(1357)
        /** {count} dislikes */
        fun dislikes(count: Number): String = Texts.get(1358, count, "count" to Texts.number(count))
        /** Paste */
        val paste: String get() = Texts.get(1359)
        /** This isn't a source. */
        val thisIsntASource: String get() = Texts.get(1360)
        /** This source isn't signed by its repository. */
        val notSignedByItsRepository: String get() = Texts.get(1361)
        /** This isn't a manga source. */
        val thisIsntAMangaSource: String get() = Texts.get(1362)
        /** Notifications are turned off for this app. You can allow them in Android's settings. */
        val notificationsAreTurnedOff: String get() = Texts.get(1363)
        /** The download is gone. */
        val theDownloadIsGone: String get() = Texts.get(1364)
        /** The page can't be saved. */
        val thePageCantBeSaved: String get() = Texts.get(1365)
        /** There isn't enough memory for this page. */
        val thereIsntEnoughMemory: String get() = Texts.get(1366)
        /** This is the cover now */
        val thisIsTheCoverNow: String get() = Texts.get(1367)
        /** More about {name} */
        fun moreAbout(name: Any): String = Texts.get(1368, null, "name" to name.toString())
        /** Decrease */
        val decrease: String get() = Texts.get(1369)
        /** Increase */
        val increase: String get() = Texts.get(1370)
        /** Hue */
        val hue: String get() = Texts.get(1371)
        /** Saturation */
        val saturation: String get() = Texts.get(1372)
        /** Brightness */
        val brightness: String get() = Texts.get(1373)
        /** show all */
        val showAll: String get() = Texts.get(1374)
        /** show all chapters */
        val showAllChapters: String get() = Texts.get(1375)
        /** show all {count} names */
        fun showNames(count: Number): String = Texts.get(1376, count, "count" to Texts.number(count))
        /** show how it was rated */
        val showRatings: String get() = Texts.get(1377)
        /** show the spoiler */
        val showTheSpoiler: String get() = Texts.get(1378)
        /** edit the note */
        val editTheNote: String get() = Texts.get(1379)
    }
    object undo {
        /** Undo */
        val undo: String get() = Texts.get(1380)
        /** Removed from your library */
        val removed: String get() = Texts.get(1381)
        /** Removed {count} series */
        fun removedSeries(count: Number): String = Texts.get(1382, count, "count" to Texts.number(count))
        /** Changed {count} series */
        fun changedSeries(count: Number): String = Texts.get(1383, count, "count" to Texts.number(count))
        /** Added to your library */
        val added: String get() = Texts.get(1384)
        /** Status changed */
        val statusChanged: String get() = Texts.get(1385)
        /** Score changed */
        val scoreChanged: String get() = Texts.get(1386)
        /** Progress changed */
        val progressChanged: String get() = Texts.get(1387)
        /** Category removed */
        val categoryRemoved: String get() = Texts.get(1388)
        /** Bookmark removed */
        val bookmarkRemoved: String get() = Texts.get(1389)
        /** Series hidden */
        val seriesHidden: String get() = Texts.get(1390)
        /** Series shown again */
        val seriesShown: String get() = Texts.get(1391)
        /** Removed from your history */
        val historyRemoved: String get() = Texts.get(1392)
    }
    object files {
        /** Files */
        val files: String get() = Texts.get(1393)
        /** Your Own */
        val yourOwn: String get() = Texts.get(1394)
        /** Read comics that you have as files or on a server of your own. */
        val yourOwnText: String get() = Texts.get(1395)
        /** Add Files… */
        val addFiles: String get() = Texts.get(1396)
        /** Add a Folder… */
        val addFolder: String get() = Texts.get(1397)
        /** Adding {number} of {total} */
        fun adding(number: Any, total: Any): String = Texts.get(1398, null, "number" to number.toString(), "total" to total.toString())
        /** Looking for files… */
        val looking: String get() = Texts.get(1399)
        /** Vendetta copies CBZ and ZIP files with pictures. Names such as “Paper Boats v02 c010” tell it the series, volume and chapter. */
        val help: String get() = Texts.get(1400)
        /** Added {count} chapters */
        fun added(count: Number): String = Texts.get(1401, count, "count" to Texts.number(count))
        /** Everything was here already */
        val nothingNew: String get() = Texts.get(1402)
        /** {count} files couldn't be added */
        fun notAdded(count: Number): String = Texts.get(1403, count, "count" to Texts.number(count))
        /** Rename */
        val rename: String get() = Texts.get(1404)
        /** Files with the same series name belong together. With the name of another series, the two become one. */
        val renameText: String get() = Texts.get(1405)
        /** Delete Series */
        val deleteSeries: String get() = Texts.get(1406)
        /** Delete {name}? */
        fun deleteQuestion(name: Any): String = Texts.get(1407, null, "name" to name.toString())
        /** This deletes the copies in Vendetta. The original files stay where they are. */
        val deleteText: String get() = Texts.get(1408)
        /** There are no CBZ or ZIP files in this folder */
        val nothingFound: String get() = Texts.get(1409)
        /** Only CBZ and ZIP files with pictures can be added */
        val onlyCbzAndZip: String get() = Texts.get(1410)
        /** There are no pictures in this file */
        val noPictures: String get() = Texts.get(1411)
        /** This file is locked with a password */
        val locked: String get() = Texts.get(1412)
        /** This file is damaged: {reason} */
        fun damaged(reason: Any): String = Texts.get(1413, null, "reason" to reason.toString())
        /** This file isn't in Vendetta anymore */
        val gone: String get() = Texts.get(1414)
        /** This is read from your files, so it is on this device already */
        val alreadyHere: String get() = Texts.get(1415)
    }
    object servers {
        /** Komga */
        val komga: String get() = Texts.get(1416)
        /** Komga is a free server for your own comics. Vendetta reads what is on it. */
        val komgaText: String get() = Texts.get(1417)
        /** Get Komga */
        val getKomga: String get() = Texts.get(1418)
        /** Email */
        val email: String get() = Texts.get(1419)
        /** Connect Komga first */
        val connectKomgaFirst: String get() = Texts.get(1420)
        /** There is no Komga server at this address, or it is older than version 1.19 */
        val noKomga: String get() = Texts.get(1421)
        /** The server sent an answer that Vendetta doesn't understand: {reason} */
        fun oddAnswer(reason: Any): String = Texts.get(1422, null, "reason" to reason.toString())
        /** Library */
        val library: String get() = Texts.get(1423)
        /** On this device */
        val onThisDevice: String get() = Texts.get(1424)
        /** On your server */
        val onYourServer: String get() = Texts.get(1425)
    }
    object demo {
        /** Demo */
        val demo: String get() = Texts.get(1426)
        /** Show the Demo */
        val start: String get() = Texts.get(1427)
        /** Leave the Demo */
        val leave: String get() = Texts.get(1428)
        /** A made-up library and account, to look around or to show the app to others. Yours stay as they are, and nothing is sent to trackers. */
        val startText: String get() = Texts.get(1429)
        /** This library and account are made up. Yours are as you left them. */
        val leaveText: String get() = Texts.get(1430)
        /** Sample Chapters */
        val sampleChapters: String get() = Texts.get(1431)
    }
    object releases {
        /** Check for Updates */
        val check: String get() = Texts.get(1432)
        /** Check When the App Starts */
        val checkAtStart: String get() = Texts.get(1433)
        /** Vendetta is up to date */
        val upToDate: String get() = Texts.get(1434)
        /** Vendetta {version} is available */
        fun isAvailable(version: Any): String = Texts.get(1435, null, "version" to version.toString())
        /** Update */
        val update: String get() = Texts.get(1436)
        /** Dismiss */
        val dismiss: String get() = Texts.get(1437)
    }
    object community {
        /** Join the Discord */
        val joinTheDiscord: String get() = Texts.get(1438)
        /** Join the Discord? */
        val joinQuestion: String get() = Texts.get(1439)
        /** Get help, hear about new versions first, and say what you'd like to see. */
        val joinText: String get() = Texts.get(1440)
        /** Join */
        val join: String get() = Texts.get(1441)
        /** Not Now */
        val notNow: String get() = Texts.get(1442)
    }
}
