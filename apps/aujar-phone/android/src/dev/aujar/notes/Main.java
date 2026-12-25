package dev.aujar.notes;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.MediaStore;
import android.util.Base64;
import android.view.WindowInsets;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * The page of `web/` in a window, with what a page cannot do itself: the sync folder, saving and
 * sharing, and reminders. The page comes from the app's own files; no address on the web is loaded.
 */
public final class Main extends Activity {
    /** Android keeps this name for the files of apps: it leads nowhere on the web. */
    private static final String HOST = "appassets.androidplatform.net";
    private static final String PAGE = "https://" + HOST + "/";

    private static final int FOLDER = 1;
    private static final int SAVE = 2;
    private static final int FILES = 3;
    private static final int NOTIFY = 4;
    private static final int SCAN = 5;
    private static final int PHOTO = 6;

    /** Writes go one after the other, beside the page. */
    private final ExecutorService work = Executors.newSingleThreadExecutor();
    private WebView page;
    private volatile Folder folder;
    /** What was sent here, until the page takes it. */
    private String come = "null";

    private int folderAsked;
    private int saveAsked;
    private byte[] toSave;
    private int notifyAsked;
    private PermissionRequest camera;
    private ValueCallback<Uri[]> chosen;
    private WebChromeClient.FileChooserParams wanted;

    @Override
    @SuppressLint("SetJavaScriptEnabled")
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        folder = Folder.last(this);

        // After a turn of the system the same intent comes again.
        if (state == null) {
            take(getIntent());
        }

        FrameLayout around = new FrameLayout(this);

        page = new WebView(this);
        page.setBackgroundColor(getColor(R.color.back));
        around.addView(page);

