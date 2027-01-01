package com.w1z4r_d.loadinggames.games;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/** All that a {@link Launcher} calls. */
public final class LoadingGames {
    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");
    private static final long POLL_MILLIS = 200;

    private static final AtomicBoolean running = new AtomicBoolean();
    private static volatile boolean started;
    private static volatile boolean loaded;
    private static volatile Config config;
    private static volatile int[] colors;

    private LoadingGames() {}

    /**
     * Opens the panel as soon as the game window appears. Nothing that goes wrong in here may stop
     * the game from loading, so this never throws.
     */
    public static void start(Launcher launcher) {
        try {
            var library = nativeLibrary();
            if (started || LoadingGames.class.getResource(library) == null) {
                return; // Already running, or not made for this system.
            }
            config = Config.load(launcher.configDir().resolve("loadinggames.toml"));
            if (!config.enabled()) {
                return;
            }
            var file = BundledFiles.unpack(
                    launcher.gameDir(), library, "loadinggames", library.substring(library.lastIndexOf('.')));
            System.load(file.toAbsolutePath().toString());

            var options = readOptions(launcher.gameDir());
            var screen = launcher.screen();
            var black = switch (config.colorScheme()) {
                case RED -> false;
                case BLACK -> true;
                case AUTO -> screen.alwaysBlack() || options.contains("darkMojangStudiosBackground:true");
            };
            var themeDir = launcher.configDir().resolve("loadinggames").resolve("theme").toAbsolutePath();
            colors = ThemeColors.load(themeDir.resolve("theme.json"));
            var dataDir = BundledFiles.dataDir(launcher.gameDir()).toAbsolutePath();
            Native.start(dataDir.toString(), themeDir.toString(), screen.numbers(), black ? 1 : 0, colors,
                    config.background(), config.gameNames(), config.games(), config.defaultGame(), config.maxFps(),
                    config.effects(), config.titleScreenIcon());
            started = true;
            running.set(true);
            var thread = new Thread(() -> watch(launcher), "loadinggames-progress");
            thread.setDaemon(true);
            thread.start();
        } catch (IOException | RuntimeException | LinkageError e) {
            LOGGER.error("The loading minigame is not available", e);
        }
    }

    /**
     * The game window is there now. To be called by the thread that made it. On macOS only that one
     * can open the panel, and it does not get to it by itself while it loads the game.
     */
    public static void windowShown() {
        if (running.get()) {
            Native.windowShown();
        }
    }

    /**
     * The game is about to close its window for good. Under Wayland the panel is a part of it and has
     * to be gone before. Games that always use X11 do not need this.
     */
    public static void windowCloses() {
        if (started) {
            Native.windowCloses();
        }
    }

    /**
     * True when the panel has the keyboard, but the game window gets the same keys and has to ignore
     * them. That is only so under Wayland.
     */
    public static boolean takesKeysOfGame() {
        return started && Native.takesKeysOfGame();
    }

    /**
     * True once after F11 in the panel. The game does not see that key, so it has to be told to go full
     * screen or back.
     */
    public static boolean switchesFullScreen() {
        return started && Native.switchesFullScreen();
    }

    /**
     * The loading screen has reached its end and starts to disappear.
     *
     * @param text the last words next to the full progress bar
     */
    public static void loadingFinished(String text) {
        if (running.compareAndSet(true, false)) {
            Native.progress(1, text, "");
            Native.finish(Native.LOADED);
            loaded = true;
        }
    }

    /** The game shows an error instead of its title screen. */
    public static void loadingFailed() {
        if (running.compareAndSet(true, false)) {
            Native.finish(Native.FAILED);
        }
    }

    /** True when the minigame is waiting behind its icon on the title screen. */
    public static boolean canReopen() {
        return loaded && config.titleScreenIcon() && Native.isAlive();
    }

    /** True while the panel can be seen. */
    public static boolean isOpen() {
        return started && Native.isOpen();
    }

    /** Opens the panel on the title screen, or closes it. */
    public static void toggle() {
        if (canReopen()) {
            Native.toggle();
        }
    }

    public static void hide() {
        if (canReopen()) {
            Native.hide();
        }
    }

    /** What the icon on the title screen is called. */
    public static String iconName() {
        return config.iconName();
    }

    /** The color of the panel for the icon. */
    public static int background(boolean gameUsesBlack) {
        var black = config.colorScheme() == Config.ColorScheme.BLACK
                || config.colorScheme() == Config.ColorScheme.AUTO && gameUsesBlack;
        return colors[0] != ThemeColors.NOT_SET ? colors[0] : black ? 0x000000 : 0xEF323D;
    }

    public static int foreground() {
        return colors[1] != ThemeColors.NOT_SET ? colors[1] : 0xFFFFFF;
    }

    /** The jar has one for every system that the games run on. */
    private static String nativeLibrary() {
        var system = System.getProperty("os.name").toLowerCase(Locale.ROOT);
        var processor = switch (System.getProperty("os.arch")) {
            case "amd64", "x86_64" -> "x64";
            case "aarch64", "arm64" -> "arm64";
            default -> System.getProperty("os.arch");
        };
        return system.startsWith("windows") ? "/natives/windows-" + processor + "/loadinggames.dll"
                : system.startsWith("mac") ? "/natives/macos-" + processor + "/libloadinggames.dylib"
                : "/natives/linux-" + processor + "/libloadinggames.so";
    }

    private static List<String> readOptions(Path gameDir) {
        try {
            return Files.readAllLines(gameDir.resolve("options.txt"));
        } catch (IOException e) {
            return List.of(); // First launch, no options yet.
        }
    }

    private static void watch(Launcher launcher) {
        try {
            Progress last = null;
            while (running.get()) {
                var progress = launcher.progress();
                if (!progress.equals(last) && running.get()) {
                    Native.progress(progress.value(), progress.main(), progress.detail());
                    last = progress;
                }
                Thread.sleep(POLL_MILLIS);
            }
        } catch (InterruptedException | RuntimeException | LinkageError e) {
            LOGGER.error("Could not follow the loading progress, closing the minigame", e);
            loadingFailed();
        }
    }
}
