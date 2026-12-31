package io.github.riwayattahtalard.marelle

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.view.View
import android.widget.RemoteViews
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import io.github.riwayattahtalard.marelle.data.Answer
import io.github.riwayattahtalard.marelle.data.Game
import io.github.riwayattahtalard.marelle.data.Command
import io.github.riwayattahtalard.marelle.data.Refused
import io.github.riwayattahtalard.marelle.data.SessionOver
import io.github.riwayattahtalard.marelle.data.pcs
import io.github.riwayattahtalard.marelle.ui.words
import java.io.IOException
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first

/** « Reprendre » on the home screen: the last game, started on the PC that has it, or opened here. */
class ResumeWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = work(context, null)

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == LAUNCH) work(context, intent.getStringExtra(LAUNCH))
    }

    internal companion object {
        const val LAUNCH = "io.github.riwayattahtalard.marelle.LAUNCH"

        private fun work(context: Context, game: String?) {
            val work = OneTimeWorkRequestBuilder<ResumeWorker>().setInputData(workDataOf(LAUNCH to game)).build()
            WorkManager.getInstance(context).enqueueUniqueWork("resume-widget", if (game == null) ExistingWorkPolicy.KEEP else ExistingWorkPolicy.REPLACE, work)
        }

        /** After the library was read, or the account left. */
        fun refresh(context: Context) {
            val ids = AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, ResumeWidget::class.java))
            if (ids.isNotEmpty()) work(context, null)
        }

        /** [pc]: the one that can start it. [said]: what happened to the last touch. */
        fun face(context: Context, game: Game?, pc: String?, said: String?, cover: Bitmap?) = RemoteViews(context.packageName, R.layout.resume_widget).apply {
            setTextViewText(R.id.resume_title, game?.title ?: context.getString(R.string.empty_home))
            setTextViewText(R.id.resume_words, said ?: context.getString(R.string.home_resume))
            setViewVisibility(R.id.resume_words, if (game == null) View.GONE else View.VISIBLE)
            if (cover != null) setImageViewBitmap(R.id.resume_cover, cover)
            setViewVisibility(R.id.resume_cover, if (cover == null) View.GONE else View.VISIBLE)
            setViewVisibility(R.id.resume_launch, if (game != null && pc != null) View.VISIBLE else View.GONE)
            setTextViewText(R.id.resume_launch, context.getString(R.string.pc_launch))
            val update = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val launch = Intent(context, ResumeWidget::class.java).setAction(LAUNCH).putExtra(LAUNCH, game?.key)
            setOnClickPendingIntent(R.id.resume_launch, PendingIntent.getBroadcast(context, 0, launch, update))
            val open = Intent(context, MainActivity::class.java).putExtra(MainActivity.GAME, game?.key)
            setOnClickPendingIntent(R.id.resume_widget, PendingIntent.getActivity(context, 1, open, update))
        }
    }
}

class ResumeWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val (_, repository) = (applicationContext as Marelle).current.value ?: return show(null, null, null)
        val library = repository.library.filterNotNull().first()
        val game = library.games.filter { it.lastPlayed != null }.maxByOrNull { it.lastPlayed!! }
        repository.remote.refresh()
        val pc = game?.let { repository.remote.devices.value.pcs.find { pc -> pc.online && game.key in pc.games } }
        val asked = inputData.getString(ResumeWidget.LAUNCH)
        // The game the player saw, not one that took its place since
        if (asked == null || asked != game?.key || pc == null) return show(game, pc?.name, if (asked != null && pc == null) R.string.answer_away else null)
        show(game, null, R.string.pc_asking)
        val answer = try {
            repository.remote.askAndWait(Command(pc.id, "launch", asked))
        } catch (error: Refused) {
            Answer("refused", error.code)
        } catch (_: IOException) {
            Answer("lost")
        } catch (_: SessionOver) {
            Answer("lost")
        }
        return show(game, pc.name, if (answer.state == "done") R.string.pc_launched else answer.words)
    }

    private suspend fun show(game: Game?, pc: String?, said: Int?): Result {
        val cover = game?.cover?.let { url ->
            val request = ImageRequest.Builder(applicationContext).data(url).size(COVER_PX, COVER_PX * 4 / 3).allowHardware(false).build()
            (SingletonImageLoader.get(applicationContext).execute(request) as? SuccessResult)?.image?.toBitmap()
        }
        AppWidgetManager.getInstance(applicationContext)
            .updateAppWidget(ComponentName(applicationContext, ResumeWidget::class.java), ResumeWidget.face(applicationContext, game, pc, said?.let(applicationContext::getString), cover))
        return Result.success()
    }

    private companion object {
        /** Small: Android refuses a widget with big pictures. */
        const val COVER_PX = 180
    }
}
