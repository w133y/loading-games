package com.w1z4r_d.loadinggames.games;

import com.electronwill.nightconfig.core.UnmodifiableConfig;
import com.electronwill.nightconfig.core.io.ParsingException;
import com.electronwill.nightconfig.toml.TomlParser;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/** {@code config/loadinggames.toml}. A wrong value is reported and replaced, it never stops the mod. */
record Config(
        boolean enabled, int defaultGame, int[] games, int maxFps, boolean effects, boolean titleScreenIcon,
        boolean background, ColorScheme colorScheme, String[] gameNames, String iconName) {
    /** The order is the same as in the native half. */
    private static final List<String> GAMES = List.of("ping_pong", "runner", "bricks");
    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");

    enum ColorScheme {
        AUTO, RED, BLACK
    }

    static Config load(Path file) {
        UnmodifiableConfig values = com.electronwill.nightconfig.core.Config.inMemory();
        UnmodifiableConfig defaults = values;
        try {
            defaults = readDefault();
            if (Files.notExists(file)) {
                writeDefault(file);
            }
            try (var reader = Files.newBufferedReader(file)) {
                values = new TomlParser().parse(reader);
            }
        } catch (IOException | ParsingException e) {
            LOGGER.error("Could not read {}, using the default settings", file, e);
        }
        return read(values, defaults);
    }

    private static Config read(UnmodifiableConfig values, UnmodifiableConfig defaults) {
        var games = games(values);
        var first = GAMES.indexOf(text(values, "default_game", GAMES));
        return new Config(
                flag(values, "enabled"),
                List.of(games).contains(first) ? first : games[0],
                List.of(games).stream().mapToInt(Integer::intValue).toArray(),
                fps(values),
                flag(values, "effects"),
                flag(values, "title_screen_icon"),
                flag(values, "background"),
                choice(values, "color_scheme", ColorScheme.values()),
                GAMES.stream().map(game -> phrase(values, defaults, game)).toArray(String[]::new),
                phrase(values, defaults, "minigames"));
    }

    private static InputStream openDefault() throws IOException {
        var in = Config.class.getResourceAsStream("/loadinggames-default.toml");
        if (in == null) {
            throw new FileNotFoundException("loadinggames-default.toml");
        }
        return in;
    }

    private static UnmodifiableConfig readDefault() throws IOException {
        try (var reader = new InputStreamReader(openDefault(), StandardCharsets.UTF_8)) {
            return new TomlParser().parse(reader);
        }
    }

    private static void writeDefault(Path file) throws IOException {
        try (var in = openDefault()) {
            Files.createDirectories(file.getParent());
            Files.copy(in, file);
        }
    }

    /**
     * Looks into the section of the chosen language: first in the file of the player, then in the
     * default one. What is in neither of them is English.
     */
    private static String phrase(UnmodifiableConfig values, UnmodifiableConfig defaults, String key) {
        var language = values.getRaw("language") instanceof String text ? text : "en";
        for (var path : List.of(List.of(language, key), List.of("en", key))) {
            for (var source : List.of(values, defaults)) {
                if (source.getRaw(path) instanceof String phrase && !phrase.isBlank()) {
                    if (!path.get(0).equals(language)) {
                        LOGGER.warn("loadinggames.toml: there is no \"{}\" in the section [{}]", key, language);
                    }
                    return phrase;
                }
            }
        }
        return key;
    }

    private static boolean flag(UnmodifiableConfig values, String key) {
        var value = values.getRaw(key);
        if (value instanceof Boolean flag) {
            return flag;
        }
        report(key, value, "true");
        return true;
    }

    /** The first choice is the default one. */
    private static <T extends Enum<T>> T choice(UnmodifiableConfig values, String key, T[] choices) {
        var names = Arrays.stream(choices).map(choice -> choice.name().toLowerCase(Locale.ROOT)).toList();
        return choices[names.indexOf(text(values, key, names))];
    }

    /** The first allowed value is the default one. */
    private static String text(UnmodifiableConfig values, String key, List<String> allowed) {
        var value = values.getRaw(key);
        if (value instanceof String text && allowed.contains(text)) {
            return text;
        }
        report(key, value, allowed.get(0));
        return allowed.get(0);
    }

    private static int fps(UnmodifiableConfig values) {
        var value = values.getRaw("max_fps");
        if (value instanceof Number number && number.intValue() >= 15 && number.intValue() <= 60) {
            return number.intValue();
        }
        report("max_fps", value, "60");
        return 60;
    }

    private static Integer[] games(UnmodifiableConfig values) {
        var value = values.getRaw("games");
        if (value instanceof List<?> names) {
            var known = names.stream().filter(GAMES::contains).distinct().map(GAMES::indexOf).toArray(Integer[]::new);
            if (known.length < names.size()) {
                LOGGER.warn("loadinggames.toml: games may contain only {} once each, got {}", GAMES, names);
            }
            if (known.length > 0) {
                return known;
            }
        } else {
            report("games", value, GAMES.toString());
        }
        return new Integer[] {0, 1, 2};
    }

    /** A missing line is not a mistake. */
    private static void report(String key, Object value, String used) {
        if (Objects.nonNull(value)) {
            LOGGER.warn("loadinggames.toml: {} can not be {}, using {}", key, value, used);
        }
    }
}
