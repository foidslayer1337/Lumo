package dev.lumo;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.database.Cursor;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.*;
import android.provider.*;
import android.view.*;
import android.webkit.MimeTypeMap;
import android.widget.*;
import java.io.*;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.*;

public final class MainActivity extends Activity {
  private static final int BG = 0xff101218,
      CARD = 0xff1a1d26,
      SOFT = 0xff282c38,
      TEXT = 0xfff3f5fa,
      MUTED = 0xffa4acbf,
      GREEN = 0xff88f3c6,
      VIOLET = 0xffb6a8ff,
      RED = 0xffffa69e;
  private static final int CAMERA = 10, SCAN = 11, FILES = 12, TREE = 13;
  private final ScheduledExecutorService io = Executors.newSingleThreadScheduledExecutor();
  private final Handler ui = new Handler(Looper.getMainLooper());
  private volatile Link session;
  private volatile boolean connected, visible;
  private boolean busy;
  private LinearLayout body, queue, log, sharedPanel;
  private final ArrayList<Uri> shared = new ArrayList<>();
  private TextView status, progressText;
  private ProgressBar bar;
  private Button choose, chooseTree;
  private LinearLayout resumePanel;
  private volatile Upload pendingUp;
  private volatile Download pendingDown;
  private long lastKeepAlive;
  private volatile boolean destroyed;

  private static final class Upload {
    final String server, name;
    final byte[] key = new byte[24];
    final long length;
    final Uri uri;
    final File zip;

    Upload(Link link, String name, long length, Uri uri, File zip) {
      this.server = link.identity;
      this.uri = uri;
      this.name = name;
      this.length = length;
      this.zip = zip;
      new java.security.SecureRandom().nextBytes(key);
    }

    void discard() {
      if (zip != null) zip.delete();
    }
  }

  private static final class Download {
    final String server;
    final Uri uri;
    final Link.Entry entry;

    Download(Link link, Uri uri, Link.Entry entry) {
      this.server = link.identity;
      this.uri = uri;
      this.entry = entry;
    }

    boolean matches(Link link, Link.Entry other) {
      return server.equals(link.identity)
          && entry.id == other.id
          && entry.size == other.size
          && entry.name.equals(other.name);
    }
  }

  private String listKey = "";
  private List<Link.Entry> entries = Collections.emptyList();
  private final ArrayList<String> history = new ArrayList<>();

  private int dp(int value) {
    return Math.round(value * getResources().getDisplayMetrics().density);
  }

  private GradientDrawable shape(int color, int radius) {
    GradientDrawable g = new GradientDrawable();
    g.setColor(color);
    g.setCornerRadius(dp(radius));
    return g;
  }

  private LinearLayout block(LinearLayout parent, int top) {
    LinearLayout l = new LinearLayout(this);
    l.setOrientation(LinearLayout.VERTICAL);
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
    lp.topMargin = dp(top);
    parent.addView(l, lp);
    return l;
  }

  private LinearLayout card(LinearLayout parent, int top) {
    LinearLayout l = block(parent, top);
    l.setBackground(shape(CARD, 23));
    int d = dp(19);
    l.setPadding(d, d, d, d);
    return l;
  }

  private TextView label(
      LinearLayout parent, String text, int size, int color, int top, boolean bold) {
    TextView t = new TextView(this);
    t.setText(text);
    t.setTextColor(color);
    t.setTextSize(size);
    t.setTypeface(Typeface.create("sans-serif", bold ? Typeface.BOLD : Typeface.NORMAL));
    t.setLineSpacing(dp(2), 1);
    t.setPadding(0, dp(top), 0, 0);
    parent.addView(t, new LinearLayout.LayoutParams(-1, -2));
    return t;
  }

