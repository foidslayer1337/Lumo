package dev.lumo;

import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.util.*;
import java.util.concurrent.TimeUnit;

public class Interop {
  private static void check(boolean ok) {
    if (!ok) throw new AssertionError();
  }

  public static void main(String[] args) throws Exception {
    Path dir = Files.createTempDirectory("lumo-test");
    byte[] data = new byte[32 * 1024 * 1024 + 15];
    new Random(87).nextBytes(data);
    Path src = dir.resolve("źródło.dat");
    Files.write(src, data);
    Process p =
        new ProcessBuilder(args[0], dir.toString(), src.toString())
            .redirectError(ProcessBuilder.Redirect.INHERIT)
            .start();
    try (BufferedReader lines = p.inputReader();
        PrintWriter commands = new PrintWriter(p.getOutputStream(), true)) {
      String ticket = lines.readLine();
      String[] fields = Link.parse(ticket);
      for (int n : new int[] {3, 4}) {
        String[] broken = fields.clone();
        broken[n] = "Z".repeat(broken[n].length());
        try (Link link = new Link()) {
          try {
            link.open(String.join("|", broken), "bad");
            throw new AssertionError();
          } catch (IOException expected) {
            System.out.println("Rejected bad field " + n);
          }
        }
      }
      try (Link link = new Link()) {
        link.open(ticket, "test Android");
        try (Link other = new Link()) {
          try {
            other.open(ticket, "duplicate");
            throw new AssertionError();
          } catch (IOException expected) {
          }
        }
        check(link.list().size() == 1);
        long start = System.nanoTime();
        String file = link.put("źródło.dat", data.length, new ByteArrayInputStream(data), d -> {});
        check(file.equals("źródło (1).dat"));
        check(Arrays.equals(data, Files.readAllBytes(dir.resolve(file))));
        Link.Entry entry = link.list().get(0);
        check(entry.name.equals("źródło.dat"));
        ByteArrayOutputStream got = new ByteArrayOutputStream();
        link.get(entry, got, d -> {}, () -> check(Arrays.equals(got.toByteArray(), data)));
        double secs = (System.nanoTime() - start) / 1e9;
        System.out.printf(
            Locale.US, "OK: 2 x %d bytes in %.3f seconds (loopback only)%n", data.length, secs);
        check(link.list().isEmpty());
        String safe = link.put("../empty", 0, new ByteArrayInputStream(new byte[0]), d -> {});
        check(!safe.contains("/") && Files.size(dir.resolve(safe)) == 0);
        try {
          link.put("partial", 1000000, new ByteArrayInputStream(new byte[700000]), d -> {});
          throw new AssertionError();
        } catch (EOFException expected) {
        }
      }
      Thread.sleep(250);
      try (Link expired = new Link()) {
        try {
          expired.open(ticket, "old");
          throw new AssertionError();
        } catch (IOException expected) {
        }
      }
      commands.println("next");
      try (Link next = new Link()) {
        next.open(lines.readLine(), "new");
        check(next.list().isEmpty());
      }
      try (var files = Files.list(dir)) {
        check(files.count() == 3);
      }
      check(!Files.exists(dir.resolve("partial")));
      commands.println("stop");
      check(p.waitFor(3, TimeUnit.SECONDS) && p.exitValue() == 0);
      System.out.println(
          "OK: replay, single peer, reconnect, sanitization, collision, empty file, partial"
              + " cleanup");
    } finally {
      p.destroyForcibly();
      try (var files = Files.list(dir)) {
        for (Path file : files.toList()) Files.delete(file);
      }
      Files.delete(dir);
    }
  }
}
