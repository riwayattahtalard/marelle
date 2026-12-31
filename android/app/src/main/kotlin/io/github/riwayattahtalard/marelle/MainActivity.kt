package io.github.riwayattahtalard.marelle

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.riwayattahtalard.marelle.design.MarelleTheme

class MainActivity : ComponentActivity() {
    /** The game the widget was showing, until it is open. */
    private var wanted by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Light signs on the dark ground, whatever the phone's own theme
        val bars = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        // Turned or brought back, the app is where the player left it
        if (savedInstanceState == null) wanted = intent.getStringExtra(GAME)
        setContent { MarelleTheme { Root(application as Marelle, wanted) { wanted = null } } }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        wanted = intent.getStringExtra(GAME)
    }

    internal companion object {
        const val GAME = "game"
    }
}
