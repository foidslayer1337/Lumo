package dev.lumo;

import com.google.zxing.BinaryBitmap;
import com.google.zxing.RGBLuminanceSource;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.awt.image.BufferedImage;
import java.io.*;
import java.util.Arrays;
import javax.imageio.ImageIO;

// Test a rendered desktop window with the same decoder and client as the phone.
public class ScreenPair {
  public static void main(String[] args) throws Exception {
    BufferedImage image = ImageIO.read(new File(args[0]));
    int w = image.getWidth(), h = image.getHeight();
    var lum = new RGBLuminanceSource(w, h, image.getRGB(0, 0, w, h, null, 0, w));
    String code = new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(lum))).getText();
    if (!"127.0.0.1".equals(Link.parse(code)[1])) throw new IllegalStateException("loopback only");
    try (Link link = new Link()) {
      link.open(code, "Android · test lokalny");
      System.out.println("OK: QR decoded from desktop window and TLS established");
      Thread.sleep(1500);
      Link.Entry e = link.list().get(0);
      ByteArrayOutputStream data = new ByteArrayOutputStream();
      link.get(e, data, n -> {}, () -> {});
      var source = java.nio.file.Path.of(args[1]);
      byte[] expected;
      if (java.nio.file.Files.isDirectory(source)) {
        if (!e.name.equals("Podróż.zip")) throw new AssertionError(e.name);
        expected = java.nio.file.Files.readAllBytes(source.resolve("zdjęcia/plik.bin"));
        boolean empty = false, found = false;
        try (var zip =
            new java.util.zip.ZipInputStream(new ByteArrayInputStream(data.toByteArray()))) {
          data.reset();
          for (var row = zip.getNextEntry(); row != null; row = zip.getNextEntry()) {
            if (row.getName().equals("Podróż/pusty/") && row.isDirectory()) empty = true;
            if (row.getName().equals("Podróż/zdjęcia/plik.bin")) {
              zip.transferTo(data);
              found = true;
            }
          }
        }
        if (!empty || !found) throw new AssertionError("Missing folder entries");
      } else expected = java.nio.file.Files.readAllBytes(source);
      if (!Arrays.equals(data.toByteArray(), expected)) throw new AssertionError();
      link.put("Odebrano.bin", expected.length, new ByteArrayInputStream(expected), n -> {});
      System.out.println("OK: bidirectional UI session");
      Thread.sleep(2000);
    }
  }
}
