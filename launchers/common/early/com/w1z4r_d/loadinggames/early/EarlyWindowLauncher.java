package com.w1z4r_d.loadinggames.early;

import com.w1z4r_d.loadinggames.games.Launcher;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import com.w1z4r_d.loadinggames.games.LoadingScreen;
import com.w1z4r_d.loadinggames.games.LoadingScreen.Area;
import com.w1z4r_d.loadinggames.games.Progress;
import java.util.List;
import java.util.Objects;

/** Forge and NeoForge draw the same loading window and describe the progress with the same bars. */
public abstract class EarlyWindowLauncher implements Launcher {
    /** Name of the progress bar that the loading screen of the game owns for its whole life. */
    private static final String OVERLAY_BAR = "Minecraft Progress";

    private static volatile EarlyWindowLauncher current;
    /** Of the loading screen of Minecraft itself, negative until it is there. */
    private static volatile float gameProgress = -1;

    private boolean overlaySeen;

    /** One progress bar of the mod loader. */
    record Bar(String name, String label, int current, int steps, float progress) {
        private String describe() {
            var text = Objects.requireNonNullElse(label, "");
            if (steps <= 0) {
                return text;
            }
            if (name.equals(OVERLAY_BAR)) {
                return text + " " + Math.round(progress * 100) + "%";
            }
            return text + " " + current + "/" + steps;
        }
    }

    /** What is shown right now, the first one is on top. */
    abstract List<Bar> bars();

    /** True when the mod loader is going to show an error instead of the title screen. */
    abstract boolean failed();

    /** The names differ a lot between versions, for example forgeclient, forge_client, neoforgeclient. */
    static boolean opensWindow(String launchTarget) {
        return launchTarget.contains("client");
    }

    final void start() {
        current = this;
        LoadingGames.start(this);
    }

    /**
     * Notices the end without waiting for the next poll. The inner mod calls this when a screen
     * opens: for the first one Forge has just completed the bar, and the panel has to fade out
     * together with the loading screen.
     */
    public static void checkProgress() {
        var launcher = current;
        if (launcher != null) {
            launcher.watchOverlay(launcher.bars());
        }
    }

    /** Newer versions show the loading screen of Minecraft after the one of the mod loader. */
    public static void setProgress(float value) {
        gameProgress = value;
    }

    public static void loadingFinished() {
        // The bar runs after the real progress and is still a bit short of the end.
        LoadingGames.loadingFinished(OVERLAY_BAR + " 100%");
    }

    /** The numbers come from DisplayWindow and RenderElement in FancyModLoader. */
    @Override
    public LoadingScreen screen() {
        return new LoadingScreen(854, 480,
                // Below the text of the memory bar, above two lines of messages and left of the fox,
                // which starts at 695.
                new Area(8, 55, 690, 424),
                // The Mojang logo and both progress bars. The panel shows their text itself. Below them
                // is the bar of Minecraft, see setProgress.
                new Area(170, 95, 685, 406),
                // The finished screen stands for a second and fades out for another one.
                900,
                // The early window can be switched off or fail to open. Then the first window is the
                // one of Minecraft, after the mods, and with many of them that takes minutes.
                600,
                System.getenv("FML_EARLY_WINDOW_DARK") != null);
    }

    @Override
    public Progress progress() {
        if (failed()) {
            LoadingGames.loadingFailed();
        }
        var bars = bars();
        watchOverlay(bars);
        if (gameProgress >= 0) {
            // Some versions of Forge have the bar for it, but do not move it.
            return new Progress(gameProgress, overlaySeen ? OVERLAY_BAR + " " + Math.round(gameProgress * 100) + "%" : "", "");
        }
        // The window draws the first two bars, each with its label.
        var value = bars.stream().filter(bar -> bar.steps() > 0).findFirst().map(Bar::progress).orElse(-1f);
        return new Progress(value,
                bars.isEmpty() ? "" : bars.get(0).describe(),
                bars.size() < 2 ? "" : bars.get(1).describe());
    }

    /**
     * Forge completes the bar when the loading screen starts to disappear, NeoForge when it is gone.
     */
    private synchronized void watchOverlay(List<Bar> bars) {
        if (bars.stream().anyMatch(bar -> bar.name().equals(OVERLAY_BAR))) {
            overlaySeen = true;
        } else if (overlaySeen) {
            loadingFinished();
        }
    }
}
