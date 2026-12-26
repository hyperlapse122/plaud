package dev.h82.plaud.example.lynx;

import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

final class HostFiles {
  private final File root;

  HostFiles(File root) {
    this.root = root;
  }

  File file(String path) {
    return new File(root, path);
  }

  byte[] read(String path) throws IOException {
    File file = file(path);
    if (!file.isFile()) return null;
    byte[] data = new byte[(int) file.length()];
    try (FileInputStream input = new FileInputStream(file)) {
      int used = 0;
      while (used < data.length) {
        int count = input.read(data, used, data.length - used);
        if (count == -1) throw new IOException("The file " + path + " became shorter");
        used += count;
      }
    }
    return data;
  }

  Void write(String path, byte[] data) throws IOException, ErrnoException {
    File partial = file(path + ".partial");
    makeParent(partial);
    try (FileOutputStream output = new FileOutputStream(partial)) {
      output.write(data);
      output.getFD().sync();
    }
    Os.rename(partial.getPath(), file(path).getPath());
    return null;
  }

  Void append(String path, byte[] data) throws IOException {
    makeParent(file(path));
    try (FileOutputStream output = new FileOutputStream(file(path), true)) {
      output.write(data);
    }
    return null;
  }

  Void sync(String path) throws IOException {
    try (FileOutputStream output = new FileOutputStream(file(path), true)) {
      output.getFD().sync();
    }
    return null;
  }

  Long size(String path) {
    File file = file(path);
    return file.isFile() ? file.length() : null;
  }

  Void move(String from, String to) throws IOException, ErrnoException {
    makeParent(file(to));
    Os.rename(file(from).getPath(), file(to).getPath());
    return null;
  }

  Void remove(String path) throws IOException {
    delete(file(path));
    return null;
  }

  JSONArray list(String path) throws JSONException {
    JSONArray entries = new JSONArray();
    File[] children = file(path).listFiles();
    if (children == null) return entries;
    for (File child : children) {
      entries.put(new JSONObject().put("name", child.getName()).put("isFolder", child.isDirectory()));
    }
    return entries;
  }

  Void removeEmptyFolder(String path) throws IOException {
    String[] children = file(path).list();
    if (children != null && children.length == 0) delete(file(path));
    return null;
  }

  Void removeFolder(String path) throws IOException {
    deleteAll(file(path));
    return null;
  }

  Boolean isSameFile(String a, String b) throws ErrnoException {
    StructStat first = stat(a);
    StructStat second = stat(b);
    return first != null && second != null && first.st_dev == second.st_dev
        && first.st_ino == second.st_ino;
  }

  private StructStat stat(String path) throws ErrnoException {
    try {
      return Os.stat(file(path).getPath());
    } catch (ErrnoException error) {
      if (error.errno == OsConstants.ENOENT) return null;
      throw error;
    }
  }

  private static void makeParent(File file) throws IOException {
    File parent = file.getParentFile();
    if (!parent.isDirectory() && !parent.mkdirs()) throw new IOException("Could not create " + parent);
  }

  private static void deleteAll(File file) throws IOException {
    File[] children = file.listFiles();
    if (children != null) for (File child : children) deleteAll(child);
    delete(file);
  }

  private static void delete(File file) throws IOException {
    if (!file.delete() && file.exists()) throw new IOException("Could not delete " + file);
  }
}
