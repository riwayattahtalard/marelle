package io.github.riwayattahtalard.marelle

import io.github.riwayattahtalard.marelle.data.Address
import io.github.riwayattahtalard.marelle.data.Change
import io.github.riwayattahtalard.marelle.data.Field
import io.github.riwayattahtalard.marelle.data.Filter
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Kind
import io.github.riwayattahtalard.marelle.data.Library
import io.github.riwayattahtalard.marelle.data.Look
import io.github.riwayattahtalard.marelle.data.Order
import io.github.riwayattahtalard.marelle.data.PlayStatus
import io.github.riwayattahtalard.marelle.data.isTooOld
import io.github.riwayattahtalard.marelle.data.readAddress
import io.github.riwayattahtalard.marelle.data.through
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RulesTest {
    private fun url(typed: String) = (readAddress(typed) as? Address.Good)?.url?.toString()

    @Test
    fun `an address is read as it is typed`() {
        assertEquals("http://raspberrypi.local:3000/", url(" raspberrypi.local:3000 "))
        assertEquals("http://192.168.1.20:3000/", url("192.168.1.20:3000"))
        assertEquals("https://marelle.example.com/", url("https://marelle.example.com"))
        for (wrong in listOf("", "http://", "a b", "ftp://pi", "http://me:secret@pi/", "pi:3000/?a=1", "pi:99999")) {
            assertEquals(wrong, Address.Unreadable, readAddress(wrong))
        }
    }

    @Test
    fun `a password never crosses the internet in the open`() {
        for (away in listOf("marelle.example.com", "8.8.8.8:3000", "172.32.0.1", "100.128.0.1", "192.169.1.1", "http://local.example.com", "10.example.com", "[2001:db8::1]")) {
            assertEquals(away, Address.Exposed, readAddress(away))
        }
        for (home in listOf("10.0.0.2", "172.16.4.1", "100.100.1.1", "pi.tail1234.ts.net", "raspberrypi", "[fd7a:115c:a1e0::1]", "127.0.0.1:1")) {
            assertTrue(home, readAddress(home) is Address.Good)
        }
    }

    @Test
    fun `a server without the phone's way in is told apart`() {
        for (old in listOf("0.4.0", "0.4.9", "0", "", "?")) assertTrue(old, isTooOld(old))
        for (new in listOf("0.5.0", "0.5.1", "0.10.0", "1.0.0")) assertFalse(new, isTooOld(new))
    }

    private val games = listOf(
        Game("steam", "400", "Portal", playTimeInSeconds = 50, lastTimePlayed = "2026-12-29T10:00:00.000Z", playStatus = "finished", createdAt = "2026-01-01"),
        Game("epic", "hades", "Hadès", createdAt = "2026-03-01", isFavorite = true),
        Game("launchbox", "8", "Pokémon Colosseum", "Nintendo GameCube", 900, "2026-12-01T10:00:00.000Z", "2026-02-01"),
        Game("launchbox", "ext_zelda-64", "ext_zelda-64", playTimeInSeconds = 10, createdAt = "2026-04-01"),
    )

    private fun found(filter: Filter) = games.through(filter).map { it.objectId }

    @Test
    fun `games are searched and sorted`() {
        assertEquals(listOf("8"), found(Filter("pokemon")))
        assertEquals(listOf("8"), found(Filter(" COLO  poké ")))
        assertEquals(listOf("hades"), found(Filter("hades")))
        assertEquals(listOf("400", "hades"), found(Filter(kind = Kind.Pc)))
        assertEquals(listOf("8"), found(Filter(kind = Kind.Emulation)))
        assertEquals(listOf("ext_zelda-64"), found(Filter(kind = Kind.Port)))
        assertEquals(listOf("hades"), found(Filter(shop = "epic")))
        assertEquals(listOf("400"), found(Filter(status = PlayStatus.Finished)))
        assertEquals(listOf("hades"), found(Filter(favorites = true)))
        assertEquals(listOf("400", "8", "ext_zelda-64", "hades"), found(Filter()))
        assertEquals(listOf("ext_zelda-64", "hades", "8", "400"), found(Filter(order = Order.Name)))
        assertEquals(listOf("8", "400", "ext_zelda-64", "hades"), found(Filter(order = Order.Time)))
        assertEquals(listOf("ext_zelda-64", "hades", "8", "400"), found(Filter(order = Order.Added)))
        assertEquals("hades", games.map { it.copy(isPinned = it.objectId == "hades") }.through(Filter()).first().objectId)
    }

    @Test
    fun `the player's changes stand over the server's answer`() {
        val at = "2026-12-30T10:00:00Z"
        val changes = listOf(
            Change("steam", "400", Field.Note, "mine", at),
            Change("steam", "400", Field.Status, PlayStatus.NONE, at),
            Change("epic", "hades", Field.Favorite, "false", at),
            Change("epic", "hades", Field.Pinned, "true", at),
        )
        val library = Library.of(games, mapOf("steam:400" to "server's", "steam:620" to "other"), changes, emptyMap())
        assertEquals(mapOf("steam:400" to "mine", "steam:620" to "other"), library.notes)
        assertEquals(null, library["steam:400"]!!.status)
        assertEquals(false to true, library["epic:hades"]!!.let { it.isFavorite to it.isPinned })
        assertEquals(4, library.waiting)
        assertEquals("Zelda 64", library["launchbox:ext_zelda-64"]!!.title)
    }

    @Test
    fun `a port takes its name and pictures from the catalogue`() {
        val looks = mapOf("ext_zelda-64" to Look("Zelda 64: Recompiled", "cover"), "400" to Look("no"))
        val library = Library.of(games, emptyMap(), emptyList(), looks)
        assertEquals("Zelda 64: Recompiled" to "cover", library["launchbox:ext_zelda-64"]!!.let { it.title to it.cover })
        assertEquals("Portal", library["steam:400"]!!.title)
    }
}
