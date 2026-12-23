package dev.lumo;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.*;
import javax.net.ssl.*;

/** Single-owner transport. Only close() may be called from a second thread. */
public final class Link implements Closeable {
  static final long LIMIT = 64L << 30;
  private final byte[] buffer = new byte[128 * 1024];
  private final Socket raw = new Socket(Proxy.NO_PROXY);
  private DataInputStream in;
  private DataOutputStream out;
  String address, identity;
  boolean modern;
  long resumedFrom;

  interface Progress {
    void report(long bytes);
  }

  interface Publish {
    void complete() throws IOException;
  }

  static final class Entry {
    final long id, size;
    final String name;

    Entry(long id, long size, String name) {
      this.id = id;
      this.size = size;
      this.name = name;
    }
  }

  private static MessageDigest sha256() {
    try {
      return MessageDigest.getInstance("SHA-256");
    } catch (NoSuchAlgorithmException e) {
      throw new AssertionError(e);
    }
  }

  private static final class Pinned implements X509TrustManager {
    final byte[] pin;

    Pinned(byte[] pin) {
      this.pin = pin;
    }

    public X509Certificate[] getAcceptedIssuers() {
      return new X509Certificate[0];
    }

    public void checkClientTrusted(X509Certificate[] chain, String auth)
        throws CertificateException {
      throw new CertificateException();
    }

    public void checkServerTrusted(X509Certificate[] chain, String auth)
        throws CertificateException {
      if (chain == null
          || chain.length == 0
          || !MessageDigest.isEqual(pin, sha256().digest(chain[0].getEncoded()))) {
        throw new CertificateException("Nieznany komputer");
      }
    }
  }

  static String[] parse(String ticket) throws IOException {
    String[] parts = ticket.trim().split("\\|", -1);
    if (parts.length != 5
        || !("LUMO1".equals(parts[0]) || "LUMO2".equals(parts[0]))
        || !parts[1].matches("([0-9]{1,3}\\.){3}[0-9]{1,3}")
        || !parts[2].matches("[0-9]{1,5}")
        || !parts[3].matches("[A-Za-z0-9_-]{43}")
        || !parts[4].matches("[A-Za-z0-9_-]{32}")) throw new IOException("Nieprawidłowy kod Lumo");
    int port = Integer.parseInt(parts[2]);
    InetAddress local = numericAddress(parts[1]);
    if (port < 1024
        || port > 65535
        || !(local.isSiteLocalAddress() || local.isLinkLocalAddress() || local.isLoopbackAddress()))
      throw new IOException("Wymagany adres sieci lokalnej");
    return parts;
  }

  private static InetAddress numericAddress(String ip) throws IOException {
    byte[] bytes = new byte[4];
    int i = 0;
    for (String part : ip.split("\\.")) {
      int value = Integer.parseInt(part);
      if (value > 255) throw new IOException("Niepoprawny adres");
      bytes[i++] = (byte) value;
    }
    return InetAddress.getByAddress(bytes);
  }

  // Once TCP connects the server may have consumed the single-use token.
  // Never suggest reusing that code after TLS or authorization fails.
  boolean canRetry() {
    return address != null && !raw.isConnected();
  }

  String connectionProblem() {
    if (address == null) return "To nie jest poprawny kod Lumo. Zeskanuj kod z okna na komputerze.";
    if (!canRetry())
      return "Komputer odpowiedział, ale nie udało się potwierdzić sesji. Zeskanuj aktualny kod QR"
                 + " z własnego komputera.";
    if (address.startsWith("169.254."))
      return "Adres "
          + address
          + " jest adresem lokalnym łącza. Sprawdź kabel lub Wi-Fi na PC, wybierz adres"
          + " przydzielony przez router i zeskanuj nowy kod.";
    return "Komputer "
        + address
        + " nie odpowiada. Sprawdź, czy telefon korzysta z Wi-Fi tego samego routera poza siecią"
        + " gościnną. Na PC sprawdź wybraną kartę i zaporę.";
  }

  void open(String ticket, String model) throws IOException, GeneralSecurityException {
    String[] parts = parse(ticket);
    address = parts[1];
    identity = parts[3];
    modern = "LUMO2".equals(parts[0]);
    int port = Integer.parseInt(parts[2]);
    byte[] pin = Base64.getUrlDecoder().decode(parts[3]);
    byte[] secret = Base64.getUrlDecoder().decode(parts[4]);
    SSLContext context = SSLContext.getInstance("TLS");
    context.init(null, new TrustManager[] {new Pinned(pin)}, null);
    raw.connect(new InetSocketAddress(numericAddress(address), port), 6000);
    raw.setTcpNoDelay(true);
    raw.setSoTimeout(10000);
    SSLSocket tls = (SSLSocket) context.getSocketFactory().createSocket(raw, address, port, true);
    tls.startHandshake();
    in = new DataInputStream(new BufferedInputStream(tls.getInputStream(), 65536));
    out = new DataOutputStream(new BufferedOutputStream(tls.getOutputStream(), 65536));
    out.write(secret);
    writeString(model);
    out.flush();
    if (in.readUnsignedShort() != 0x4f4b) throw new IOException("Sesja wygasła");
    tls.setSoTimeout(240000);
  }

