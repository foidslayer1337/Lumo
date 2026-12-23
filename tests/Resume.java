package dev.lumo;

import java.io.*;
import java.nio.file.*;
import java.util.*;

public final class Resume {
  static void check(boolean ok) {
    if (!ok) throw new AssertionError();
  }

  static byte[] input = new byte[6 * 1024 * 1024 + 57];
  static byte[] id = new byte[24];

  static Link open(BufferedReader lines, PrintWriter commands) throws Exception {
    Thread.sleep(250);
    commands.println("next");
    Link link = new Link();
    link.open(lines.readLine(), "resume");
    return link;
  }

  static void interruptUpload(Link a, String name) throws Exception {
    try {
      a.put(name, input.length, new ByteArrayInputStream(input, 0, 1800000), n -> {}, id);
      throw new AssertionError();
    } catch (EOFException expected) {
    }
  }

  public static void main(String[] args) throws Exception {
    new Random(87).nextBytes(input);
    new Random(134).nextBytes(id);
    Path dir = Files.createTempDirectory("lumo-resume"), original = dir.resolve("source.dat");
    Files.write(original, input);
    Process p =
        new ProcessBuilder(args[0], dir.toString(), original.toString())
            .redirectError(ProcessBuilder.Redirect.INHERIT)
            .start();
    try (var lines = p.inputReader();
        var commands = new PrintWriter(p.getOutputStream(), true)) {
      try (Link a = new Link()) {
        a.open(lines.readLine(), "phone");
        check(a.modern);
        interruptUpload(a, "sent.bin");
      }
      try (Link b = open(lines, commands)) {
        String name = b.put("sent.bin", input.length, new ByteArrayInputStream(input), n -> {}, id);
        check(b.resumedFrom > 0 && b.resumedFrom <= 1800000);
        check(Files.mismatch(original, dir.resolve(name)) == -1);
        System.out.println("OK upload resumed from " + b.resumedFrom + " bytes");
        interruptUpload(b, "changed.bin");
      }
      try (Link c = open(lines, commands)) {
        byte[] changed = input.clone();
        changed[0] ^= 1;
        try {
          c.put("changed.bin", input.length, new ByteArrayInputStream(changed), n -> {}, id);
          throw new AssertionError();
        } catch (Link.Rejected expected) {
          check(!Files.exists(dir.resolve("changed.bin")));
        }
        System.out.println("OK mismatched upload prefix discarded");
        interruptUpload(c, "separate.bin");
      }
      try (Link d = open(lines, commands)) {
        id[0] ^= 1;
        d.put("separate.bin", input.length, new ByteArrayInputStream(input), n -> {}, id);
        check(d.resumedFrom == 0);
        System.out.println("OK different transfer ID starts from zero");
      }
      ByteArrayOutputStream partial = new ByteArrayOutputStream();
      try (Link e = open(lines, commands)) {
        try {
          e.get(
              e.list().get(0),
              new FilterOutputStream(partial) {
                @Override
                public void write(byte[] b, int off, int len) throws IOException {
                  if (partial.size() > 1100000) throw new EOFException();
                  partial.write(b, off, len);
                }
              },
              n -> {},
              () -> {
                throw new AssertionError();
              });
          throw new AssertionError();
        } catch (EOFException expected) {
        }
      }
      int offset = partial.size();
      check(offset > 0 && offset < input.length);
      try (Link f = open(lines, commands)) {
        byte[] wrong = partial.toByteArray();
        wrong[0] ^= 1;
        try {
          f.get(
              f.list().get(0),
              OutputStream.nullOutputStream(),
              n -> {},
              () -> {
                throw new AssertionError();
              },
              new ByteArrayInputStream(wrong),
              offset);
          throw new AssertionError();
        } catch (Link.BadDigest expected) {
        }
      }
      try (Link g = open(lines, commands)) {
        g.get(
            g.list().get(0),
            partial,
            n -> {},
            () -> check(Arrays.equals(partial.toByteArray(), input)),
            new ByteArrayInputStream(partial.toByteArray()),
            offset);
        check(g.list().isEmpty());
        check(g.resumedFrom == offset);
        System.out.println(
            "OK download resumes after network break and bad prefix test at " + offset + " bytes");
      }
    } finally {
      p.destroyForcibly();
      p.waitFor();
      try (var files = Files.list(dir)) {
        for (Path file : files.toList()) Files.delete(file);
      }
      Files.delete(dir);
    }
  }
}
