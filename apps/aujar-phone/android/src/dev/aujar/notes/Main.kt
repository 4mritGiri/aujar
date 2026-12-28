package dev.aujar.notes

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.print.PrintAttributes
import android.print.PrintManager
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Base64
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

/**
 * The page of `web/` in a window, with what a page cannot do itself: the sync folder, saving and
 * sharing, reminders, and syncing with the computers on the same Wi-Fi. The page comes from the app's own files; no
 * address on the web is loaded.
 */
class Main : Activity() {
    /** Writes go one after the other, beside the page. */
    private val work = Executors.newSingleThreadExecutor()

    /** Calls to a computer wait for it, and nothing else should wait with them. */
    private val calls = Executors.newSingleThreadExecutor()
    private val wifi = Wifi()

    /** To be let in waits for the user of the computer. */
    private val joins = Executors.newSingleThreadExecutor()

    /** Reading a page takes seconds, and saving a note does not wait for it. */
    private val eyes = Executors.newSingleThreadExecutor()
    private val words by lazy { Words(this) }

    /** What a computer said, until the page takes it. */
    private val said = ConcurrentHashMap<String, ByteArray>()
    private lateinit var page: WebView
    private lateinit var around: FrameLayout

    @Volatile
    private var folder: Folder? = null

    /** What was sent here, until the page takes it. */
    private var come = "null"

    /** The file that was sent here, for as long as the page may ask for it. */
    @Volatile
    private var comeFile: Uri? = null

    private var folderAsked = 0
    private var saveAsked = 0
    private var toSave: ByteArray? = null
    private var notifyAsked = 0
    private var camera: PermissionRequest? = null
    private var chosen: ValueCallback<Array<Uri>>? = null
    private var wantsPicture = false
    private var wantsCamera = false
    private var wantsSeveral = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        folder = Folder.last(this)

        // After a turn of the system the same intent comes again.
        if (state == null) {
            take(intent)
        }

