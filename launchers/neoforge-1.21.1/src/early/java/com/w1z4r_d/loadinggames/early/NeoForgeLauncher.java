package com.w1z4r_d.loadinggames.early;

import com.w1z4r_d.loadinggames.games.Launcher;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import com.w1z4r_d.loadinggames.games.LoadingScreen;
import com.w1z4r_d.loadinggames.games.LoadingScreen.Area;
import com.w1z4r_d.loadinggames.games.Progress;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Objects;
import net.neoforged.fml.ModLoader;
import net.neoforged.fml.loading.FMLLoader;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.fml.loading.progress.ProgressMeter;
import net.neoforged.fml.loading.progress.StartupNotificationManager;
import net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/** Runs right before NeoForge creates its loading window. */
public final class NeoForgeLauncher implements GraphicsBootstrapper, Launcher {
    private static final Logger LOGGER = LoggerFactory.getLogger("LoadingGames");
    /** How long the loading screen may be gone before the panel closes on its own. */
    private static final long LOST_MOD_MILLIS = 5000;
    /** Name of the progress bar that NeoForgeLoadingOverlay owns for its whole life. */
    private static final String OVERLAY_BAR = "Minecraft Progress";

    private boolean overlaySeen;
    private long overlayGoneAt;

    @Override
    public String name() {
        return "loadinggames";
    }

    @Override
    public void bootstrap(String[] arguments) {
        // The same launch targets for which NeoForge opens its window; servers have others.
        var target = Arrays.asList(arguments).indexOf("--launchTarget") + 1;
        if (target > 0 && target < arguments.length
                && List.of("forgeclient", "forgeclientuserdev", "forgeclientdev").contains(arguments[target])) {
            LoadingGames.start(this);
        }
    }

    /** Called by the inner mod when the loading screen starts to disappear. */
    public static void loadingFinished() {
        // The bar of NeoForge runs after the real progress and is still a bit short of the end.
        LoadingGames.loadingFinished(OVERLAY_BAR + " 100%");
    }

    @Override
    public Path gameDir() {
        return FMLPaths.GAMEDIR.get();
    }

    @Override
    public Path configDir() {
        return FMLPaths.CONFIGDIR.get();
    }

    /** The numbers come from DisplayWindow and RenderElement in FancyModLoader. */
    @Override
    public LoadingScreen screen() {
        return new LoadingScreen(854, 480,
                // Below the text of the memory bar, above two lines of messages and left of the fox,
                // which starts at 695.
                new Area(8, 55, 690, 424),
                // The Mojang logo and both progress bars. The panel shows their text itself.
                new Area(170, 95, 685, 348),
                // The finished screen stands for a second and fades out for another one.
                900,
                10,
                System.getenv("FML_EARLY_WINDOW_DARK") != null);
    }

    @Override
    public Progress progress() {
        if (failed()) {
            LoadingGames.loadingFailed();
        }
        var bars = StartupNotificationManager.getCurrentProgress();
        watchOverlay(bars);
        // What NeoForge shows: it draws the first two bars, each with its label.
        var value = bars.stream()
                .filter(bar -> bar.steps() > 0)
                .findFirst()
                .map(ProgressMeter::progress)
                .orElse(-1f);
        return new Progress(value,
                bars.isEmpty() ? "" : describe(bars.get(0)),
                bars.size() < 2 ? "" : describe(bars.get(1)));
    }

    /**
     * The inner mod reports the end. If it was not loaded, the panel must not stay over the game
     * forever.
     */
    private void watchOverlay(List<ProgressMeter> bars) {
        if (bars.stream().anyMatch(bar -> bar.name().equals(OVERLAY_BAR))) {
            overlaySeen = true;
            overlayGoneAt = 0;
        } else if (overlaySeen) {
            var now = System.currentTimeMillis();
            if (overlayGoneAt == 0) {
                overlayGoneAt = now;
            } else if (now - overlayGoneAt > LOST_MOD_MILLIS) {
                LOGGER.warn("The inner mod did not report the end of loading");
                loadingFinished();
            }
        }
    }

    private static String describe(ProgressMeter bar) {
        var label = Objects.requireNonNullElse(bar.label().getText(), "");
        if (bar.steps() <= 0) {
            return label;
        }
        if (bar.name().equals(OVERLAY_BAR)) {
            return label + " " + Math.round(bar.progress() * 100) + "%";
        }
        return label + " " + bar.current() + "/" + bar.steps();
    }

    private static boolean failed() {
        // Before this point there are no mods to fail.
        if (FMLLoader.getLoadingModList() == null) {
            return false;
        }
        try {
            return ModLoader.hasErrors();
        } catch (java.util.ConcurrentModificationException e) {
            return false; // The list is being filled right now, the next poll will see it.
        }
    }
}
