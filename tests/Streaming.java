package dev.lumo;

import java.io.*;
import java.nio.file.*;
import java.util.*;

public class Streaming {
  public static void main(String[] args) throws Exception {
    Path dir = Files.createTempDirectory("lumo-stream");
    Path original = dir.resolve("large.bin");
    long length = 256L * 1024 * 1024;
    try (RandomAccessFile file = new RandomAccessFile(original.toFile(), "rw")) {
      file.setLength(length);
      for (int i = 0; i < 256; i++) {
        file.seek(i * 1024 * 1024L);
        file.writeInt(i * 3456 + 7);
      }
    }
    Process p =
        new ProcessBuilder(args[0], dir.toString(), original.toString())
            .redirectError(ProcessBuilder.Redirect.INHERIT)
            .start();
    try (var lines = p.inputReader();
        var link = new Link()) {
      link.open(lines.readLine(), "Streaming test");
      Link.Entry item = link.list().get(0);
      Path copy = dir.resolve("copy.bin");
      try (var out = Files.newOutputStream(copy)) {
        link.get(item, out, n -> {}, () -> {});
      }
      if (Files.mismatch(original, copy) != -1) throw new AssertionError();
      try (var in = Files.newInputStream(copy)) {
        String name = link.put("returned.bin", length, in, n -> {});
        if (Files.mismatch(original, dir.resolve(name)) != -1) throw new AssertionError();
      }
      System.out.println(
          "OK: 256 MiB in both directions. JVM heap cap = " + Runtime.getRuntime().maxMemory());
    } finally {
      p.destroyForcibly();
      p.waitFor();
      try (var files = Files.list(dir)) {
        for (Path path : files.toList()) Files.delete(path);
      }
      Files.delete(dir);
    }
  }
}