  private void writeString(String name) throws IOException {
    byte[] bytes = name.getBytes(StandardCharsets.UTF_8);
    if (bytes.length > 1024) throw new IOException("Za długa nazwa");
    out.writeShort(bytes.length);
    out.write(bytes);
  }

  private String readString() throws IOException {
    int count = in.readUnsignedShort();
    if (count > 1024) throw new IOException("Za długa nazwa");
    byte[] bytes = new byte[count];
    in.readFully(bytes);
    return new String(bytes, StandardCharsets.UTF_8);
  }

  private void status() throws IOException {
    int b = in.readUnsignedByte();
    if (b == 'E') throw new Rejected(readString());
    if (b != 'O') throw new IOException("Nieprawidłowa odpowiedź");
  }

  static class Rejected extends IOException {
    Rejected(String message) {
      super(message);
    }
  }

  List<Entry> list() throws IOException {
    out.writeByte('L');
    out.flush();
    status();
    int count = in.readUnsignedByte();
    if (count > 100) throw new IOException("Za dużo plików");
    List<Entry> queue = new ArrayList<>(count);
    for (int i = 0; i < count; i++) {
      long id = in.readLong(), size = in.readLong();
      String name = readString();
      if (size < 0
          || size > LIMIT
          || name.isEmpty()
          || name.contains("/")
          || name.contains("\\")
          || name.equals(".")
          || name.equals("..")) throw new IOException("Błędny plik");
      queue.add(new Entry(id, size, name));
    }
    return queue;
  }

  private byte[] copy(
      InputStream src,
      OutputStream dst,
      long size,
      Progress progress,
      InputStream prefix,
      long offset)
      throws IOException {
    MessageDigest hash = sha256();
    long copied = 0, last = System.nanoTime();
    if (offset < 0 || offset > size) throw new IOException("Nieprawidłowa długość fragmentu");
    resumedFrom = offset;
    while (copied < offset) {
      int n = prefix.read(buffer, 0, (int) Math.min(buffer.length, offset - copied));
      if (n < 0) throw new EOFException();
      hash.update(buffer, 0, n);
      copied += n;
    }
    if (offset > 0) progress.report(offset);

    while (copied < size) {
      int n = src.read(buffer, 0, (int) Math.min(buffer.length, size - copied));
      if (n < 0) throw new EOFException();
      if (n == 0) continue;
      hash.update(buffer, 0, n);
      dst.write(buffer, 0, n);
      copied += n;
      long now = System.nanoTime();
      if (now - last > 100000000 || copied == size) {
        progress.report(copied);
        last = now;
      }
    }
    return hash.digest();
  }

  String put(String name, long size, InputStream src, Progress progress) throws IOException {
    return put(name, size, src, progress, null);
  }

  String put(String name, long size, InputStream src, Progress progress, byte[] id)
      throws IOException {
    if (id != null && id.length != 24) throw new IllegalArgumentException();
    boolean resume = modern && id != null;
    if (size < 0 || size > LIMIT)
      throw new Rejected("Plik ma nieznany rozmiar lub przekracza 64 GiB.");
    out.writeByte(resume ? 'U' : 'P');
    if (resume) out.write(id);
    out.writeLong(size);
    writeString(name);
    out.flush();
    status();
    long offset = resume ? in.readLong() : 0;
    byte[] hash = copy(src, out, size, progress, src, offset);
    if (src.read() != -1) throw new IOException("Rozmiar pliku uległ zmianie");
    out.write(hash);
    out.flush();
    status();
    return readString();
  }

  void get(Entry entry, OutputStream dest, Progress progress, Publish publish) throws IOException {
    get(entry, dest, progress, publish, null, 0);
  }

  static final class BadDigest extends IOException {
    BadDigest() {
      super("Błąd sumy kontrolnej");
    }
  }

  void get(
      Entry entry,
      OutputStream dest,
      Progress progress,
      Publish publish,
      InputStream prefix,
      long offset)
      throws IOException {
    if (offset < 0 || offset > entry.size || (offset > 0 && (!modern || prefix == null)))
      throw new IOException("Nieprawidłowy fragment");
    out.writeByte(offset > 0 ? 'D' : 'G');
    out.writeLong(entry.id);
    if (offset > 0) out.writeLong(offset);
    out.flush();
    status();
    byte[] hash = copy(in, dest, entry.size, progress, prefix, offset);
    byte[] expected = new byte[32];
    in.readFully(expected);
    if (!MessageDigest.isEqual(hash, expected)) throw new BadDigest();
    dest.flush();
    publish.complete();
    out.writeByte('O');
    out.flush();
  }

  @Override
  public void close() {
    try {
      raw.close();
    } catch (IOException ignored) {
    }
  }
}