        // The page asks for it: then it is there.
        thread {
            if (Linked.start(applicationContext)) {
                Linked.keep(applicationContext)
            }
        }
        Linked.hasPage = true
        page = WebView(this).apply {
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                allowFileAccess = false
                allowContentAccess = false
                blockNetworkLoads = true
                textZoom = 100
            }
            webViewClient = Files()
            webChromeClient = Asks()
            addJavascriptInterface(Phone(), "AujarPhone")
        }

        around = FrameLayout(this).apply { addView(page) }
        paint(looks.getInt(day, getColor(R.color.back)))

        // From Android 15 on the window goes under the bars and the keyboard.
        if (Build.VERSION.SDK_INT >= 35) {
            around.setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
                    or WindowInsets.Type.ime())

                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                WindowInsets.CONSUMED
            }
        }

        setContentView(around)
        Linked.page = hears

        if (lock.getBoolean(ON, false)) {
            cover()
        }

        WebView.setWebContentsDebuggingEnabled(applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0)
        page.loadUrl("https://$HOST/")

        if (Build.VERSION.SDK_INT >= 33) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(0) { back() }
        }
    }

    /** What happens with the computers, for the page. */
    private val hears = { said: String ->
        val call = "window.aujarLink && aujarLink(${JSONObject.quote(said)})"

        runOnUiThread { page.evaluateJavascript(call, null) }
    }

    private val looks get() = getSharedPreferences("look", Context.MODE_PRIVATE)

    /** Light and dark have a color each. */
    private val day get() = when (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) {
        Configuration.UI_MODE_NIGHT_YES -> "night"
        else -> "day"
    }

    /** Give the window the color of the chosen design, also behind the clock. */
    @Suppress("DEPRECATION")
    private fun paint(color: Int) {
        page.setBackgroundColor(color)
        around.setBackgroundColor(color)
        window.statusBarColor = color
    }

    override fun onDestroy() {
        // A new window may have it already.
        if (Linked.page === hears) {
            Linked.page = null
        }

        joins.shutdown()
        work.shutdown()
        calls.execute { wifi.close() }
        calls.shutdown()
        eyes.shutdown()
        page.destroy()
        super.onDestroy()
    }

    override fun onPause() {
        super.onPause()
        page.onPause()
    }

    override fun onResume() {
        super.onResume()
        page.onResume()

        if (door != null && !proving && !refused) {
            prove()
        }
    }

    override fun onStart() {
        super.onStart()

        // Short enough to look something up in another app.
        if (left > 0 && !proving && lock.getBoolean(ON, false) && SystemClock.elapsedRealtime() - left > AWAY) {
            cover()
        }
    }

    override fun onStop() {
        super.onStop()

        if (door == null) {
            left = SystemClock.elapsedRealtime()
        }
    }

    // ---- The lock ------------------------------------------------------------------------------

    private val lock get() = getSharedPreferences("lock", Context.MODE_PRIVATE)
    private val keyguard get() = getSystemService(KeyguardManager::class.java)

    /** What lies over the notes until the user is known. */
    private var door: View? = null
    private var proving = false

    /** Then only the button asks again, else there would be no way out. */
    private var refused = false
    private var left = 0L

    /** The page asked to turn the lock on or off: its question and what it wants. */
    private var lockAsked: Pair<Int, Boolean>? = null

    private fun cover() {
        // Without a lock on the phone nobody could be let in.
        if (door != null || keyguard?.isDeviceSecure != true) {
            return
        }

        refused = false
        page.visibility = View.INVISIBLE
        // Also not to be seen among the last apps.
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)

        val open = Button(this).apply {
            setText(R.string.unlock)
            setOnClickListener { prove() }
        }

        door = open
        around.addView(open, FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER))
    }

    private fun uncover() {
        door?.let { around.removeView(it) }
        door = null
        left = 0
        page.visibility = View.VISIBLE
    }

    /** Android asks for the finger, the face or the PIN, and says in `onActivityResult` how it went. */
    @Suppress("DEPRECATION")
    private fun prove(): Boolean {
        val ask = keyguard?.createConfirmDeviceCredentialIntent(getString(R.string.app), null) ?: return false

        proving = start(ask, LOCK)
        return proving
    }

    private fun proved(yes: Boolean) {
        val asked = lockAsked

        proving = false
        refused = !yes
        lockAsked = null

        if (yes) {
            uncover()
        }

        if (asked != null) {
            val (id, on) = asked

            if (yes) {
                lock.edit().putBoolean(ON, on).apply()
                window.setFlags(if (on) WindowManager.LayoutParams.FLAG_SECURE else 0, WindowManager.LayoutParams.FLAG_SECURE)
            }

            tell(id, if (yes) "yes" else "no")
        }
    }

    @Deprecated("Asked by Android before 13")
    override fun onBackPressed() = back()

    private fun back() = page.evaluateJavascript("window.aujarBack ? aujarBack() : false") { went ->
        if (went != "true") {
            moveTaskToBack(true)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)

        if (take(intent)) {
            page.evaluateJavascript("window.aujarCome && aujarCome()", null)
        }
    }

    @Synchronized
    private fun take(intent: Intent): Boolean {
        val sent = when (intent.action) {
            Intent.ACTION_VIEW -> mapOf("file" to (file(intent.data) ?: return false))
            Intent.ACTION_SEND -> file(streamOf(intent))?.let { mapOf("file" to it) } ?: mapOf("text" to (intent.getStringExtra(Intent.EXTRA_TEXT) ?: ""),
                "title" to (intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: ""))
            "dev.aujar.notes.NEW" -> mapOf("text" to "", "title" to "")
            OPEN -> mapOf("id" to (intent.data?.schemeSpecificPart ?: return false))
            else -> return false
        }

        come = JSONObject(sent).toString()
        return true
    }

    @Suppress("DEPRECATION")
    private fun streamOf(intent: Intent) = if (Build.VERSION.SDK_INT >= 33) {
        intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
    } else {
        intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri
    }

    /** Take a file of another app. What it is called, or null when there is none. */
    private fun file(at: Uri?): String? {
        // Never one of this app's own, which another app cannot read either.
        if (at?.scheme != "content" || at.authority?.substringAfter('@')?.startsWith(packageName) == true) {
            return null
        }

        val (name, mime) = try {
            val columns = arrayOf(OpenableColumns.DISPLAY_NAME)

            contentResolver.query(at, columns, null, null, null).use {
                if (it?.moveToFirst() == true) it.getString(0) else null
            } to contentResolver.getType(at)
        } catch (_: RuntimeException) {
            null to null
        }
        val called = name ?: at.lastPathSegment?.substringAfterLast('/') ?: "File"
        val ending = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)

        comeFile = at
        return if ('.' in called || ending == null) called else "$called.$ending"
    }

    /** What was sent, if it is no larger than a file of a note may be. */
    private fun sent(): ByteArray? {
        val from = comeFile ?: return null
        val bytes = try {
            contentResolver.openInputStream(from)?.use { it.readUpTo(LARGEST) }
        } catch (_: SecurityException) {
            null
        }

        comeFile = null
        return bytes
    }

    // ---- The page's files ------------------------------------------------------------------------

    private inner class Files : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            // Everything else is on the web, and stays there.
            if (request.url.host != HOST) {
                return missing()
            }

            return try {
                file(request.url.path.orEmpty().removePrefix("/"))
            } catch (_: IOException) {
                missing()
            }
        }

        private fun file(path: String): WebResourceResponse {
            if (path.startsWith("folder/")) {
                val bytes = folder?.read(path.removePrefix("folder/")) ?: return missing()

                return answer(200, "application/octet-stream", bytes)
            }

            if (path.startsWith("folder-list/")) {
                val name = path.removePrefix("folder-list/")
                val from = folder

                if (from == null || name != "devices" && name != "objects") {
                    return missing()
                }

                val rows = from.look(name).values.map { JSONArray(listOf(it.name, it.size, it.changed)) }

                return answer(200, "application/json", JSONArray(rows).toString().toByteArray())
            }

            if (path.startsWith("link/")) {
                val (from, name) = path.split('/').drop(1).takeIf { it.size == 2 } ?: return missing()
                val file = linked(from)?.resolve(name).takeIf { name.matches(Regex("[0-9a-fA-F]{16,64}")) }

                return if (file?.isFile == true) {
                    WebResourceResponse("application/octet-stream", null, 200, "OK", mapOf("Cache-Control" to "no-store"),
                        file.inputStream())
                } else {
                    missing()
                }
            }

            if (path.startsWith("link-list/")) {
                val from = linked(path.removePrefix("link-list/")) ?: return missing()
                val rows = from.listFiles().orEmpty().filter { '.' !in it.name }
                    .map { JSONArray(listOf(it.name, it.length(), it.lastModified())) }

                return answer(200, "application/json", JSONArray(rows).toString().toByteArray())
            }

            if (path.startsWith("said/")) {
                val bytes = said.remove(path.removePrefix("said/")) ?: return missing()

                return answer(200, "application/octet-stream", bytes)
            }

            if (path == "come") {
                return answer(200, "application/octet-stream", sent() ?: return missing())
            }

            val name = path.ifEmpty { "index.html" }

            return answer(200, mime(name), assets.open(name).use { it.readBytes() })
        }

        private fun linked(name: String) = Linked.files(this@Main).resolve(name)
            .takeIf { name == "devices" || name == "objects" || name == "parted" }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val address = request.url

            if (address.host == HOST) {
                return false
            }

            val action = when (address.scheme) {
                "https", "http" -> Intent.ACTION_VIEW
                "mailto" -> Intent.ACTION_SENDTO
                "tel" -> Intent.ACTION_DIAL
                else -> null
            }

            // A link in a note opens in the browser, when it was tapped.
            if (action != null && request.hasGesture()) {
                start(Intent(action, address))
            }

            return true
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            // Android took its memory: begin again. What was written is kept.
            recreate()
            return true
        }
    }

    /** With `code` the answer comes to `onActivityResult`. Whether there is an app for it. */
    private fun start(intent: Intent, code: Int? = null) = try {
        if (code == null) startActivity(intent) else startActivityForResult(intent, code)
        true
    } catch (_: ActivityNotFoundException) {
        false
    }

    // ---- What the page asks for ------------------------------------------------------------------

    /** Tell the page how `id` went. */
    private fun tell(id: Int, value: String, fault: String? = null) {
        val said = "aujarAnswer($id,${JSONObject.quote(value)},${fault?.let { JSONObject.quote(it) }})"

        runOnUiThread { page.evaluateJavascript(said, null) }
    }

    /** Do it beside the page, which is told what came out or what went wrong. */
    private fun later(id: Int, on: ExecutorService = work, act: () -> String) = on.execute {
        try {
            tell(id, act())
        } catch (fault: Exception) {
            tell(id, "", (fault.cause ?: fault).message ?: "it did not work")
        }
    }

    private fun may(what: String) = checkSelfPermission(what) == PackageManager.PERMISSION_GRANTED

    /** Called from the page, on a thread of its own. */
    @Suppress("unused")
    private inner class Phone {
        @JavascriptInterface
        fun hasFolder() = folder != null

        @JavascriptInterface
        fun pickFolder(id: Int) = runOnUiThread {
            folderAsked = id

            if (!start(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), FOLDER)) {
                tell(id, "", "This phone has no app to choose folders with")
            }
        }

        @JavascriptInterface
        fun forgetFolder() {
            folder = null
            Folder.forget(this@Main)
        }

        @JavascriptInterface
        fun write(id: Int, path: String, content: String) = later(id) {
            val to = folder ?: throw IOException("Choose the sync folder again")

            to.write(path, Base64.decode(content, Base64.DEFAULT))
            ""
        }

        @JavascriptInterface
        fun save(id: Int, name: String, mime: String, content: String) {
            val bytes = Base64.decode(content, Base64.DEFAULT)
            val ask = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(mime)
                .putExtra(Intent.EXTRA_TITLE, name)

            runOnUiThread {
                saveAsked = id
                toSave = bytes

                if (!start(ask, SAVE)) {
                    toSave = null
                    tell(id, "", "This phone has no app to save files with")
                }
            }
        }

        @JavascriptInterface
        fun appLock() = when {
            keyguard?.isDeviceSecure != true -> ""
            lock.getBoolean(ON, false) -> "on"
            else -> "off"
        }

        /** Only who can open the phone may turn it on or off. */
        @JavascriptInterface
        fun setAppLock(id: Int, on: Boolean) = runOnUiThread {
            lockAsked = id to on

            if (!prove()) {
                lockAsked = null
                tell(id, "", "This phone has no PIN and no fingerprint")
            }
        }

        /** An icon on the home screen that begins a note, as the one under a long press on the app. */
        @JavascriptInterface
        fun pinNew(): Boolean {
            val shortcuts = getSystemService(ShortcutManager::class.java) ?: return false

            return shortcuts.isRequestPinShortcutSupported
                && shortcuts.requestPinShortcut(ShortcutInfo.Builder(this@Main, "new").build(), null)
        }

        /** Hand the words to an app for translating. Whether there is one. */
        @JavascriptInterface
        fun translate(text: String): Boolean {
            val words = Intent(Intent.ACTION_PROCESS_TEXT).setType("text/plain").putExtra(Intent.EXTRA_PROCESS_TEXT, text)
                .putExtra(Intent.EXTRA_PROCESS_TEXT_READONLY, true)

            return start(Intent(words).setPackage("com.google.android.apps.translate"))
                || Build.VERSION.SDK_INT >= 29 && start(Intent(Intent.ACTION_TRANSLATE).putExtra(Intent.EXTRA_TEXT, text))
        }

        /** A small tap that the hand feels, if the phone is set to do that. */
        @JavascriptInterface
        fun tick() = runOnUiThread { page.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK) }

        @JavascriptInterface
        fun share(title: String, text: String) {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title)
                .putExtra(Intent.EXTRA_TEXT, text)

            runOnUiThread { start(Intent.createChooser(send, null)) }
        }

        /** Give a file to another app. */
        @JavascriptInterface
        fun shareFile(id: Int, name: String, mime: String, content: String) = later(id) {
            val at = Shots.give(this@Main, name, Base64.decode(content, Base64.DEFAULT))
            val send = Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, at)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)

            send.clipData = ClipData.newRawUri(null, at)
            runOnUiThread { start(Intent.createChooser(send, null)) }
            "yes"
        }

        /** What this phone is called. */
        @JavascriptInterface
        fun called(): String = if (Build.MODEL.startsWith(Build.MANUFACTURER, ignoreCase = true)) {
            Build.MODEL
        } else {
            "${Build.MANUFACTURER.replaceFirstChar { it.uppercase() }} ${Build.MODEL}"
        }

        @JavascriptInterface
        fun canLink() = Linked.can

        @JavascriptInterface
        fun linkOn() = Linked.start(applicationContext)

        /** Gives the name of the computer, once its user has said yes. */
        @JavascriptInterface
        fun linkJoin(id: Int, code: String) = later(id, joins) { Linked.join(applicationContext, code, called()) }

        @JavascriptInterface
        fun linkCancel() = Native.cancel()

        @JavascriptInterface
        fun linkWrite(id: Int, path: String, content: String) = later(id) {
            Native.write(path, Base64.decode(content, Base64.DEFAULT))
            ""
        }

        @JavascriptInterface
        fun linkKeys(): String = try {
            Base64.encodeToString(Native.keys(), Base64.NO_WRAP)
        } catch (_: RuntimeException) {
            ""
        }

        /** Which devices belong together, as JSON. */
        @JavascriptInterface
        fun linkView(): String = if (linkOn()) Native.view() else "null"

        @JavascriptInterface
        fun linkHurry() {
            if (linkOn()) {
                Native.hurry()
            }
        }

        @JavascriptInterface
        fun linkLeave(id: Int) = later(id) {
            Linked.leave(applicationContext)
            ""
        }

        /** Who took this phone off the list, or nothing. */
        @JavascriptInterface
        fun linkGone() = Linked.gone(applicationContext)

        /** The page has deleted what it had. */
        @JavascriptInterface
        fun linkGoneSeen() = Linked.goneSeen(applicationContext)

        @JavascriptInterface
        fun background() = Linked.background(applicationContext)

        @JavascriptInterface
        fun setBackground(yes: Boolean) = Linked.setBackground(applicationContext, yes)

        /** Call a computer; `addresses` have a slash between them. */
        @JavascriptInterface
        fun wifiOpen(id: Int, addresses: String, port: Int) = later(id, calls) {
            wifi.open(addresses.split('/'), port)
        }

        /** The page takes the answer from `said/<id>`: it can be long. */
        @JavascriptInterface
        fun wifiAsk(id: Int, content: String) = later(id, calls) {
            said["$id"] = wifi.ask(Base64.decode(content, Base64.DEFAULT))
            "said/$id"
        }

        /** Look for a computer that moved: its address and what it said, or nothing. */
        @JavascriptInterface
        fun wifiFind(id: Int, content: String, port: Int) = later(id, calls) {
            wifi.find(Base64.decode(content, Base64.DEFAULT), port)
                ?.let { (address, words) -> "$address ${Base64.encodeToString(words, Base64.NO_WRAP)}" }.orEmpty()
        }

        @JavascriptInterface
        fun canRead() = words.canRead

        /** The words in a JPEG, as JSON. */
        @JavascriptInterface
        fun readPicture(id: Int, content: String) = later(id, eyes) {
            words.read(Base64.decode(content, Base64.DEFAULT))
        }

        /** On paper, or as a PDF: Android asks which. */
        @JavascriptInterface
        fun print(name: String) = runOnUiThread {
            getSystemService(PrintManager::class.java)
                ?.print(name, page.createPrintDocumentAdapter(name), PrintAttributes.Builder().build())
        }

        @JavascriptInterface
        fun mayNotify() = Build.VERSION.SDK_INT < 33 || may(Manifest.permission.POST_NOTIFICATIONS)

        @JavascriptInterface
        fun askToNotify(id: Int) = runOnUiThread {
            if (Build.VERSION.SDK_INT < 33 || mayNotify()) {
                tell(id, "yes")
            } else {
                notifyAsked = id
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), NOTIFY)
            }
        }

        /** `#rrggbb`, kept for the next start. */
        @JavascriptInterface
        fun paint(color: String) = runOnUiThread {
            if (color.matches(Regex("#[0-9a-fA-F]{6}"))) {
                val asked = Color.parseColor(color)

                looks.edit().putInt(day, asked).apply()
                this@Main.paint(asked)
            }
        }

        @JavascriptInterface
        fun remind(rows: String) = Bell.set(applicationContext, rows)

        @JavascriptInterface
        fun clear(id: String) = Bell.clear(applicationContext, id)

        @JavascriptInterface
        fun answers() = Bell.answers(applicationContext)

        @JavascriptInterface
        fun incoming() = synchronized(this@Main) { come.also { come = "null" } }
    }

    // ---- Files and the camera --------------------------------------------------------------------

    private inner class Asks : WebChromeClient() {
        /** The camera, to scan paper and read codes. */
        override fun onPermissionRequest(request: PermissionRequest) {
            if (request.resources.any { it != PermissionRequest.RESOURCE_VIDEO_CAPTURE }) {
                request.deny()
            } else if (may(Manifest.permission.CAMERA)) {
                request.grant(request.resources)
            } else {
                camera = request
                requestPermissions(arrayOf(Manifest.permission.CAMERA), SCAN)
            }
        }

        override fun onShowFileChooser(view: WebView, then: ValueCallback<Array<Uri>>, ask: FileChooserParams): Boolean {
            chosen?.onReceiveValue(null)
            chosen = then
            wantsPicture = ask.acceptTypes.firstOrNull()?.startsWith("image/") == true
            // The scanner has a camera of its own, and names the kinds of pictures instead.
            wantsCamera = ask.acceptTypes.contentEquals(arrayOf("image/*"))
            wantsSeveral = ask.mode == FileChooserParams.MODE_OPEN_MULTIPLE

            if (wantsCamera && !may(Manifest.permission.CAMERA)
                && packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
                requestPermissions(arrayOf(Manifest.permission.CAMERA), PHOTO)
            } else {
                chooseFiles()
            }

            return true
        }
    }

    private fun chooseFiles() {
        val files = Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType(if (wantsPicture) "image/*" else "*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, wantsSeveral)
        val choose = Intent.createChooser(files, null)
        val photo = Shots.file(this)

        // So that an old one is not taken for a new one.
        photo.delete()

        try {
            if (wantsCamera && may(Manifest.permission.CAMERA) && photo.createNewFile()) {
                val shoot = Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, Shots.PHOTO)
                    .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)

                shoot.clipData = ClipData.newRawUri(null, Shots.PHOTO)
                choose.putExtra(Intent.EXTRA_INITIAL_INTENTS, arrayOf(shoot))
            }
        } catch (_: IOException) {
            // The phone is full: then only pictures that are there already.
        }

        if (!start(choose, FILES)) {
            chosen?.onReceiveValue(null)
            chosen = null
        }
    }

    override fun onRequestPermissionsResult(code: Int, names: Array<String>, results: IntArray) {
        val yes = results.firstOrNull() == PackageManager.PERMISSION_GRANTED

        when (code) {
            NOTIFY -> tell(notifyAsked, if (yes) "yes" else "no")
            PHOTO -> if (chosen != null) chooseFiles()
            SCAN -> {
                camera?.let { if (yes) it.grant(it.resources) else it.deny() }
                camera = null
            }
        }
    }

    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        val found = data?.data.takeIf { result == RESULT_OK }

        when (code) {
            FOLDER -> if (found == null) {
                tell(folderAsked, "left")
            } else {
                later(folderAsked) {
                    val now = Folder.choose(this, found)

                    folder = now ?: folder
                    if (now == null) "no" else "yes"
                }
            }
            LOCK -> proved(result == RESULT_OK)
            SAVE -> {
                val bytes = toSave

                toSave = null

                if (found == null || bytes == null) {
                    tell(saveAsked, "left")
                } else {
                    later(saveAsked) {
                        val out = contentResolver.openOutputStream(found, "wt")
                            ?: throw IOException("the file cannot be written")

                        out.use { it.write(bytes) }
                        "yes"
                    }
                }
            }
            FILES -> {
                val several = data?.clipData
                val all = when {
                    result != RESULT_OK -> emptyList()
                    several != null -> (0 until several.itemCount).mapNotNull { several.getItemAt(it).uri }
                    found != null -> listOf(found)
                    Shots.file(this).length() > 0 -> listOf(Shots.PHOTO)
                    else -> emptyList()
                }

                chosen?.onReceiveValue(if (all.isEmpty()) null else all.toTypedArray())
                chosen = null
            }
        }
    }

    companion object {
        const val OPEN = "dev.aujar.notes.OPEN"

        /** Android keeps this name for the files of apps: it leads nowhere on the web. */
        private const val HOST = "appassets.androidplatform.net"

        /** As in `files.rs`. */
        private const val LARGEST = 100 * 1024 * 1024

        private const val FOLDER = 1
        private const val SAVE = 2
        private const val FILES = 3
        private const val NOTIFY = 4
        private const val SCAN = 5
        private const val PHOTO = 6
        private const val LOCK = 7

        private const val ON = "on"
        private const val AWAY = 30_000L

        private fun answer(code: Int, mime: String, bytes: ByteArray) = WebResourceResponse(mime,
            if (mime.startsWith("text/")) "utf-8" else null, code, if (code == 200) "OK" else "Not Found",
            mapOf("Cache-Control" to "no-store"), bytes.inputStream())

        /** All of it, or null when it is longer than that. */
        private fun InputStream.readUpTo(most: Int): ByteArray? {
            val all = ByteArrayOutputStream()
            val part = ByteArray(64 * 1024)

            while (true) {
                val count = read(part)

                if (count < 0) {
                    return all.toByteArray()
                }

                if (all.size() + count > most) {
                    return null
                }

                all.write(part, 0, count)
            }
        }

        private fun missing() = answer(404, "text/plain", ByteArray(0))

        private fun mime(name: String) = when (name.substringAfterLast('.')) {
            "html" -> "text/html"
            "js" -> "text/javascript"
            "css" -> "text/css"
            "png" -> "image/png"
            "wasm" -> "application/wasm"
            else -> "application/json"
        }
    }
}
