package io.github.riwayattahtalard.marelle.data

import java.text.Normalizer
import java.time.Instant
import kotlinx.serialization.Serializable

/** A game of the library, as `GET /profile/games` gives it. */
@Serializable
data class Game(
    val shop: String,
    val objectId: String,
    val title: String = "",
    val platform: String? = null,
    val playTimeInSeconds: Long = 0,
    val lastTimePlayed: String? = null,
    val createdAt: String? = null,
    val isFavorite: Boolean = false,
    val isPinned: Boolean = false,
    val playStatus: String? = null,
    val achievementCount: Int = 0,
    val unlockedAchievementCount: Int = 0,
    val iconUrl: String? = null,
    val coverImageUrl: String? = null,
    val libraryImageUrl: String? = null,
    val libraryHeroImageUrl: String? = null,
    val customLibraryImageUrl: String? = null,
    val customLibraryHeroImageUrl: String? = null,
) {
    val key get() = keyOf(shop, objectId)
    val status get() = PlayStatus.of(playStatus)
    val cover get() = customLibraryImageUrl ?: coverImageUrl ?: libraryImageUrl ?: libraryHeroImageUrl ?: iconUrl
    val hero get() = customLibraryHeroImageUrl ?: libraryHeroImageUrl ?: libraryImageUrl ?: cover
    val lastPlayed: Instant? get() = lastTimePlayed?.let { runCatching { Instant.parse(it) }.getOrNull() }
    val kind
        get() = when {
            shop != CLASSICS -> Kind.Pc
            objectId.startsWith(PORT) -> Kind.Port
            else -> Kind.Emulation
        }
}

fun keyOf(shop: String, objectId: String) = "$shop:$objectId"

/** The shop of the console games, and of the ports too. */
const val CLASSICS = "launchbox"

/** What the id of a port starts with. */
const val PORT = "ext_"

enum class Kind { Pc, Emulation, Port }

enum class PlayStatus(val word: String) {
    Todo("todo"),
    Playing("playing"),
    Finished("finished"),
    Abandoned("abandoned"),
    ;

    companion object {
        /** A status taken back. */
        const val NONE = "none"

        fun of(word: String?) = entries.find { it.word == word }
    }
}

enum class Field { Note, Status, Favorite, Pinned }

/** Something the player changed that the server doesn't know yet. The last one of a [field] is enough. */
data class Change(val shop: String, val objectId: String, val field: Field, val value: String, val at: String, val number: Long = 0) {
    val key get() = keyOf(shop, objectId)
}

fun Game.with(change: Change) = when (change.field) {
    Field.Note -> this
    Field.Status -> copy(playStatus = change.value)
    Field.Favorite -> copy(isFavorite = change.value.toBoolean())
    Field.Pinned -> copy(isPinned = change.value.toBoolean())
}

/** What the server last said, with the player's own changes over it. */
data class Library(val games: List<Game>, val notes: Map<String, String>, val waiting: Int) {
    private val byKey by lazy { games.associateBy { it.key } }

    operator fun get(key: String) = byKey[key]

    companion object {
        fun of(games: List<Game>, notes: Map<String, String>, changes: List<Change>, looks: Map<String, Look>): Library {
            val mine = changes.groupBy { it.key }
            return Library(
                games = games.map { game -> mine[game.key].orEmpty().fold(game.dressed(looks[game.objectId])) { it, change -> it.with(change) } },
                notes = notes + changes.filter { it.field == Field.Note }.associate { it.key to it.value },
                waiting = changes.size,
            )
        }
    }
}

/** A port's name and pictures: no server knows them. */
@Serializable
data class Look(val name: String, val cover: String? = null, val hero: String? = null, val icon: String? = null)

fun Game.dressed(look: Look?): Game {
    if (kind != Kind.Port) return this
    return copy(
        title = if (title.isEmpty() || title == objectId) look?.name ?: portName(objectId) else title,
        coverImageUrl = coverImageUrl ?: look?.cover,
        libraryHeroImageUrl = libraryHeroImageUrl ?: look?.hero,
        iconUrl = iconUrl ?: look?.icon,
    )
}

/** `ext_zelda-64` to `Zelda 64`, until the catalogue says better. */
fun portName(objectId: String) = objectId.removePrefix(PORT).split('-', '_').filter { it.isNotEmpty() }
    .joinToString(" ") { word -> word.replaceFirstChar { it.uppercase() } }

enum class Order { Played, Name, Time, Added }

data class Filter(
    val words: String = "",
    val kind: Kind? = null,
    val shop: String? = null,
    val status: PlayStatus? = null,
    val favorites: Boolean = false,
    val order: Order = Order.Played,
)

private val MARKS = Regex("\\p{Mn}+")

/** Without accents or capitals: "pokemon" finds "Pokémon". */
fun plain(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKD).replace(MARKS, "").lowercase()

fun List<Game>.through(filter: Filter): List<Game> {
    val words = plain(filter.words).split(' ').filter { it.isNotEmpty() }
    val found = filter { game ->
        (filter.kind == null || game.kind == filter.kind) &&
            (filter.shop == null || game.shop == filter.shop) &&
            (filter.status == null || game.status == filter.status) &&
            (!filter.favorites || game.isFavorite) &&
            (words.isEmpty() || plain(game.title).let { title -> words.all(title::contains) })
    }
    val byName = compareBy<Game> { plain(it.title) }
    val order = when (filter.order) {
        Order.Played -> compareByDescending<Game> { it.lastPlayed ?: Instant.MIN }.then(byName)
        Order.Name -> byName
        Order.Time -> compareByDescending<Game> { it.playTimeInSeconds }.then(byName)
        Order.Added -> compareByDescending<Game> { it.createdAt.orEmpty() }.then(byName)
    }
    // Pinned games stay in front, as in the PC's library
    return found.sortedWith(compareByDescending<Game> { it.isPinned }.then(order))
}
