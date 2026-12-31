package com.w1z4r_d.loadinggames.games;

import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.regex.Pattern;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/** Reads {@code theme.json}, where a modpack author can set {@code "background": "#EF323D"} and so on. */
final class ThemeColors {
    static final int NOT_SET = -1;

    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");
    /** The order is the same as in theme.rs. */
    private static final List<String> NAMES = List.of("background", "foreground", "muted", "faint");
    private static final Pattern COLOR = Pattern.compile("#[0-9a-fA-F]{6}");

    private ThemeColors() {}

    static int[] load(Path file) {
        if (Files.exists(file)) {
            try (var reader = Files.newBufferedReader(file)) {
                return read(JsonParser.parseReader(reader).getAsJsonObject());
            } catch (IOException | JsonParseException | IllegalStateException e) {
                LOGGER.error("Could not read {}, using the usual colors", file, e);
            }
        }
        return read(new JsonObject());
    }

    private static int[] read(JsonObject json) {
        for (var name : json.keySet()) {
            if (!NAMES.contains(name)) {
                LOGGER.warn("theme.json: there is no color {}, only {}", name, NAMES);
            }
        }
        var colors = new int[NAMES.size()];
        Arrays.setAll(colors, i -> {
            var value = json.get(NAMES.get(i));
            if (value == null) {
                return NOT_SET;
            }
            if (value.isJsonPrimitive() && COLOR.matcher(value.getAsString()).matches()) {
                return Integer.parseInt(value.getAsString().substring(1), 16);
            }
            LOGGER.warn("theme.json: {} has to look like \"#EF323D\", not {}", NAMES.get(i), value);
            return NOT_SET;
        });
        return colors;
    }
}
