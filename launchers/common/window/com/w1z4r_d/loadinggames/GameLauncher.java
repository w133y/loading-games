package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.games.Launcher;
import com.w1z4r_d.loadinggames.games.LoadingGames;
import com.w1z4r_d.loadinggames.games.LoadingScreen;
import com.w1z4r_d.loadinggames.games.LoadingScreen.Area;
import com.w1z4r_d.loadinggames.games.Progress;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;

/**
 * For mod loaders that show nothing before the window of the game. The games start together with it
 * and lie on the loading screen of Minecraft itself.
 */
public final class GameLauncher implements Launcher {
    /** Negative until the loading screen is there. */
    private static volatile float progress = -1;

    public static void windowShown() {
        LoadingGames.start(new GameLauncher());
        LoadingGames.windowShown();
        LoadingGamesClient.start(GameLauncher::loadingFinished);
    }

    public static void setProgress(float value) {
        progress = value;
    }

    public static void loadingFinished() {
        LoadingGames.loadingFinished("");
    }

    @Override
    public Path gameDir() {
        return Minecraft.getInstance().gameDirectory.toPath();
    }

    @Override
    public Path configDir() {
        return gameDir().resolve("config");
    }

    @Override
    public LoadingScreen screen() {
        return new LoadingScreen(854, 480,
                new Area(8, 8, 846, 472),
                // The whole window. The panel shows the progress itself, and Minecraft draws nothing
                // until it has set itself up.
                new Area(-5000, -5000, 5000, 5000),
                // The finished screen stands for a second and fades out for another one.
                900,
                10,
                false);
    }

    @Override
    public Progress progress() {
        return new Progress(progress, "", "");
    }
}
