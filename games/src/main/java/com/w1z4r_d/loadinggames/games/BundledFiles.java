package com.w1z4r_d.loadinggames.games;

import java.io.FileNotFoundException;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.HexFormat;

/** Unpacks files of this jar into {@code <game folder>/loadinggames}. */
public final class BundledFiles {
    private BundledFiles() {}

    static Path dataDir(Path gameDir) {
        return gameDir.resolve("loadinggames");
    }

    /**
     * The hash is a part of the file name, so an update never has to overwrite a library that
     * another running copy of the game has loaded.
     */
    public static Path unpack(Path gameDir, String resource, String name, String extension) throws IOException {
        byte[] content;
        try (var in = BundledFiles.class.getResourceAsStream(resource)) {
            if (in == null) {
                throw new FileNotFoundException(resource);
            }
            content = in.readAllBytes();
        }
        var dir = dataDir(gameDir).resolve("cache");
        var file = dir.resolve(name + "-" + sha256(content).substring(0, 16) + extension);
        if (Files.isRegularFile(file) && Arrays.equals(Files.readAllBytes(file), content)) {
            return file;
        }
        Files.createDirectories(dir);
        var temp = Files.createTempFile(dir, name, ".tmp");
        try {
            Files.write(temp, content);
            Files.move(temp, file, StandardCopyOption.REPLACE_EXISTING);
        } finally {
            Files.deleteIfExists(temp);
        }
        return file;
    }

    private static String sha256(byte[] content) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(content));
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }
}
