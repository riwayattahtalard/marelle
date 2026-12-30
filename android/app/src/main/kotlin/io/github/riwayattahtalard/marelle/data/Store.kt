package io.github.riwayattahtalard.marelle.data

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import androidx.core.database.sqlite.transaction
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.Serializable

@Serializable
data class Note(val shop: String = "", val objectId: String = "", val text: String = "", val updatedAt: String? = null)

/**
 * What this phone keeps of one account of one server. The server's answers and
 * the player's changes stay apart: a change is there until the server has it.
 */
class Store(context: Context, name: String) : SQLiteOpenHelper(context, name, null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE games (key TEXT PRIMARY KEY, body TEXT NOT NULL) WITHOUT ROWID")
        db.execSQL("CREATE TABLE notes (key TEXT PRIMARY KEY, text TEXT NOT NULL) WITHOUT ROWID")
        db.execSQL(
            """CREATE TABLE changes (
                 number INTEGER PRIMARY KEY AUTOINCREMENT, shop TEXT NOT NULL, object_id TEXT NOT NULL, field TEXT NOT NULL,
                 value TEXT NOT NULL, at TEXT NOT NULL, UNIQUE (shop, object_id, field) ON CONFLICT REPLACE)""",
        )
        db.execSQL("CREATE TABLE looks (id TEXT PRIMARY KEY, body TEXT NOT NULL) WITHOUT ROWID")
        db.execSQL("CREATE TABLE answers (name TEXT PRIMARY KEY, body TEXT NOT NULL) WITHOUT ROWID")
    }

    override fun onUpgrade(db: SQLiteDatabase, from: Int, to: Int) = Unit

    fun library(): Library = Library.of(
        games = rows("SELECT body FROM games") { json.decodeFromString<Game>(it.getString(0)) },
        notes = rows("SELECT key, text FROM notes") { it.getString(0) to it.getString(1) }.toMap(),
        changes = changes(),
        looks = rows("SELECT id, body FROM looks") { it.getString(0) to json.decodeFromString<Look>(it.getString(1)) }.toMap(),
    )

    fun changes(): List<Change> = rows("SELECT shop, object_id, field, value, at, number FROM changes ORDER BY number") {
        Change(it.getString(0), it.getString(1), Field.valueOf(it.getString(2)), it.getString(3), it.getString(4), it.getLong(5))
    }

    fun add(change: Change) = writableDatabase.put(
        "changes",
        "shop" to change.shop, "object_id" to change.objectId, "field" to change.field.name, "value" to change.value, "at" to change.at,
    )

    /** The server has it: what it stands for is no longer a change, unless the player made another meanwhile. */
    fun settle(change: Change, note: String? = null) = writableDatabase.transaction {
        if (note != null) put("notes", "key" to change.key, "text" to note)
        else {
            val game = rows("SELECT body FROM games WHERE key = ?", change.key) { json.decodeFromString<Game>(it.getString(0)) }.firstOrNull()
            if (game != null) put("games", "key" to change.key, "body" to json.encodeToString(game.with(change)))
        }
        forget(change)
    }

    fun forget(change: Change) {
        writableDatabase.delete("changes", "number = ?", arrayOf(change.number.toString()))
    }

    fun replace(games: List<Game>, notes: List<Note>) = writableDatabase.transaction {
        delete("games", null, null)
        delete("notes", null, null)
        for (game in games) put("games", "key" to game.key, "body" to json.encodeToString(game))
        for (note in notes) put("notes", "key" to keyOf(note.shop, note.objectId), "text" to note.text)
    }

    fun replaceLooks(looks: Map<String, Look>) = writableDatabase.transaction {
        delete("looks", null, null)
        for ((id, look) in looks) put("looks", "id" to id, "body" to json.encodeToString(look))
    }

    /** Answers kept as they came, to be shown again without the server. */
    fun answer(name: String): String? = rows("SELECT body FROM answers WHERE name = ?", name) { it.getString(0) }.firstOrNull()
    fun keep(name: String, body: String) = writableDatabase.put("answers", "name" to name, "body" to body)

    /** Android would open the file again, even after a sign-out that deletes it. */
    @Volatile
    private var closed = false

    override fun getWritableDatabase(): SQLiteDatabase = if (closed) throw CancellationException("closed") else super.getWritableDatabase()
    override fun getReadableDatabase(): SQLiteDatabase = if (closed) throw CancellationException("closed") else super.getReadableDatabase()

    override fun close() {
        closed = true
        super.close()
    }

    private fun SQLiteDatabase.put(table: String, vararg values: Pair<String, String>) {
        val row = ContentValues().apply { for ((name, value) in values) put(name, value) }
        insertWithOnConflict(table, null, row, SQLiteDatabase.CONFLICT_REPLACE)
    }

    private fun <T> rows(sql: String, vararg args: String, read: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args).use { cursor -> buildList { while (cursor.moveToNext()) add(read(cursor)) } }
}
