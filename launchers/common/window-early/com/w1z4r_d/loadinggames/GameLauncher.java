package com.w1z4r_d.loadinggames;

import com.w1z4r_d.loadinggames.early.EarlyWindowLauncher;
import com.w1z4r_d.loadinggames.games.LoadingGames;

/**
 * The games are already running in the window of NeoForge when Minecraft shows its own one, unless
 * NeoForge could not make it.
 */
public final class GameLauncher {
    public static void windowShown() {
        LoadingGames.windowShown();
        LoadingGamesClient.start(GameLauncher::loadingFinished);
    }

    public static void setProgress(float value) {
        EarlyWindowLauncher.setProgress(value);
    }

    public static void loadingFinished() {
        EarlyWindowLauncher.loadingFinished();
    }
}
