package dev.aujar.notes;

import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.UriPermission;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import java.io.ByteArrayOutputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.HashMap;
import java.util.Map;
import java.util.regex.Pattern;

/** The sync folder, as the user chose it: `key`, and the files in `devices` and `objects`. */
final class Folder {
    private static final String NAME = "Aujar Sync";
    private static final String BYTES = "application/octet-stream";
    /** The page cannot ask for anything else. */
    private static final Pattern PATH = Pattern.compile("key|(devices|objects)/[A-Za-z0-9]{1,128}");

    static final class Item {
        final String id;
        final String name;
        final String mime;
        final long size;
        final long changed;

        Item(String id, String name, String mime, long size, long changed) {
            this.id = id;
            this.name = name;
            this.mime = mime;
            this.size = size;
            this.changed = changed;
        }

        boolean isFolder() {
            return Document.MIME_TYPE_DIR.equals(mime);
        }
    }

    private final ContentResolver files;
    private final Uri tree;
    private final String root;
    /** What was in a folder when it was last looked at. */
    private final Map<String, Map<String, Item>> known = new HashMap<>();

    private Folder(Context context, Uri tree, String root) {
        this.files = context.getContentResolver();
        this.tree = tree;
        this.root = root;
    }

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences("folder", Context.MODE_PRIVATE);
    }

    /** The one from the last time; `null` when there is none, or it may not be used any more. */
    static Folder last(Context context) {
        String tree = kept(context).getString("tree", null);
        String root = kept(context).getString("root", null);

        if (tree == null || root == null) {
            return null;
        }

        for (UriPermission may : context.getContentResolver().getPersistedUriPermissions()) {
            if (may.getUri().toString().equals(tree) && may.isReadPermission() && may.isWritePermission()) {
                return new Folder(context, may.getUri(), root);
            }
        }

        return null;
    }

    /** `null` when the sync folder is not the chosen one, nor in it. */
    static Folder choose(Context context, Uri tree) throws IOException {
        Folder folder = new Folder(context, tree, DocumentsContract.getTreeDocumentId(tree));
        Map<String, Item> inside = folder.list(folder.root);

        if (!inside.containsKey("key")) {
            Item named = inside.get(NAME);

            if (named == null || !named.isFolder()) {
                return null;
            }

            folder = new Folder(context, tree, named.id);

            if (!folder.list(folder.root).containsKey("key")) {
                return null;
            }
        }

        forget(context);
        context.getContentResolver().takePersistableUriPermission(tree,
                Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        kept(context).edit().putString("tree", tree.toString()).putString("root", folder.root).apply();
        return folder;
    }

    static void forget(Context context) {
        kept(context).edit().clear().apply();

        for (UriPermission may : context.getContentResolver().getPersistedUriPermissions()) {
            context.getContentResolver().releasePersistableUriPermission(may.getUri(),
                    Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        }
    }

    private Map<String, Item> list(String id) throws IOException {
        Uri inside = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id);
        String[] wanted = {Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED};
        Map<String, Item> found = new HashMap<>();

        try (Cursor rows = files.query(inside, wanted, null, null, null)) {
            if (rows == null) {
                throw new IOException("the folder cannot be read");
            }

            while (rows.moveToNext()) {
                Item item = new Item(rows.getString(0), rows.getString(1), rows.getString(2), rows.getLong(3),
                        rows.getLong(4));

                found.put(item.name, item);
            }
        } catch (RuntimeException fault) {
            // The provider of the files is gone, or the permission was taken back.
            throw new IOException(fault);
        }

        return found;
    }

    /** The files in `devices` or `objects`, as they are now. */
    synchronized Map<String, Item> look(String name) throws IOException {
        Item folder = name.isEmpty() ? null : list(root).get(name);
        Map<String, Item> found = name.isEmpty() ? list(root) : folder == null ? new HashMap<>() : list(folder.id);

        known.put(name, found);
        return found;
    }

    private Item find(String path) throws IOException {
        if (!PATH.matcher(path).matches()) {
            throw new IOException("no such file");
        }

        int cut = path.indexOf('/');
        String folder = cut < 0 ? "" : path.substring(0, cut);
        String name = path.substring(cut + 1);
        Map<String, Item> inside = known.get(folder);
        Item item = inside == null ? null : inside.get(name);

        return item != null ? item : look(folder).get(name);
    }

    /** `null` when it is not there. */
    synchronized byte[] read(String path) throws IOException {
        Item item = find(path);

        if (item == null) {
            return null;
        }

        try (InputStream in = files.openInputStream(DocumentsContract.buildDocumentUriUsingTree(tree, item.id))) {
            return in == null ? null : all(in);
        } catch (FileNotFoundException gone) {
            known.clear();
            return null;
        } catch (RuntimeException fault) {
            throw new IOException(fault);
        }
    }

    synchronized void write(String path, byte[] bytes) throws IOException {
        Item item = find(path);

        try {
            Uri file;

            if (item != null) {
                file = DocumentsContract.buildDocumentUriUsingTree(tree, item.id);
            } else {
                int cut = path.indexOf('/');

                // The key is only ever made by a computer.
                if (cut < 0) {
                    throw new IOException("not written");
                }

                file = DocumentsContract.createDocument(files, folder(path.substring(0, cut)), BYTES,
                        path.substring(cut + 1));
                known.remove(path.substring(0, cut));
            }

            if (file == null) {
                throw new IOException("the file cannot be made");
            }

            try (OutputStream out = files.openOutputStream(file, "wt")) {
                if (out == null) {
                    throw new IOException("the file cannot be written");
                }

                out.write(bytes);
            }
        } catch (RuntimeException fault) {
            throw new IOException(fault);
        }
    }

    private Uri folder(String name) throws IOException {
        Item folder = list(root).get(name);

        return folder != null ? DocumentsContract.buildDocumentUriUsingTree(tree, folder.id)
                : DocumentsContract.createDocument(files, DocumentsContract.buildDocumentUriUsingTree(tree, root),
                        Document.MIME_TYPE_DIR, name);
    }

    static byte[] all(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] part = new byte[64 * 1024];

        for (int count = in.read(part); count >= 0; count = in.read(part)) {
            out.write(part, 0, count);
        }

        return out.toByteArray();
    }
}