        // From Android 15 on the window goes under the bars and the keyboard.
        if (Build.VERSION.SDK_INT >= 35) {
            around.setOnApplyWindowInsetsListener((view, insets) -> {
                Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()
                        | WindowInsets.Type.ime());

                view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
                return WindowInsets.CONSUMED;
            });
        }

        setContentView(around);

        WebSettings set = page.getSettings();

        set.setJavaScriptEnabled(true);
        set.setDomStorageEnabled(true);
        set.setAllowFileAccess(false);
        set.setAllowContentAccess(false);
        set.setBlockNetworkLoads(true);
        set.setTextZoom(100);
        WebView.setWebContentsDebuggingEnabled((getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0);
        page.setWebViewClient(new Files());
        page.setWebChromeClient(new Asks());
        page.addJavascriptInterface(new Phone(), "AujarPhone");
        page.loadUrl(PAGE);

        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(0, this::back);
        }
    }

    @Override
    protected void onDestroy() {
        work.shutdown();
        page.destroy();
        super.onDestroy();
    }

    @Override
    protected void onPause() {
        super.onPause();
        page.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        page.onResume();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        back();
    }

    private void back() {
        page.evaluateJavascript("window.aujarBack ? aujarBack() : false", went -> {
            if (!"true".equals(went)) {
                moveTaskToBack(true);
            }
        });
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);

        if (take(intent)) {
            page.evaluateJavascript("window.aujarCome && aujarCome()", null);
        }
    }

    private synchronized boolean take(Intent intent) {
        JSONObject sent = new JSONObject();

        try {
            switch (String.valueOf(intent.getAction())) {
                case Intent.ACTION_SEND:
                    String text = intent.getStringExtra(Intent.EXTRA_TEXT);
                    String title = intent.getStringExtra(Intent.EXTRA_SUBJECT);

                    sent.put("text", text == null ? "" : text).put("title", title == null ? "" : title);
                    break;
                case "dev.aujar.notes.NEW":
                    sent.put("text", "").put("title", "");
                    break;
                case "dev.aujar.notes.OPEN":
                    if (intent.getData() == null) {
                        return false;
                    }

                    sent.put("id", intent.getData().getSchemeSpecificPart());
                    break;
                default:
                    return false;
            }
        } catch (JSONException fault) {
            return false;
        }

        come = sent.toString();
        return true;
    }

    // ---- The page's files ------------------------------------------------------------------------

    private static WebResourceResponse answer(int code, String mime, byte[] bytes) {
        Map<String, String> head = Collections.singletonMap("Cache-Control", "no-store");
        String said = code == 200 ? "OK" : "Not Found";

        return new WebResourceResponse(mime, mime.startsWith("text/") ? "utf-8" : null, code, said, head,
                new ByteArrayInputStream(bytes));
    }

    private static WebResourceResponse missing() {
        return answer(404, "text/plain", new byte[0]);
    }

    private static String mime(String name) {
        switch (name.substring(name.lastIndexOf('.') + 1)) {
            case "html":
                return "text/html";
            case "js":
                return "text/javascript";
            case "css":
                return "text/css";
            case "png":
                return "image/png";
            case "wasm":
                return "application/wasm";
            default:
                return "application/json";
        }
    }

    private final class Files extends WebViewClient {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            Uri address = request.getUrl();
            String path = address.getPath() == null ? "" : address.getPath().substring(1);

            // Everything else is on the web, and stays there.
            if (!HOST.equals(address.getHost())) {
                return missing();
            }

            Folder from = folder;

            try {
                if (path.startsWith("folder/")) {
                    byte[] bytes = from == null ? null : from.read(path.substring("folder/".length()));

                    return bytes == null ? missing() : answer(200, "application/octet-stream", bytes);
                }

                if (path.startsWith("folder-list/")) {
                    String name = path.substring("folder-list/".length());

                    if (from == null || !name.equals("devices") && !name.equals("objects")) {
                        return missing();
                    }

                    JSONArray rows = new JSONArray();

                    for (Folder.Item item : from.look(name).values()) {
                        rows.put(new JSONArray().put(item.name).put(item.size).put(item.changed));
                    }

                    return answer(200, "application/json", rows.toString().getBytes(StandardCharsets.UTF_8));
                }

                String name = path.isEmpty() ? "index.html" : path;

                try (InputStream in = getAssets().open(name)) {
                    return answer(200, mime(name), Folder.all(in));
                }
            } catch (IOException fault) {
                return missing();
            }
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri address = request.getUrl();

            if (HOST.equals(address.getHost())) {
                return false;
            }

            String kind = String.valueOf(address.getScheme());

            // A link in a note opens in the browser, when it was tapped.
            if (request.hasGesture() && (kind.equals("https") || kind.equals("http") || kind.equals("mailto")
                    || kind.equals("tel"))) {
                String action = kind.equals("tel") ? Intent.ACTION_DIAL
                        : kind.equals("mailto") ? Intent.ACTION_SENDTO : Intent.ACTION_VIEW;

                start(new Intent(action, address));
            }

            return true;
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            // Android took its memory: begin again. What was written is kept.
            recreate();
            return true;
        }
    }

    private boolean start(Intent intent) {
        try {
            startActivity(intent);
            return true;
        } catch (ActivityNotFoundException none) {
            return false;
        }
    }

    private boolean start(Intent intent, int code) {
        try {
            startActivityForResult(intent, code);
            return true;
        } catch (ActivityNotFoundException none) {
            return false;
        }
    }

    // ---- What the page asks for ------------------------------------------------------------------

    /** Tell the page how `id` went. */
    private void tell(int id, String value, String fault) {
        String said = "aujarAnswer(" + id + "," + JSONObject.quote(value) + ","
                + (fault == null ? "null" : JSONObject.quote(fault)) + ")";

        runOnUiThread(() -> page.evaluateJavascript(said, null));
    }

    private static String about(Throwable fault) {
        Throwable first = fault.getCause() == null ? fault : fault.getCause();

        return first.getMessage() == null ? "it did not work" : first.getMessage();
    }

    private final class Phone {
        @JavascriptInterface
        public boolean hasFolder() {
            return folder != null;
        }

        @JavascriptInterface
        public void pickFolder(int id) {
            runOnUiThread(() -> {
                folderAsked = id;

                if (!start(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), FOLDER)) {
                    tell(id, "", "This phone has no app to choose folders with");
                }
            });
        }

        @JavascriptInterface
        public void forgetFolder() {
            folder = null;
            Folder.forget(Main.this);
        }

        @JavascriptInterface
        public void write(int id, String path, String content) {
            work.execute(() -> {
                try {
                    Folder to = folder;

                    if (to == null) {
                        throw new IOException("Choose the sync folder again");
                    }

                    to.write(path, Base64.decode(content, Base64.DEFAULT));
                    tell(id, "", null);
                } catch (IOException | IllegalArgumentException fault) {
                    tell(id, "", about(fault));
                }
            });
        }

        @JavascriptInterface
        public void save(int id, String name, String mime, String content) {
            byte[] bytes = Base64.decode(content, Base64.DEFAULT);

            runOnUiThread(() -> {
                saveAsked = id;
                toSave = bytes;

                Intent ask = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                        .setType(mime).putExtra(Intent.EXTRA_TITLE, name);

                if (!start(ask, SAVE)) {
                    toSave = null;
                    tell(id, "", "This phone has no app to save files with");
                }
            });
        }

        @JavascriptInterface
        public void share(String title, String text) {
            Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title)
                    .putExtra(Intent.EXTRA_TEXT, text);

            runOnUiThread(() -> start(Intent.createChooser(send, null)));
        }

        @JavascriptInterface
        public boolean mayNotify() {
            return Build.VERSION.SDK_INT < 33
                    || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
        }

        @JavascriptInterface
        public void askToNotify(int id) {
            runOnUiThread(() -> {
                if (mayNotify()) {
                    tell(id, "yes", null);
                    return;
                }

                notifyAsked = id;
                requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, NOTIFY);
            });
        }

        @JavascriptInterface
        public void remind(String rows) {
            Bell.set(getApplicationContext(), rows);
        }

        @JavascriptInterface
        public void clear(String id) {
            Bell.clear(getApplicationContext(), id);
        }

        @JavascriptInterface
        public String answers() {
            return Bell.answers(getApplicationContext());
        }

        @JavascriptInterface
        public String incoming() {
            synchronized (Main.this) {
                String sent = come;

                come = "null";
                return sent;
            }
        }
    }

    // ---- Files and the camera --------------------------------------------------------------------

    private boolean mayPhoto() {
        return checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED;
    }

    private final class Asks extends WebChromeClient {
        /** The camera, to read the code of a computer. */
        @Override
        public void onPermissionRequest(PermissionRequest request) {
            for (String what : request.getResources()) {
                if (!PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(what)) {
                    request.deny();
                    return;
                }
            }

            if (mayPhoto()) {
                request.grant(request.getResources());
            } else {
                camera = request;
                requestPermissions(new String[] {Manifest.permission.CAMERA}, SCAN);
            }
        }

        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> then, FileChooserParams ask) {
            if (chosen != null) {
                chosen.onReceiveValue(null);
            }

            chosen = then;
            wanted = ask;

            if (isPicture() && !mayPhoto()
                    && getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
                requestPermissions(new String[] {Manifest.permission.CAMERA}, PHOTO);
            } else {
                chooseFiles();
            }

            return true;
        }
    }

    private boolean isPicture() {
        String[] kinds = wanted.getAcceptTypes();

        return kinds.length > 0 && kinds[0].startsWith("image/");
    }

    private void chooseFiles() {
        Intent files = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(isPicture() ? "image/*" : "*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE,
                        wanted.getMode() == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE);
        Intent choose = Intent.createChooser(files, null);
        File photo = Shots.file(this);

        // So that an old one is not taken for a new one.
        photo.delete();

        try {
            if (isPicture() && mayPhoto() && photo.createNewFile()) {
                Intent shoot = new Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, Shots.PHOTO)
                        .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);

                shoot.setClipData(ClipData.newRawUri(null, Shots.PHOTO));
                choose.putExtra(Intent.EXTRA_INITIAL_INTENTS, new Intent[] {shoot});
            }
        } catch (IOException full) {
            // Then only pictures that are there already.
        }

        if (!start(choose, FILES)) {
            chosen.onReceiveValue(null);
            chosen = null;
        }
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        boolean yes = results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED;

        if (code == NOTIFY) {
            tell(notifyAsked, yes ? "yes" : "no", null);
        } else if (code == PHOTO && chosen != null) {
            chooseFiles();
        } else if (code == SCAN && camera != null) {
            if (yes) {
                camera.grant(camera.getResources());
            } else {
                camera.deny();
            }

            camera = null;
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        Uri found = result == RESULT_OK && data != null ? data.getData() : null;

        if (code == FOLDER) {
            if (found == null) {
                tell(folderAsked, "left", null);
                return;
            }

            work.execute(() -> {
                try {
                    Folder chosen = Folder.choose(this, found);

                    if (chosen != null) {
                        folder = chosen;
                    }

                    tell(folderAsked, chosen == null ? "no" : "yes", null);
                } catch (IOException | SecurityException fault) {
                    tell(folderAsked, "", about(fault));
                }
            });
        } else if (code == SAVE) {
            byte[] bytes = toSave;

            toSave = null;

            if (found == null || bytes == null) {
                tell(saveAsked, "left", null);
                return;
            }

            work.execute(() -> {
                try (OutputStream out = getContentResolver().openOutputStream(found, "wt")) {
                    if (out == null) {
                        throw new IOException("the file cannot be written");
                    }

                    out.write(bytes);
                    tell(saveAsked, "yes", null);
                } catch (IOException | RuntimeException fault) {
                    tell(saveAsked, "", about(fault));
                }
            });
        } else if (code == FILES && chosen != null) {
            List<Uri> all = new ArrayList<>();

            if (result == RESULT_OK) {
                ClipData several = data == null ? null : data.getClipData();

                if (several != null) {
                    for (int at = 0; at < several.getItemCount(); at++) {
                        all.add(several.getItemAt(at).getUri());
                    }
                } else if (found != null) {
                    all.add(found);
                } else if (Shots.file(this).length() > 0) {
                    all.add(Shots.PHOTO);
                }
            }

            chosen.onReceiveValue(all.isEmpty() ? null : all.toArray(new Uri[0]));
            chosen = null;
        }
    }
}
