package io.github.riwayattahtalard.marelle.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BinaryBitmap
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import io.github.riwayattahtalard.marelle.Marelle
import io.github.riwayattahtalard.marelle.R
import io.github.riwayattahtalard.marelle.data.Address
import io.github.riwayattahtalard.marelle.data.NotMarelle
import io.github.riwayattahtalard.marelle.data.Pairing
import io.github.riwayattahtalard.marelle.data.Refused
import io.github.riwayattahtalard.marelle.data.isTooOld
import io.github.riwayattahtalard.marelle.data.meet
import io.github.riwayattahtalard.marelle.data.readAddress
import io.github.riwayattahtalard.marelle.data.readPairing
import java.io.IOException
import java.util.concurrent.Executors
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch

/** The code a PC shows signs this phone in: no address, no password. */
@Composable
fun ScanPage(app: Marelle, done: () -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    var problem by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val words = LocalResources.current
    fun use(pairing: Pairing) {
        if (asking || problem != null) return
        asking = true
        scope.launch {
            problem = app.pairWith(pairing)?.let { (text, more) -> if (more == null) words.getString(text) else words.getString(text, more) }
            asking = false
            if (problem == null) done()
        }
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).navigationBarsPadding(), Arrangement.spacedBy(14.dp)) {
        PageTop(stringResource(R.string.scan_title), back)
        Column(Modifier.widthIn(max = 480.dp).padding(horizontal = 16.dp), Arrangement.spacedBy(14.dp)) {
            Quiet(stringResource(R.string.scan_text))
            val said = problem
            when {
                said != null -> {
                    Text(said, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, color = MaterialTheme.colorScheme.error)
                    Press(stringResource(R.string.retry), first = true) { problem = null }
                }
                asking -> Quiet(stringResource(R.string.scan_found))
                allowed -> Camera(Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.large)) { text -> readPairing(text)?.let(::use) }
                else -> {
                    Quiet(stringResource(R.string.scan_permission))
                    Press(stringResource(R.string.scan_allow), first = true) { permission.launch(Manifest.permission.CAMERA) }
                }
            }
        }
    }
}

/** Null when the phone is signed in; otherwise what to say. */
internal suspend fun Marelle.pairWith(pairing: Pairing): Pair<Int, String?>? {
    // A code from anywhere could name any server: the rules of a typed address hold
    val url = when (val address = readAddress(pairing.address)) {
        is Address.Good -> address.url
        Address.Unreadable -> return R.string.scan_wrong to null
        Address.Exposed -> return R.string.server_exposed to null
    }
    return try {
        val server = http.meet(url)
        if (isTooOld(server.version)) return R.string.server_old to server.version
        pair(server, pairing.code)
        null
    } catch (_: NotMarelle) {
        R.string.server_other to null
    } catch (error: Refused) {
        (if (error.status == 429) R.string.sign_in_slow_down else R.string.scan_expired) to null
    } catch (_: IOException) {
        R.string.server_away to null
    }
}

@Composable
private fun Camera(modifier: Modifier, found: (String) -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val view = remember { PreviewView(context) }
    val tell by rememberUpdatedState(found)
    LaunchedEffect(owner) {
        val worker = Executors.newSingleThreadExecutor()
        val camera = ProcessCameraProvider.awaitInstance(context)
        val preview = Preview.Builder().build().apply { surfaceProvider = view.surfaceProvider }
        val reader = ImageAnalysis.Builder().setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
        reader.setAnalyzer(worker) { image -> image.use(::readCode)?.let { text -> view.post { tell(text) } } }
        try {
            camera.bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, preview, reader)
            awaitCancellation()
        } catch (_: IllegalArgumentException) {
            // No camera at the back: the address can still be typed
        } finally {
            camera.unbind(preview, reader)
            worker.shutdown()
        }
    }
    AndroidView({ view }, modifier)
}

private fun readCode(image: ImageProxy): String? {
    val light = image.planes[0]
    val bytes = ByteArray(light.buffer.remaining()).also(light.buffer::get)
    // The last row can be shorter than the others
    if (bytes.size < light.rowStride * (image.height - 1) + image.width) return null
    val whole = bytes.copyOf(light.rowStride * image.height)
    return readCode(PlanarYUVLuminanceSource(whole, light.rowStride, image.height, 0, 0, image.width, image.height, false))
}

/** Which way up it is doesn't matter to a QR code. */
internal fun readCode(source: LuminanceSource): String? = try {
    QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source))).text
} catch (_: ReaderException) {
    null
}
