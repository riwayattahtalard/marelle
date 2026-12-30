package io.github.riwayattahtalard.marelle.data

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** What a typed address comes to. */
sealed interface Address {
    data class Good(val url: HttpUrl) : Address

    /** Not an address at all. */
    data object Unreadable : Address

    /** `http` to somewhere on the internet: the password would travel in the open. */
    data object Exposed : Address
}

/** `raspberrypi.local:3000` to `http://raspberrypi.local:3000/`, as the PC app does. */
fun readAddress(typed: String): Address {
    val text = typed.trim()
    val url = (if ("://" in text) text else "http://$text").toHttpUrlOrNull() ?: return Address.Unreadable
    if (url.username.isNotEmpty() || url.password.isNotEmpty() || url.query != null || url.fragment != null) return Address.Unreadable
    if (!url.isHttps && !isHome(url.host)) return Address.Exposed
    return Address.Good(url)
}

private val HOME_NAMES = listOf(".local", ".lan", ".home", ".internal", ".home.arpa", ".fritz.box", ".ts.net")

/** A machine of the home network or of Tailscale, which encrypts by itself. */
fun isHome(host: String): Boolean {
    if (':' in host) return host == "::1" || host.startsWith("fe80:") || host.startsWith("fc") || host.startsWith("fd")
    val parts = host.split('.').map { it.toIntOrNull() }
    if (parts.size == 4 && parts.all { it in 0..255 }) {
        val (a, b) = parts.map { it!! }
        return a == 10 || a == 127 || (a == 192 && b == 168) || (a == 169 && b == 254) || (a == 172 && b in 16..31) || isTailscale(a, b)
    }
    return '.' !in host || HOME_NAMES.any(host::endsWith)
}

private fun isTailscale(a: Int, b: Int) = a == 100 && b in 64..127
