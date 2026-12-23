package dev.lumo;

import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import java.io.*;
import java.util.ArrayList;
import java.util.zip.*;

/** Read only the tree explicitly selected through Android's system picker. */
final class FolderZip {
  private final ContentResolver resolver;
  private final Uri tree;
  private final Link link;
  private final byte[] buffer = new byte[128 * 1024];
  private int count;
  private long bytes;

  interface Update {
    void report(int count, long bytes) throws IOException;
  }

  private final Update update;
  private long last;

  FolderZip(ContentResolver resolver, Uri tree, Link link, Update update) {
    this.resolver = resolver;
    this.tree = tree;
    this.link = link;
    this.update = update;
  }

  private static String safe(String value) throws IOException {
    if (value == null
        || value.isEmpty()
        || value.contains("/")
        || value.contains("\\")
        || value.contains(":")
        || value.equals(".")
        || value.equals("..")
        || value.indexOf('\0') >= 0) throw new IOException("Nieprawidłowa nazwa w folderze");
    return value;
  }

  private Uri doc(String id) {
    return DocumentsContract.buildDocumentUriUsingTree(tree, id);
  }

  private static class Node {
    final String id, name;
    final boolean directory;

    Node(Cursor c) throws IOException {
      id = c.getString(0);
      name = safe(c.getString(1));
      directory = Document.MIME_TYPE_DIR.equals(c.getString(2));
    }
  }

  private void walk(ZipOutputStream zip, String parent, String dir, int depth) throws IOException {
    if (depth > 64) throw new IOException("Zbyt wiele poziomów folderu");
    zip.putNextEntry(new ZipEntry(dir + "/"));
    zip.closeEntry();
    ArrayList<Node> nodes = new ArrayList<>();
    try (Cursor c =
        resolver.query(
            DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent),
            new String[] {
              Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE
            },
            null,
            null,
            null)) {
      if (c == null || c.getExtras().getBoolean(DocumentsContract.EXTRA_LOADING, false))
        throw new IOException("Folder nie jest dostępny lokalnie");
      while (c.moveToNext()) {
        if (++count >= 50000) throw new IOException("Ponad 50 000 elementów");
        nodes.add(new Node(c));
      }
    }
    for (Node n : nodes) {
      String name = dir + "/" + n.name;
      if (n.directory) {
        walk(zip, n.id, name, depth + 1);
        continue;
      }
      zip.putNextEntry(new ZipEntry(name));
      try (InputStream in = resolver.openInputStream(doc(n.id))) {
        if (in == null) throw new FileNotFoundException(name);
        int size;
        while ((size = in.read(buffer)) != -1) {
          bytes += size;
          if (bytes > Link.LIMIT) throw new IOException("Folder przekracza 64 GiB");
          zip.write(buffer, 0, size);
          long now = System.nanoTime();
          if (now - last > 250000000L) {
            update.report(count, bytes);
            last = now;
          }
        }
      }
      zip.closeEntry();
    }
  }

  String create(File file) throws IOException {
    String base = DocumentsContract.getTreeDocumentId(tree), name;
    try (Cursor c =
        resolver.query(doc(base), new String[] {Document.COLUMN_DISPLAY_NAME}, null, null, null)) {
      if (c == null || !c.moveToFirst()) throw new IOException("Brak dostępu do folderu");
      name = safe(c.getString(0));
    }
    try (ZipOutputStream zip =
        new ZipOutputStream(new BufferedOutputStream(new FileOutputStream(file), 128 * 1024))) {
      zip.setLevel(0);
      walk(zip, base, name, 0);
    }
    if (file.length() > Link.LIMIT) throw new IOException("ZIP przekracza 64 GiB");
    return name + ".zip";
  }
}