  private Button button(LinearLayout parent, String text, int color, int top, Runnable action) {
    Button b = new Button(this);
    b.setAllCaps(false);
    b.setText(text);
    b.setTextSize(15);
    b.setTypeface(Typeface.DEFAULT_BOLD);
    b.setTextColor(color == GREEN ? BG : TEXT);
    b.setBackground(
        new android.graphics.drawable.RippleDrawable(
            ColorStateList.valueOf(0x33ffffff), shape(color, 15), null));
    b.setOnClickListener(v -> action.run());
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, dp(54));
    lp.topMargin = dp(top);
    parent.addView(b, lp);
    return b;
  }

  @Override
  public void onCreate(Bundle b) {
    super.onCreate(b);
    ScrollView root = new ScrollView(this);
    root.setBackgroundColor(BG);
    root.setOnApplyWindowInsetsListener(
        (v, i) -> {
          v.setPadding(
              i.getSystemWindowInsetLeft(), i.getSystemWindowInsetTop(),
              i.getSystemWindowInsetRight(), i.getSystemWindowInsetBottom());
          return i;
        });
    body = new LinearLayout(this);
    body.setOrientation(LinearLayout.VERTICAL);
    body.setPadding(dp(22), dp(20), dp(22), dp(30));
    root.addView(body);
    setContentView(root);
    readShare(getIntent());
    home("");
    io.scheduleWithFixedDelay(
        () -> {
          Link link = session;
          if (link == null || !connected || !visible) return;
          try {
            List<Link.Entry> files = link.list();
            ui.post(
                () -> {
                  if (session == link && !busy) renderList(files);
                });
          } catch (Exception e) {
            fail(link, "Połączenie zakończone. Zeskanuj nowy kod.");
          }
        },
        1,
        2,
        TimeUnit.SECONDS);
  }

  @Override
  protected void onNewIntent(Intent intent) {
    super.onNewIntent(intent);
    if (busy) {
      Toast.makeText(this, "Trwa transfer. Spróbuj za chwilę.", Toast.LENGTH_SHORT).show();
      return;
    }
    readShare(intent);
    renderShared();
  }

  private void readShare(Intent intent) {
    String action = intent.getAction();
    if (!Intent.ACTION_SEND.equals(action) && !Intent.ACTION_SEND_MULTIPLE.equals(action)) return;
    ArrayList<Uri> incoming = new ArrayList<>();
    try {
      ClipData clip = intent.getClipData();
      if (clip != null) {
        for (int i = 0; i < clip.getItemCount() && i < 101; i++)
          incoming.add(clip.getItemAt(i).getUri());
      } else if (Intent.ACTION_SEND.equals(action)) {
        incoming.add(intent.getParcelableExtra(Intent.EXTRA_STREAM));
      } else {
        ArrayList<Uri> items = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
        if (items != null) incoming.addAll(items);
      }
      if (incoming.size() > 100) {
        Toast.makeText(this, "Wybierz do 100 plików.", Toast.LENGTH_SHORT).show();
        return;
      }
      incoming.removeIf(
          u ->
              u == null
                  || !"content".equals(u.getScheme())
                  || checkUriPermission(
                          u,
                          android.os.Process.myPid(),
                          android.os.Process.myUid(),
                          Intent.FLAG_GRANT_READ_URI_PERMISSION)
                      != PackageManager.PERMISSION_GRANTED);
    } catch (RuntimeException malformed) {
      incoming.clear();
    }
    if (incoming.isEmpty()) {
      Toast.makeText(this, "Wybierz plik lub zdjęcie do udostępnienia.", Toast.LENGTH_SHORT).show();
      return;
    }
    shared.clear();
    shared.addAll(incoming);
  }

  private void renderShared() {
    if (sharedPanel == null) return;
    sharedPanel.removeAllViews();
    if (shared.isEmpty()) return;
    LinearLayout box = card(sharedPanel, 14);
    label(box, "Udostępnione pliki (" + shared.size() + ")", 17, TEXT, 0, true);
    if (connected) {
      button(
          box,
          "Wyślij na ten komputer",
          GREEN,
          10,
          () -> {
            if (busy) return;
            ArrayList<Uri> files = new ArrayList<>(shared);
            shared.clear();
            renderShared();
            run(
                link -> {
                  for (Uri u : files) upload(link, u);
                });
          });
    } else label(box, "Połącz się, żeby je wysłać.", 14, MUTED, 4, false);
    button(
        box,
        "Usuń z kolejki",
        SOFT,
        8,
        () -> {
          shared.clear();
          renderShared();
        });
  }

  private void header(String state, int color) {
    body.removeAllViews();
    LinearLayout line = block(body, 0);
    line.setOrientation(LinearLayout.HORIZONTAL);
    line.setGravity(Gravity.CENTER_VERTICAL);
    ImageView mark = new ImageView(this);
    mark.setImageResource(R.drawable.icon);
    line.addView(mark, dp(41), dp(41));
    TextView brand = label(line, "  Lumo", 24, TEXT, 0, true);
    brand.setLetterSpacing(-0.04f);
    brand.setLayoutParams(new LinearLayout.LayoutParams(0, -2, 1));
    status = label(line, state, 13, color, 0, true);
    status.setLayoutParams(new LinearLayout.LayoutParams(-2, -2));
    sharedPanel = block(body, 0);
    renderShared();
  }

  private void home(String message) {
    home(message, null);
  }

  private void home(String message, String retryCode) {
    connected = false;
    busy = false;
    listKey = "";
    entries = Collections.emptyList();
    session = null;
    getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    header("Rozłączono", MUTED);
    LinearLayout hero = card(body, 26);
    View art =
        new View(this) {
          @Override
          protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            c.translate(w / 2f, h / 2f);
            float density = getResources().getDisplayMetrics().density;
            c.scale(density, density);
            Paint p = new Paint(1);
            p.setStyle(Paint.Style.STROKE);
            for (int r : new int[] {45, 61, 77}) {
              p.setColor(0x223fc8a0);
              p.setStrokeWidth(1);
              c.drawCircle(0, 0, r, p);
            }
            p.setStyle(Paint.Style.FILL);
            p.setColor(VIOLET);
            c.drawCircle(-62, -29, 4, p);
            p.setColor(GREEN);
            c.drawCircle(59, 34, 4, p);
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(3.2f);
            p.setStrokeCap(Paint.Cap.ROUND);
            for (int i = 0; i < 4; i++) {
              c.drawLine(-28, -28, -28, -15, p);
              c.drawLine(-28, -28, -15, -28, p);
              c.rotate(90);
            }
            p.setColor(VIOLET);
            c.drawLine(-19, 0, 19, 0, p);
          }
        };
    if (message.isEmpty()) hero.addView(art, -1, dp(158));
    label(hero, "Połącz z komputerem", 23, TEXT, 8, true).setGravity(Gravity.CENTER);
    label(
            hero,
            message.isEmpty()
                ? "Zeskanuj kod z Lumo na PC. Komputer może być połączony z routerem kablem"
                      + " Ethernet."
                : message,
            15,
            message.isEmpty() ? MUTED : RED,
            8,
            false)
        .setGravity(Gravity.CENTER);
    if (retryCode != null) button(hero, "Spróbuj ponownie", GREEN, 20, () -> connect(retryCode));
    button(hero, "Skanuj kod QR", retryCode == null ? GREEN : SOFT, 14, this::scan);
    TextView paste = label(hero, "Wklej kod połączenia", 14, VIOLET, 16, true);
    paste.setGravity(Gravity.CENTER);
    paste.setOnClickListener(v -> paste());
    label(body, "Jak chcesz się połączyć?", 19, TEXT, 26, true);
    label(body, "Wi-Fi / Ethernet", 16, GREEN, 16, true);
    label(
        body,
        "Połącz telefon z Wi-Fi tego samego routera co komputer. Na PC wybierz „Wi-Fi / Ethernet”.",
        15,
        MUTED,
        4,
        false);
    button(body, "Ustawienia Wi-Fi", SOFT, 12, () -> openSettings(Settings.ACTION_WIFI_SETTINGS));
    label(body, "Kabel USB", 16, VIOLET, 16, true);
    label(
        body,
        "Podłącz kabel do transmisji danych. Włącz tethering USB i wybierz nowy adres na PC.",
        15,
        MUTED,
        4,
        false);
    button(
        body, "Ustawienia sieci", SOFT, 12, () -> openSettings(Settings.ACTION_WIRELESS_SETTINGS));
  }

  private void openSettings(String action) {
    try {
      startActivity(new Intent(action));
    } catch (ActivityNotFoundException e) {
      startActivity(new Intent(Settings.ACTION_SETTINGS));
    }
  }

  private void paste() {
    EditText t = new EditText(this);
    t.setHint("LUMO2|…");
    t.setSingleLine(true);
    t.setTextSize(15);
    t.setInputType(
        android.text.InputType.TYPE_CLASS_TEXT
            | android.text.InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
            | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
    new AlertDialog.Builder(this)
        .setTitle("Kod połączenia")
        .setMessage("Wklej pełny kod skopiowany z Lumo na swoim PC.")
        .setView(t)
        .setPositiveButton("Połącz", (d, w) -> connect(t.getText().toString()))
        .setNegativeButton("Anuluj", null)
        .show();
  }

  private void scan() {
    if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED)
      requestPermissions(new String[] {Manifest.permission.CAMERA}, CAMERA);
    else startActivityForResult(new Intent(this, ScanActivity.class), SCAN);
  }

  @Override
  public void onRequestPermissionsResult(int code, String[] p, int[] r) {
    super.onRequestPermissionsResult(code, p, r);
    if (code == CAMERA && r.length > 0 && r[0] == PackageManager.PERMISSION_GRANTED) scan();
    else home("Aparat jest wyłączony. Możesz wkleić kod z komputera.");
  }

  @Override
  protected void onActivityResult(int code, int result, Intent data) {
    super.onActivityResult(code, result, data);
    if (result != RESULT_OK || data == null) return;
    if (code == SCAN) {
      connect(data.getStringExtra("code"));
      return;
    }
    if (code == TREE && data.getData() != null && connected && !busy) {
      Uri uri = data.getData();
      run(link -> archive(link, uri));
      return;
    }
    if (code != FILES || !connected || busy) return;
    ArrayList<Uri> uris = new ArrayList<>();
    if (data.getClipData() != null) {
      ClipData clip = data.getClipData();
      for (int i = 0; i < clip.getItemCount(); i++) uris.add(clip.getItemAt(i).getUri());
    } else if (data.getData() != null) uris.add(data.getData());
    if (!uris.isEmpty())
      run(
          link -> {
            for (Uri u : uris) upload(link, u);
          });
  }

  private void connect(String code) {
    if (session != null || code == null) return;
    Link link = new Link();
    session = link;
    header("Łączenie…", VIOLET);
    label(body, "Łączenie z komputerem…", 22, TEXT, 38, true);
    button(body, "Anuluj", SOFT, 20, this::disconnect);
    io.execute(
        () -> {
          try {
            link.open(code, Build.MODEL);
            ui.post(
                () -> {
                  if (session == link) online(link.address);
                });
          } catch (Exception e) {
            String problem = link.connectionProblem();
            String retry = link.canRetry() ? code : null;
            link.close();
            ui.post(
                () -> {
                  if (session == link) home(problem, retry);
                });
          }
        });
  }

  private void online(String host) {
    connected = true;
    header("●  Połączono", GREEN);
    label(body, "Twój komputer", 25, TEXT, 26, true);
    label(body, host + "   ·   TLS", 14, MUTED, 3, false);
    resumePanel = block(body, 0);
    refreshResume();
    LinearLayout panel = card(body, 18);
    label(panel, "Z telefonu", 18, TEXT, 0, true);
    choose =
        button(
            panel,
            "Wybierz pliki",
            GREEN,
            14,
            () -> {
              Intent i =
                  new Intent(Intent.ACTION_OPEN_DOCUMENT)
                      .setType("*/*")
                      .addCategory(Intent.CATEGORY_OPENABLE);
              i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
              startActivityForResult(i, FILES);
            });
    chooseTree =
        button(
            panel,
            "Wyślij folder jako ZIP",
            SOFT,
            10,
            () -> {
              try {
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), TREE);
              } catch (ActivityNotFoundException e) {
                Toast.makeText(this, "Brak systemowego wyboru folderów.", Toast.LENGTH_LONG).show();
              }
            });
    progressText = label(panel, "", 14, MUTED, 10, false);
    bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
    bar.setMax(1000);
    bar.setProgressTintList(ColorStateList.valueOf(GREEN));
    panel.addView(bar, -1, dp(18));
    bar.setVisibility(View.GONE);
    progressText.setVisibility(View.GONE);
    label(body, "Z komputera", 19, TEXT, 22, true);
    label(body, "Pliki trafią do Pobrane / Lumo", 14, MUTED, 3, false);
    queue = block(body, 12);
    renderList(Collections.emptyList());
    button(body, "Rozłącz", SOFT, 20, this::disconnect);
    log = block(body, 10);
    showHistory();
  }

  private void refreshResume() {
    resumePanel.removeAllViews();
    if (busy || session == null) return;
    Upload up = pendingUp;
    if (up != null && up.server.equals(session.identity)) {
      LinearLayout box = card(resumePanel, 14);
      label(box, "Przerwana wysyłka", 16, VIOLET, 0, true);
      label(box, up.name + " · " + bytes(up.length), 14, TEXT, 4, false);
      button(box, "Wznów wysyłkę", GREEN, 10, () -> run(link -> send(link, up)));
      button(
          box,
          "Pomiń",
          SOFT,
          8,
          () -> {
            up.discard();
            pendingUp = null;
            refreshResume();
          });
    }
    Download down = pendingDown;
    if (down != null) {
      LinearLayout box = card(resumePanel, 14);
      label(box, "Przerwany odbiór", 16, VIOLET, 0, true);
      label(box, down.entry.name, 14, TEXT, 4, false);
      if (down.server.equals(session.identity))
        button(box, "Wznów odbiór", GREEN, 10, () -> run(link -> download(link, down.entry)));
      button(
          box,
          "Usuń fragment z telefonu",
          SOFT,
          8,
          () -> {
            discardDownload();
            refreshResume();
          });
    }
  }

  private void disconnect() {
    Link old = session;
    session = null;
    if (old != null) new Thread(old::close).start();
    home("");
  }

  private void fail(Link link, String message) {
    link.close();
    ui.post(
        () -> {
          if (session == link) home(message);
        });
  }

  private void renderList(List<Link.Entry> files) {
    StringBuilder k = new StringBuilder(busy ? "B" : "I");
    for (Link.Entry f : files) k.append('/').append(f.id);
    if (listKey.equals(k.toString())) return;
    listKey = k.toString();
    entries = files;
    queue.removeAllViews();
    if (files.isEmpty())
      label(card(queue, 0), "Przeciągnij pliki do okna Lumo na PC.", 15, MUTED, 0, false);
    else {
      if (files.size() > 1 && !busy)
        button(
            queue,
            "Odbierz wszystkie (" + files.size() + ")",
            GREEN,
            0,
            () ->
                run(
                    link -> {
                      for (Link.Entry e : files) download(link, e);
                    }));
      for (Link.Entry f : files) {
        LinearLayout item = card(queue, 8);
        label(item, f.name, 16, TEXT, 0, true);
        label(item, bytes(f.size), 13, MUTED, 3, false);
        if (!busy)
          button(
              item,
              pendingDown != null && pendingDown.matches(session, f) ? "Wznów" : "Odbierz",
              SOFT,
              10,
              () -> run(link -> download(link, f)));
      }
    }
  }

  private static String bytes(long n) {
    String[] units = {"B", "KiB", "MiB", "GiB"};
    double v = n;
    int i = 0;
    while (v >= 1024 && i < 3) {
      v /= 1024;
      i++;
    }
    return String.format(Locale.getDefault(), i == 0 ? "%.0f %s" : "%.1f %s", v, units[i]);
  }

  private void update(Link link, String name, long done, long total) {
    ui.post(
        () -> {
          if (session != link) return;
          bar.setProgress(total == 0 ? 1000 : (int) (1000L * done / total));
          progressText.setText(name + "\n" + bytes(done) + " / " + bytes(total));
        });
  }

  private void addRecent(Link link, String name) {
    ui.post(
        () -> {
          if (session != link) return;
          history.add(0, name);
          if (history.size() > 15) history.remove(15);
          showHistory();
        });
  }

  private void showHistory() {
    log.removeAllViews();
    if (history.isEmpty()) return;
    label(log, "Ostatnie transfery", 17, TEXT, 10, true);
    for (String name : history) label(log, name, 14, MUTED, 9, false);
  }

  interface Job {
    void perform(Link link) throws Exception;
  }

  private void run(Job task) {
    Link link = session;
    if (busy || link == null || !connected) return;
    busy = true;
    refreshResume();
    chooseTree.setEnabled(false);
    chooseTree.setAlpha(.5f);
    choose.setEnabled(false);
    choose.setAlpha(.5f);
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    renderList(entries);
    bar.setVisibility(View.VISIBLE);
    bar.setProgress(0);
    progressText.setVisibility(View.VISIBLE);
    progressText.setText("Przygotowywanie…");
    io.execute(
        () -> {
          try {
            String msg = "Gotowe";
            try {
              task.perform(link);
            } catch (Link.Rejected e) {
              msg = e.getMessage();
            }
            List<Link.Entry> after = link.list();
            String message = msg;
            ui.post(
                () -> {
                  if (link != session) return;
                  busy = false;
                  refreshResume();
                  chooseTree.setEnabled(true);
                  chooseTree.setAlpha(1);
                  choose.setEnabled(true);
                  choose.setAlpha(1);
                  bar.setVisibility(View.GONE);
                  progressText.setText(message);
                  renderList(after);
                  getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                });
          } catch (Exception e) {
            fail(
                link,
                "Transfer przerwany. Sprawdź wolne miejsce i zeskanuj nowy kod na tym samym"
                    + " komputerze.");
          }
        });
  }

  private void upload(Link link, Uri uri) throws IOException {
    ContentResolver r = getContentResolver();
    String name = "plik";
    long size = -1;
    try (Cursor c =
        r.query(
            uri,
            new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE},
            null,
            null,
            null)) {
      if (c != null && c.moveToFirst()) {
        int title = c.getColumnIndex(OpenableColumns.DISPLAY_NAME),
            count = c.getColumnIndex(OpenableColumns.SIZE);
        if (title >= 0 && !c.isNull(title)) name = c.getString(title);
        if (count >= 0 && !c.isNull(count)) size = c.getLong(count);
      }
    }
    if (size < 0) {
      try (android.content.res.AssetFileDescriptor fd = r.openAssetFileDescriptor(uri, "r")) {
        if (fd != null) size = fd.getLength();
      }
    }
    if (size < 0 || size > Link.LIMIT)
      throw new Link.Rejected("Plik ma nieznany rozmiar lub przekracza 64 GiB.");
    send(link, new Upload(link, name, size, uri, null));
  }

  private void archive(Link link, Uri tree) throws IOException {
    File file = File.createTempFile("lumo-folder-", ".zip", getCacheDir());
    try {
      lastKeepAlive = System.nanoTime();
      String name =
          new FolderZip(
                  getContentResolver(),
                  tree,
                  link,
                  (count, bytes) -> {
                    if (link != session || destroyed) throw new InterruptedIOException();
                    if (System.nanoTime() - lastKeepAlive > 30000000000L) {
                      link.list();
                      lastKeepAlive = System.nanoTime();
                    }
                    ui.post(
                        () -> {
                          if (session == link)
                            progressText.setText("Pakowanie folderu · " + bytes(bytes));
                        });
                  })
              .create(file);
      if (link != session || destroyed) throw new InterruptedIOException();
      send(link, new Upload(link, name, file.length(), null, file));
    } finally {
      if (pendingUp == null || pendingUp.zip != file) file.delete();
    }
  }

  private void send(Link link, Upload next) throws IOException {
    if (!next.server.equals(link.identity)) throw new IOException();
    if (pendingUp != null && pendingUp != next) pendingUp.discard();
    pendingUp = next;
    update(link, next.name, 0, next.length);
    try (InputStream src =
        next.zip == null
            ? getContentResolver().openInputStream(next.uri)
            : new FileInputStream(next.zip)) {
      if (src == null) throw new FileNotFoundException();
      String stored =
          link.put(
              next.name, next.length, src, n -> update(link, next.name, n, next.length), next.key);
      pendingUp = null;
      next.discard();
      addRecent(link, "↑  Wysłano   ·   " + stored);
    } catch (Link.Rejected e) {
      pendingUp = null;
      next.discard();
      throw e;
    }
  }

  private void discardDownload() {
    Download old = pendingDown;
    pendingDown = null;
    if (old != null)
      try {
        getContentResolver().delete(old.uri, null, null);
      } catch (RuntimeException ignored) {
      }
  }

  private void download(Link link, Link.Entry entry) throws IOException {
    ContentResolver r = getContentResolver();
    if (pendingDown != null && (!link.modern || !pendingDown.matches(link, entry)))
      discardDownload();
    if (pendingDown == null) {
      Uri uri = startPending(r, entry);
      pendingDown = new Download(link, uri, entry);
    }
    Download item = pendingDown;
    Uri uri = item.uri;
    update(link, entry.name, 0, entry.size);
    ParcelFileDescriptor fd = r.openFileDescriptor(uri, "rw");
    if (fd == null) throw new IOException("Nie można otworzyć pliku.");
    try (FileOutputStream dst = new ParcelFileDescriptor.AutoCloseOutputStream(fd)) {
      long length = dst.getChannel().size();
      if (length < 0 || length > entry.size) throw new Link.BadDigest();
      dst.getChannel().position(length);
      try (InputStream prefix = length == 0 ? null : r.openInputStream(uri)) {
        link.get(
            entry,
            dst,
            n -> update(link, entry.name, n, entry.size),
            () -> {
              dst.getFD().sync();
              dst.close();
              ContentValues published = new ContentValues();
              published.put(MediaStore.Downloads.IS_PENDING, 0);
              if (r.update(uri, published, null, null) != 1) throw new IOException();
              pendingDown = null;
            },
            prefix,
            length);
      }
      addRecent(link, "↓  Odebrano   ·   " + entry.name);
    } catch (Link.BadDigest | Link.Rejected | FileNotFoundException e) {
      discardDownload();
      throw e;
    }
  }

  private Uri startPending(ContentResolver r, Link.Entry entry) throws IOException {
    ContentValues v = new ContentValues();
    v.put(MediaStore.Downloads.DISPLAY_NAME, entry.name);
    String ext = entry.name.substring(entry.name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
    String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
    v.put(MediaStore.Downloads.MIME_TYPE, type == null ? "application/octet-stream" : type);
    v.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Lumo");
    v.put(MediaStore.Downloads.IS_PENDING, 1);
    Uri uri = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
    if (uri == null) throw new IOException();
    return uri;
  }

  @Override
  protected void onStart() {
    super.onStart();
    visible = true;
  }

  @Override
  protected void onStop() {
    visible = false;
    super.onStop();
  }

  @Override
  protected void onDestroy() {
    Link old = session;
    session = null;
    if (old != null) new Thread(old::close).start();
    destroyed = true;
    io.execute(
        () -> {
          discardDownload();
          if (pendingUp != null) pendingUp.discard();
        });
    io.shutdown();
    ui.removeCallbacksAndMessages(null);
    super.onDestroy();
  }
}
